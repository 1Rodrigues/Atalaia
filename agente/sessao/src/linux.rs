//! Lado Linux da sessão do aluno (Ubuntu, sessão X11).
//!
//! Uma thread conversa com o núcleo pelo socket Unix `/run/atalaia/sessao.sock`: a cada meio
//! segundo manda o estado da sessão do aluno e recebe a resposta (o mesmo contrato do canal
//! nomeado do Windows, uma linha JSON por mensagem). Daqui, conferimos pelo kernel que do outro
//! lado está o root (o serviço), e não um programa do aluno fingindo ser o núcleo.
//!
//! Na sessão do aluno, pelo X11: títulos das janelas que casam com a lista de palavras, a janela
//! em foco e a captura da tela, só durante a avaliação. Quem fecha o site proibido no Linux é a
//! política do navegador (o núcleo grava); por isso aqui não se mexe em aba.
//!
//! Na sessão Wayland o sistema não deixa ler janelas de outros programas nem capturar a tela:
//! esses pedidos respondem com o motivo, e o núcleo avisa o professor.

use crate::{comum, DoAluno, ParaTela, Sessao};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ClientMessageEvent, ConnectionExt, EventMask, ImageFormat, Window,
};
use x11rb::rust_connection::RustConnection;

fn caminho_do_canal() -> String {
    std::env::var("ATALAIA_CANAL_SESSAO")
        .ok()
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| "/run/atalaia/sessao.sock".into())
}

/// Conta do outro lado do socket, pelo kernel.
fn conta_do_outro_lado(conexao: &UnixStream) -> Option<u32> {
    use std::os::fd::AsRawFd;
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut tamanho = std::mem::size_of::<libc::ucred>() as u32;
    let ok = unsafe {
        libc::getsockopt(
            conexao.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut _ as *mut libc::c_void,
            &mut tamanho,
        )
    } == 0;
    ok.then_some(cred.uid)
}

pub fn conectar() -> Result<Sessao, String> {
    let caminho = caminho_do_canal();
    let conexao = UnixStream::connect(&caminho)
        .map_err(|e| format!("o agente não está ativo nesta máquina ({caminho}: {e})"))?;
    // O núcleo é um serviço do sistema (root). Em desenvolvimento, o núcleo da mesma conta vale.
    let minha = unsafe { libc::geteuid() };
    let dele = conta_do_outro_lado(&conexao)
        .ok_or("não consegui conferir quem está do outro lado do canal")?;
    let desenvolvimento = std::env::var("ATALAIA_DESENVOLVIMENTO").is_ok_and(|v| v == "1");
    if dele != 0 && !(desenvolvimento && dele == minha) {
        return Err("do outro lado do canal não está o serviço do Atalaia".into());
    }
    conexao
        .set_read_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| e.to_string())?;
    let (para_tela, recebe_tela) = mpsc::channel();
    let (do_aluno, recebe_aluno) = mpsc::channel();
    std::thread::Builder::new()
        .name("atalaia-sessao".into())
        .spawn(move || conversar(conexao, para_tela, recebe_aluno))
        .map_err(|e| format!("não consegui ligar a conversa com o agente: {e}"))?;
    Ok(Sessao::nova(recebe_tela, do_aluno))
}

/// Atende os pedidos numa thread própria: uma captura não pode calar a conversa com o núcleo.
enum Retorno {
    Comando(Value),
    Captura(crate::captura::Pendente),
}

fn trabalhador(pedidos: Receiver<(Value, Arc<AtomicBool>)>, respostas: Sender<Retorno>) {
    let mut tela = Tela::abrir().ok();
    for (pedido, valida) in pedidos {
        let captura_local = pedido["acao"] == "captura";
        if !valida.load(Ordering::Acquire) {
            let _ = respostas.send(Retorno::Comando(json!({"id": pedido["id"], "ok": false,
                "erro": "avaliação encerrada", "captura_local": captura_local})));
            continue;
        }
        if captura_local {
            let prazo = Instant::now() + Duration::from_secs(45);
            let largura = pedido["largura_max"]
                .as_u64()
                .unwrap_or(1600)
                .clamp(320, 3840) as u32;
            let retorno = match tela
                .as_mut()
                .ok_or_else(sem_x11)
                .and_then(|t| t.capturar(largura))
            {
                Ok((imagem, largura, altura)) => Retorno::Captura(crate::captura::Pendente {
                    id: pedido["id"].as_str().unwrap_or_default().into(),
                    imagem: Arc::new(imagem),
                    largura,
                    altura,
                    prazo,
                    sessao_valida: valida,
                }),
                Err(erro) => Retorno::Comando(
                    json!({"id": pedido["id"], "ok": false, "erro": erro, "captura_local": true}),
                ),
            };
            if respostas.send(retorno).is_err() {
                return;
            }
            continue;
        }
        let mut atendido = match pedido["acao"].as_str() {
            Some("abas") => match tela.as_mut() {
                Some(t) => {
                    json!({"ok": true, "navegadores": t.navegadores(), "so_aba_ativa": true})
                }
                None => json!({"ok": false, "erro": sem_x11()}),
            },
            Some("fechar_aba") | Some("fechar_site") => json!({"ok": false,
                "erro": "no Linux o site proibido é barrado pela política do navegador; a aba não é fechada pelo app"}),
            _ => json!({"ok": false, "erro": "pedido desconhecido"}),
        };
        atendido["id"] = pedido["id"].clone();
        if respostas.send(Retorno::Comando(atendido)).is_err() {
            return;
        }
    }
}

fn sem_x11() -> String {
    "sem acesso às janelas: a sessão não é X11 (no Wayland o sistema não deixa)".into()
}

fn conversar(conexao: UnixStream, para_tela: Sender<ParaTela>, do_aluno: Receiver<DoAluno>) {
    let (manda_pedido, recebe_pedido) = mpsc::channel::<(Value, Arc<AtomicBool>)>();
    let (manda_resposta, recebe_resposta) = mpsc::channel::<Retorno>();
    let _ = std::thread::Builder::new()
        .name("atalaia-pedidos".into())
        .spawn(move || trabalhador(recebe_pedido, manda_resposta));
    let Ok(escrita) = conexao.try_clone() else {
        let _ = para_tela.send(ParaTela::Encerrar);
        return;
    };
    let mut escrita = escrita;
    let mut leitor = BufReader::new(conexao);
    let mut tela = Tela::abrir().ok();
    let mut palavras: Vec<String> = Vec::new();
    let mut ativa = false;
    let mut ativa_alguma_vez = false;
    let mut ociosas = 0u32;
    let mut respostas: Vec<Value> = Vec::new();
    let mut relatadas: HashMap<String, Instant> = HashMap::new();
    let mut linha = String::new();
    let mut valida = Arc::new(AtomicBool::new(false));
    let mut inicio_sessao = Value::Null;
    let mut captura: Option<crate::captura::Pendente> = None;
    let mut captura_em_andamento = false;
    let mut prontas = Vec::new();
    loop {
        prontas.extend(recebe_resposta.try_iter());
        for pronta in prontas.drain(..) {
            match pronta {
                Retorno::Comando(mut resposta) => {
                    if resposta["captura_local"] == true {
                        captura_em_andamento = false;
                    }
                    resposta.as_object_mut().unwrap().remove("captura_local");
                    respostas.push(resposta);
                }
                Retorno::Captura(local) => {
                    if local.valida() {
                        let _ = para_tela.send(ParaTela::PedirCaptura {
                            id: local.id.clone(),
                            imagem: local.imagem.clone(),
                        });
                        captura = Some(local);
                    } else {
                        respostas.push(local.responder(false));
                        captura_em_andamento = false;
                    }
                }
            }
        }
        if captura.as_ref().is_some_and(|c| !c.valida()) {
            let local = captura.take().unwrap();
            let _ = para_tela.send(ParaTela::CancelarCaptura {
                id: local.id.clone(),
            });
            respostas.push(local.responder(false));
            captura_em_andamento = false;
        }
        let mut acoes = Vec::new();
        for acao in do_aluno.try_iter() {
            if let DoAluno::AutorizarCaptura { id, permitir } = acao {
                if captura.as_ref().is_some_and(|c| c.id == id) {
                    let local = captura.take().unwrap();
                    let _ = para_tela.send(ParaTela::CancelarCaptura { id });
                    respostas.push(local.responder(permitir && ativa));
                    captura_em_andamento = false;
                }
            } else {
                acoes.push(acao.para_json());
            }
        }
        let (janelas, janela) = match (ativa, tela.as_mut()) {
            (true, Some(t)) => (
                t.titulos_com_palavras(&palavras, &mut relatadas),
                t.janela_em_foco(),
            ),
            _ => (Vec::new(), None),
        };
        let estado = json!({"abas_fechadas": [], "t": "estado", "pid": std::process::id(), "janelas": janelas, "janela": janela,
                            "respostas": std::mem::take(&mut respostas), "do_aluno": acoes});
        linha.clear();
        let resposta = writeln!(escrita, "{estado}")
            .ok()
            .and_then(|_| leitor.read_line(&mut linha).ok().filter(|n| *n > 0))
            .and_then(|_| serde_json::from_str::<Value>(&linha).ok());
        let Some(resposta) = resposta else {
            valida.store(false, Ordering::Release);
            // O núcleo sumiu (serviço parado ou reiniciando): o app fecha; o núcleo abre outro.
            let _ = para_tela.send(ParaTela::Encerrar);
            return;
        };
        ativa = resposta["ativa"].as_bool().unwrap_or(false);
        if !ativa || inicio_sessao != resposta["inicio"] {
            valida.store(false, Ordering::Release);
            valida = Arc::new(AtomicBool::new(ativa));
            inicio_sessao = resposta["inicio"].clone();
            if let Some(local) = captura.take() {
                let _ = para_tela.send(ParaTela::CancelarCaptura {
                    id: local.id.clone(),
                });
                respostas.push(local.responder(false));
                captura_em_andamento = false;
            }
        }
        palavras = resposta["palavras"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|p| p.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        for novidade in resposta["para_tela"].as_array().into_iter().flatten() {
            if let Some(novidade) = ParaTela::de_json(novidade) {
                if para_tela.send(novidade).is_err() {
                    valida.store(false, Ordering::Release);
                    return;
                }
            }
        }
        for pedido in resposta["pedidos"].as_array().into_iter().flatten() {
            if !ativa {
                respostas
                    .push(json!({"id": pedido["id"], "ok": false, "erro": "fora da avaliação"}));
            } else if pedido["acao"] == "captura" && captura_em_andamento {
                respostas.push(json!({"id": pedido["id"], "ok": false, "erro": "já há uma captura aguardando o aluno"}));
            } else {
                if pedido["acao"] == "captura" {
                    captura_em_andamento = true;
                }
                let _ = manda_pedido.send((pedido.clone(), valida.clone()));
            }
        }
        if ativa {
            ativa_alguma_vez = true;
            ociosas = 0;
            if tela.is_none() {
                tela = Tela::abrir().ok();
            }
        } else {
            ociosas += 1;
            if ativa_alguma_vez || ociosas > 6 {
                valida.store(false, Ordering::Release);
                let _ = para_tela.send(ParaTela::Encerrar);
                return;
            }
        }
        if relatadas.len() > 500 {
            relatadas.retain(|_, quando| quando.elapsed() < Duration::from_secs(60));
        }
        if respostas.is_empty() {
            if let Ok(pronta) = recebe_resposta.recv_timeout(Duration::from_millis(500)) {
                prontas.push(pronta);
            }
        }
    }
}

// ------------------------------------------------------------------ X11

struct Atomos {
    lista: u32,
    ativa: u32,
    nome: u32,
    utf8: u32,
    pid: u32,
    estado: u32,
    fixa: u32,
    fora_da_barra: u32,
    area: u32,
}

struct Tela {
    conexao: RustConnection,
    raiz: Window,
    atomos: Atomos,
}

impl Tela {
    fn abrir() -> Result<Tela, String> {
        if std::env::var("DISPLAY").map_or(true, |d| d.is_empty()) {
            return Err(sem_x11());
        }
        let (conexao, tela) = x11rb::connect(None).map_err(|e| format!("X11: {e}"))?;
        let raiz = conexao.setup().roots[tela].root;
        let atomo = |nome: &str| -> Result<u32, String> {
            Ok(conexao
                .intern_atom(false, nome.as_bytes())
                .map_err(|e| e.to_string())?
                .reply()
                .map_err(|e| e.to_string())?
                .atom)
        };
        let atomos = Atomos {
            lista: atomo("_NET_CLIENT_LIST")?,
            ativa: atomo("_NET_ACTIVE_WINDOW")?,
            nome: atomo("_NET_WM_NAME")?,
            utf8: atomo("UTF8_STRING")?,
            pid: atomo("_NET_WM_PID")?,
            estado: atomo("_NET_WM_STATE")?,
            fixa: atomo("_NET_WM_STATE_STICKY")?,
            fora_da_barra: atomo("_NET_WM_STATE_SKIP_TASKBAR")?,
            area: atomo("_NET_WM_DESKTOP")?,
        };
        Ok(Tela {
            conexao,
            raiz,
            atomos,
        })
    }

    fn propriedade_u32(&self, janela: Window, nome: u32, tipo: AtomEnum, maximo: u32) -> Vec<u32> {
        self.conexao
            .get_property(false, janela, nome, tipo, 0, maximo)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect()))
            .unwrap_or_default()
    }

    fn titulo(&self, janela: Window) -> String {
        let utf8 = self
            .conexao
            .get_property(false, janela, self.atomos.nome, self.atomos.utf8, 0, 1024)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| String::from_utf8_lossy(&r.value).into_owned())
            .filter(|t| !t.is_empty());
        utf8.or_else(|| {
            self.conexao
                .get_property(false, janela, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 1024)
                .ok()
                .and_then(|c| c.reply().ok())
                .map(|r| r.value.iter().map(|b| *b as char).collect())
        })
        .unwrap_or_default()
    }

    fn pid(&self, janela: Window) -> u32 {
        self.propriedade_u32(janela, self.atomos.pid, AtomEnum::CARDINAL, 1)
            .first()
            .copied()
            .unwrap_or(0)
    }

    fn janelas(&self) -> Vec<Window> {
        self.propriedade_u32(self.raiz, self.atomos.lista, AtomEnum::WINDOW, 4096)
    }

    fn em_foco(&self) -> Option<Window> {
        self.propriedade_u32(self.raiz, self.atomos.ativa, AtomEnum::WINDOW, 1)
            .first()
            .copied()
            .filter(|j| *j != 0)
    }

    fn titulos_com_palavras(
        &mut self,
        palavras: &[String],
        relatadas: &mut HashMap<String, Instant>,
    ) -> Vec<Value> {
        if palavras.is_empty() {
            return Vec::new();
        }
        let foco = self.em_foco();
        let mut achadas = Vec::new();
        for janela in self.janelas() {
            let titulo = self.titulo(janela);
            if titulo.trim().is_empty() {
                continue;
            }
            let Some(palavra) = comum::palavra_em(&titulo, palavras) else {
                continue;
            };
            let programa = programa_de(self.pid(janela));
            if comum::eh_editor(&programa) || comum::nome_base(&programa).starts_with("atalaia") {
                continue;
            }
            let chave = format!("{programa}|{palavra}");
            if relatadas
                .get(&chave)
                .is_some_and(|quando| quando.elapsed() < Duration::from_secs(30))
            {
                continue;
            }
            relatadas.insert(chave, Instant::now());
            let titulo: String = titulo.chars().take(200).collect();
            achadas.push(json!({"palavra": palavra, "programa": programa, "titulo": titulo, "foco": Some(janela) == foco}));
        }
        achadas
    }

    fn janela_em_foco(&mut self) -> Option<Value> {
        let janela = self.em_foco()?;
        let titulo: String = self.titulo(janela).chars().take(200).collect();
        Some(json!({"programa": programa_de(self.pid(janela)), "titulo": titulo}))
    }

    /// Janelas de navegador, uma "aba" por janela: o X11 só mostra o título da aba ativa.
    fn navegadores(&mut self) -> Vec<Value> {
        let mut por_pid: HashMap<u32, (String, Vec<Value>)> = HashMap::new();
        for janela in self.janelas() {
            let pid = self.pid(janela);
            let programa = programa_de(pid);
            if !comum::eh_navegador(&programa) {
                continue;
            }
            let titulo = self.titulo(janela);
            let pagina = titulo
                .rsplit_once(" - ")
                .or_else(|| titulo.rsplit_once(" — "))
                .map_or(titulo.as_str(), |(p, _)| p)
                .to_string();
            por_pid
                .entry(pid)
                .or_insert_with(|| (programa, Vec::new()))
                .1
                .push(json!({"titulo": pagina, "ativa": true, "dominio": null}));
        }
        por_pid
            .into_iter()
            .map(|(pid, (programa, abas))| json!({"programa": programa, "pid": pid, "abas": abas}))
            .collect()
    }

    /// Tela inteira (todos os monitores), reduzida a `largura_max`, em JPEG.
    fn capturar(&mut self, largura_max: u32) -> Result<(Vec<u8>, u32, u32), String> {
        let geometria = self
            .conexao
            .get_geometry(self.raiz)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?;
        let (largura, altura) = (geometria.width as u32, geometria.height as u32);
        if largura == 0 || altura == 0 {
            return Err("sem tela para capturar".into());
        }
        let imagem = self
            .conexao
            .get_image(
                ImageFormat::Z_PIXMAP,
                self.raiz,
                0,
                0,
                largura as u16,
                altura as u16,
                !0,
            )
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| format!("captura: {e}"))?;
        if imagem.depth < 24 || imagem.data.len() < (largura * altura * 4) as usize {
            return Err(format!(
                "formato de tela não suportado (profundidade {})",
                imagem.depth
            ));
        }
        let escala = (largura_max as f64 / largura as f64).min(1.0);
        let (destino_l, destino_a) = (
            ((largura as f64 * escala).round() as u32).max(1),
            ((altura as f64 * escala).round() as u32).max(1),
        );
        // Média de cada bloco (fica legível ao reduzir); pixel X11 de 32 bits: azul, verde, vermelho.
        let mut rgb = Vec::with_capacity((destino_l * destino_a * 3) as usize);
        for y in 0..destino_a {
            let (y0, y1) = (
                y * altura / destino_a,
                ((y + 1) * altura / destino_a).max(y * altura / destino_a + 1),
            );
            for x in 0..destino_l {
                let (x0, x1) = (
                    x * largura / destino_l,
                    ((x + 1) * largura / destino_l).max(x * largura / destino_l + 1),
                );
                let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
                for yy in (y0..y1).step_by(((y1 - y0) / 2).max(1) as usize) {
                    for xx in (x0..x1).step_by(((x1 - x0) / 2).max(1) as usize) {
                        let i = ((yy * largura + xx) * 4) as usize;
                        b += imagem.data[i] as u32;
                        g += imagem.data[i + 1] as u32;
                        r += imagem.data[i + 2] as u32;
                        n += 1;
                    }
                }
                rgb.extend_from_slice(&[(r / n) as u8, (g / n) as u8, (b / n) as u8]);
            }
        }
        let mut jpeg = Vec::new();
        jpeg_encoder::Encoder::new(&mut jpeg, 75)
            .encode(
                &rgb,
                destino_l as u16,
                destino_a as u16,
                jpeg_encoder::ColorType::Rgb,
            )
            .map_err(|e| format!("jpeg: {e}"))?;
        Ok((jpeg, destino_l, destino_a))
    }

    /// Pede ao gerenciador de janelas: em todas as áreas de trabalho e, se for o caso, fora da
    /// barra de tarefas (EWMH).
    fn fixar(&self, janela: Window, fora_da_barra: bool) -> Result<(), String> {
        let mascara = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        let mandar = |tipo: u32, dados: [u32; 5]| -> Result<(), String> {
            let evento = ClientMessageEvent::new(32, janela, tipo, dados);
            self.conexao
                .send_event(false, self.raiz, mascara, evento)
                .map_err(|e| e.to_string())?;
            Ok(())
        };
        mandar(self.atomos.estado, [1, self.atomos.fixa, 0, 1, 0])?;
        mandar(
            self.atomos.estado,
            [
                if fora_da_barra { 1 } else { 0 },
                self.atomos.fora_da_barra,
                0,
                1,
                0,
            ],
        )?;
        mandar(self.atomos.area, [0xFFFF_FFFF, 1, 0, 0, 0])?;
        self.conexao.flush().map_err(|e| e.to_string())
    }
}

/// Nome do programa pelo pid (o executável, como "chrome" ou "firefox").
fn programa_de(pid: u32) -> String {
    if pid == 0 {
        return "?".into();
    }
    std::fs::read_link(format!("/proc/{pid}/exe"))
        .ok()
        .and_then(|c| c.file_name().map(|n| n.to_string_lossy().into_owned()))
        .or_else(|| {
            std::fs::read_to_string(format!("/proc/{pid}/comm"))
                .ok()
                .map(|c| c.trim().to_string())
        })
        .unwrap_or_else(|| "?".into())
}

/// Mantém a janela do app em todas as áreas de trabalho (e a pílula fora da barra de tarefas).
/// Só repete o pedido quando a janela ou o modo mudam.
pub fn fixar_janela(janela_x11: u32, fora_da_barra: bool) -> Result<(), String> {
    use std::sync::Mutex;
    static FEITO: Mutex<Option<(u32, bool)>> = Mutex::new(None);
    static TELA: Mutex<Option<Tela>> = Mutex::new(None);
    let mut feito = FEITO.lock().unwrap_or_else(|e| e.into_inner());
    if *feito == Some((janela_x11, fora_da_barra)) {
        return Ok(());
    }
    let mut tela = TELA.lock().unwrap_or_else(|e| e.into_inner());
    if tela.is_none() {
        *tela = Some(Tela::abrir()?);
    }
    tela.as_ref().unwrap().fixar(janela_x11, fora_da_barra)?;
    *feito = Some((janela_x11, fora_da_barra));
    Ok(())
}
