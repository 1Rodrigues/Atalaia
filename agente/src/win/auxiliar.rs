//! Auxiliar na sessão do estudante.
//!
//! Serviços do Windows vivem na "sessão 0": não enxergam janelas nem conseguem desenhar na tela.
//! Durante uma avaliação o núcleo abre, na sessão de quem está logado, o app do aluno
//! (`atalaia-aluno.exe`, instalado ao lado do agente) ou, sem ele, este mesmo executável no papel
//! `auxiliar`. Os dois usam a biblioteca `atalaia-sessao`, que conversa com o núcleo por um canal
//! nomeado e, na sessão do aluno:
//!
//! 1. olha os TÍTULOS das janelas e avisa o núcleo só quando um deles contém uma palavra da lista
//!    do professor ("ChatGPT", "Copilot"...); título que não casa nunca sai da sessão do estudante;
//! 2. manda a janela em foco (programa e título), que vai no sinal para o painel;
//! 3. atende os pedidos do professor que precisam da tela: captura, abas, fechar aba;
//! 4. fecha a aba de um site proibido quando a política manda (`fechar_abas`).
//!
//! O app mostra o aviso de monitoramento, mensagens, a tela de bloqueio e a pausa. O auxiliar
//! deste executável faz o mesmo de um jeito simples (faixa no topo, caixas de mensagem e uma
//! janela que cobre a tela), para o agente funcionar mesmo sem o app.
//!
//! O auxiliar roda com a conta do estudante, então ele pode encerrá-lo ou suspendê-lo. O núcleo
//! percebe o silêncio em poucos segundos, alerta o professor e abre outro.

use super::adaptadores::sessoes;
use super::processo;
use super::util::{nulo, w, Alca};
use crate::detectores::{Contexto, Detector, EmThread, Emissor};
use crate::protocolo::{novo_id, ALERTA, AVISO};
use atalaia_sessao::{DoAluno, ParaTela};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HANDLE, HWND, LocalFree, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect, InvalidateRect,
    SetBkMode, SetTextColor, DT_CENTER, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, PAINTSTRUCT};
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{ReadFile, WriteFile, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId,
    GetNamedPipeClientSessionId, PIPE_READMODE_MESSAGE, PIPE_TYPE_MESSAGE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT};
use windows_sys::Win32::System::RemoteDesktop::WTSQueryUserToken;
use windows_sys::Win32::System::Threading::{CreateProcessAsUserW, WaitForSingleObject, PROCESS_INFORMATION, STARTUPINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CANO: &str = r"\\.\pipe\atalaia-auxiliar";
const APP_DO_ALUNO: &str = "atalaia-aluno.exe";
const TEXTO_DA_FAIXA: &str = "AVALIAÇÃO EM ANDAMENTO  ·  este computador está sendo monitorado (Atalaia)";
/// Texto do aviso de monitoramento; manter alinhado à tela "Estou ciente" do app do aluno.
const TEXTO_DO_AVISO: &str = "Este computador está sendo monitorado durante a avaliação.\n\n\
Enquanto a avaliação durar, o professor vê:\n\
  • os programas abertos e as extensões de IA nos editores e navegadores;\n\
  • os sites acessados (só o nome do site, não o conteúdo das páginas);\n\
  • o programa e o título da janela que você está usando;\n\
  • os títulos das abas do navegador, quando ele pedir;\n\
  • uma imagem da tela, somente após você conferir a prévia no app e autorizar o envio;\n\
  • dispositivos conectados (pendrive, celular, outra rede);\n\
  • tentativas de encerrar o monitoramento.\n\n\
Programas e sites proibidos podem ser fechados automaticamente.\n\n\
Não são lidos teclas digitadas, área de transferência ou arquivos. Títulos e imagens da tela \
podem mostrar conteúdo pessoal: confira a prévia antes de autorizar o envio. \
Os registros ficam apenas no computador do professor, na rede do \
laboratório. O monitoramento termina quando o professor encerra a avaliação.\n\n\
Clique em OK para confirmar que está ciente.";

// ================================================================== lado do núcleo (serviço)

type Retorno = Box<dyn FnOnce(Value) + Send>;

struct Central {
    emissor: Option<Emissor>,
    palavras: Vec<String>,
    pagina_bloqueio: bool,
    regras_de_site: Value,
    politica: Option<std::sync::Arc<crate::politica::Politica>>,
    /// sessão do Windows -> último contato do app (ou do auxiliar)
    vistos: HashMap<u32, Instant>,
    /// Última mensagem de cada tipo que define a tela (sessão, aluno, bloqueio): quem conecta
    /// depois recebe essas primeiro.
    retrato: BTreeMap<String, Value>,
    /// O que ainda vai para a tela de cada sessão do Windows.
    saida: HashMap<u32, Vec<Value>>,
    /// Pedidos à espera de cada sessão do Windows.
    pedidos: HashMap<u32, Vec<Value>>,
    /// id do pedido -> quem espera a resposta.
    esperando: HashMap<String, Retorno>,
    /// Janela em foco na sessão do aluno: (programa, título).
    janela: Option<(Value, Instant)>,
    /// Fechamentos de aba pedidos pela política, por domínio (para não repetir a cada consulta).
    fechando: HashMap<String, Instant>,
}

static ESCUTA_LIGADA: AtomicBool = AtomicBool::new(false);

fn central() -> std::sync::MutexGuard<'static, Central> {
    static CENTRAL: std::sync::OnceLock<Mutex<Central>> = std::sync::OnceLock::new();
    CENTRAL.get_or_init(|| Mutex::new(Central {
        emissor: None, palavras: Vec::new(), pagina_bloqueio: true, regras_de_site: Value::Null, politica: None, vistos: HashMap::new(), retrato: BTreeMap::new(),
        saida: HashMap::new(), pedidos: HashMap::new(), esperando: HashMap::new(), janela: None, fechando: HashMap::new(),
    })).lock().unwrap_or_else(|envenenado| envenenado.into_inner())
}

/// O aluno confirmou quem é e que está ciente: fica no disco para o núcleo que reiniciar no meio
/// da avaliação não pedir de novo (ver [`para_tela`]).
fn arquivo_ciente() -> std::path::PathBuf {
    crate::estado::pasta().join("ciente.json")
}

/// A avaliação (pelo início) e a matrícula do retrato, quando o aluno está aceito.
fn chave_ciente(retrato: &BTreeMap<String, Value>) -> Option<Value> {
    let inicio = retrato.get("sessao").map(|s| s["inicio"].clone()).filter(|i| !i.is_null())?;
    let aluno = retrato.get("aluno").filter(|a| a["recusado"] != true && a["nome"].as_str().is_some_and(|n| !n.is_empty()))?;
    let matricula = aluno["matricula"].as_str().filter(|m| !m.is_empty())?;
    Some(json!({"inicio": inicio, "matricula": matricula}))
}

/// Em que ligação do computador e em que login do Windows a ciência vale: depois de reiniciar,
/// sair da conta ou trocar de usuário, o aluno saiu da sessão de trabalho e não volta sozinho.
pub fn momento_do_windows() -> Value {
    json!({"ligado": super::plataforma::ligado_em().round() as i64, "logon": super::adaptadores::logon_do_console()})
}

fn mesmo_momento(guardado: &Value) -> bool {
    crate::estado::mesmo_momento(guardado, &momento_do_windows())
}

fn guardar_ciente(retrato: &BTreeMap<String, Value>) {
    if let Some(chave) = chave_ciente(retrato) {
        let marca = json!({"chave": chave, "windows": momento_do_windows()});
        let _ = crate::estado::gravar_atomico(&arquivo_ciente(), marca.to_string().as_bytes());
    }
}

fn esquecer_ciente(retrato: &mut BTreeMap<String, Value>) {
    retrato.remove("z_monitorado");
    let _ = std::fs::remove_file(arquivo_ciente());
}

fn ciente_guardado(retrato: &BTreeMap<String, Value>) -> bool {
    let Some(chave) = chave_ciente(retrato) else { return false };
    std::fs::read(arquivo_ciente()).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .is_some_and(|g| g["chave"] == chave && mesmo_momento(&g["windows"]))
}

pub fn presente() -> bool {
    ESCUTA_LIGADA.load(Ordering::Acquire)
        && central().vistos.values().any(|v| v.elapsed() < Duration::from_secs(4))
}

/// Manda uma novidade para a tela do aluno (app ou auxiliar), já e para quem conectar depois.
pub fn para_tela(novidade: &ParaTela) {
    let linha = novidade.para_json();
    let mut central = central();
    let tipo = linha["t"].as_str().unwrap_or("").to_string();
    match tipo.as_str() {
        "sessao" | "aluno" | "bloquear_tela" => {
            if tipo == "sessao" && (linha["estado"] == "encerrada"
                || central.retrato.get("sessao").is_some_and(|s| s["inicio"] != linha["inicio"])) {
                esquecer_ciente(&mut central.retrato);
            }
            if tipo == "aluno" && (linha["recusado"] == true || central.retrato.get("aluno").is_some_and(|a| a["matricula"] != linha["matricula"])) {
                esquecer_ciente(&mut central.retrato);
            }
            central.retrato.insert(tipo.clone(), linha.clone());
        }
        "encerrar" => {
            esquecer_ciente(&mut central.retrato);
            central.retrato.clear();
        }
        _ => {}
    }
    if !central.retrato.contains_key("z_monitorado") {
        if tipo == "aluno" && ciente_guardado(&central.retrato) {
            // O núcleo reiniciou (atualização, queda do serviço, PC reiniciado) com a mesma
            // avaliação e o mesmo aluno, que já tinha confirmado: volta direto a "Monitorado".
            central.retrato.insert("z_monitorado".into(), ParaTela::Monitorado.para_json());
            guardar_ciente(&central.retrato);
            for fila in central.saida.values_mut() {
                fila.push(linha.clone());
                fila.push(ParaTela::Monitorado.para_json());
            }
            return;
        }
    }
    for fila in central.saida.values_mut() {
        fila.push(linha.clone());
    }
}

/// Janela em foco na sessão do aluno, se o app mandou nos últimos segundos.
pub fn janela_em_foco() -> Option<Value> {
    central().janela.as_ref().filter(|(_, quando)| quando.elapsed() < Duration::from_secs(5)).map(|(j, _)| j.clone())
}

/// Pede algo que só a sessão do aluno faz (captura, abas, fechar aba). `retorno` recebe a
/// resposta, ou o erro se o app não estiver aberto ou não responder a tempo.
pub fn pedir(mut pedido: Value, espera: Duration, retorno: Retorno) {
    let id = novo_id();
    pedido["id"] = json!(id);
    {
        let mut central = central();
        let alvo = central.vistos.iter().filter(|(_, v)| v.elapsed() < Duration::from_secs(4))
            .max_by_key(|(_, v)| **v).map(|(sessao, _)| *sessao);
        let Some(alvo) = alvo else {
            drop(central);
            retorno(json!({"ok": false, "erro": "o app do aluno não está aberto nesta máquina"}));
            return;
        };
        central.pedidos.entry(alvo).or_default().push(pedido);
        central.esperando.insert(id.clone(), retorno);
    }
    let _ = std::thread::Builder::new().name("pedido".into()).stack_size(64 * 1024).spawn(move || {
        std::thread::sleep(espera);
        let esquecido = central().esperando.remove(&id);
        if let Some(retorno) = esquecido {
            retorno(json!({"ok": false, "erro": "o app do aluno não respondeu a tempo"}));
        }
    });
}

fn gravidade_de_aba(politica: Option<&crate::politica::Politica>, dominio: &str) -> &'static str {
    politica.map_or(AVISO, |p| p.gravidade_de_site(dominio))
}

/// Site proibido acessado por um navegador: se a política manda, fecha a aba e avisa o aluno.
pub fn fechar_site(dominio: &str, programa: &str, pid: u32) {
    {
        let mut central = central();
        if central.emissor.is_none() || central.fechando.get(dominio).is_some_and(|q| q.elapsed() < Duration::from_secs(12)) {
            return;
        }
        central.fechando.retain(|_, q| q.elapsed() < Duration::from_secs(60));
        central.fechando.insert(dominio.to_string(), Instant::now());
    }
    let (dominio, programa) = (dominio.to_string(), programa.to_string());
    pedir(json!({"acao": "fechar_site", "dominio": dominio}), Duration::from_secs(12), Box::new(move |resposta| {
        central().fechando.remove(&dominio);
        if resposta["ok"] != true {
            return;
        }
        let aberto = resposta["dominio"].as_str().unwrap_or(&dominio).to_string();
        let (emissor, gravidade) = {
            let central = central();
            (central.emissor.clone(), gravidade_de_aba(central.politica.as_deref(), &aberto))
        };
        if let Some(emissor) = emissor {
            emissor.emitir("aba_fechada", gravidade, &format!("Aba de {aberto} fechada pelo agente (site não permitido)"),
                json!({"dominio": aberto, "programa": resposta["programa"].as_str().unwrap_or(&programa),
                       "pid": resposta["pid"].as_u64().unwrap_or(pid as u64), "motivo": "politica"}));
        }
        para_tela(&ParaTela::SiteBloqueado { dominio: aberto });
    }));
}

fn meu_executavel() -> String {
    std::env::current_exe().map(|c| c.display().to_string()).unwrap_or_default()
}

/// O app do aluno instalado ao lado do agente (só o administrador escreve nessa pasta).
fn app_do_aluno() -> Option<String> {
    let app = std::env::current_exe().ok()?.parent()?.join(APP_DO_ALUNO);
    app.exists().then(|| app.display().to_string())
}

unsafe fn ler(cano: HANDLE) -> Option<Value> {
    let mut tudo = Vec::new();
    let mut bloco = vec![0u8; 64 * 1024];
    loop {
        let mut lidos = 0u32;
        let ok = ReadFile(cano, bloco.as_mut_ptr(), bloco.len() as u32, &mut lidos, nulo()) != 0;
        tudo.extend_from_slice(&bloco[..lidos as usize]);
        if ok {
            break;
        }
        // 234 = ERROR_MORE_DATA: a mensagem (uma captura, por exemplo) não coube no bloco.
        if super::util::ultimo_erro() != 234 || tudo.len() > 16 * 1024 * 1024 {
            return None;
        }
    }
    serde_json::from_slice(&tudo).ok()
}

unsafe fn escrever(cano: HANDLE, mensagem: &Value) -> bool {
    let texto = mensagem.to_string();
    let mut escritos = 0u32;
    WriteFile(cano, texto.as_ptr(), texto.len() as u32, &mut escritos, nulo()) != 0
}

/// O que o aluno fez no app vira evento para o professor.
fn registrar_acao(emissor: &Emissor, acao: DoAluno) {
    let (tipo, gravidade, descricao) = acao.evento();
    emissor.emitir_espacado(&format!("aluno|{tipo}"), Duration::from_secs(2), tipo, gravidade, descricao, acao.detalhes());
}

fn atender(cano: Alca) {
    unsafe {
        // Só o próprio agente ou o app do aluno instalado ao lado dele são aceitos do outro lado.
        let (mut pid, mut sessao) = (0u32, 0u32);
        GetNamedPipeClientProcessId(cano.0, &mut pid);
        GetNamedPipeClientSessionId(cano.0, &mut sessao);
        let caminho = processo::info(pid, None, 0).and_then(|p| p.caminho).unwrap_or_default();
        let legitimo = !caminho.is_empty()
            && (caminho.eq_ignore_ascii_case(&meu_executavel()) || app_do_aluno().is_some_and(|a| caminho.eq_ignore_ascii_case(&a)));
        if !legitimo {
            if let Some(emissor) = central().emissor.clone() {
                emissor.emitir_espacado("auxiliar_falso", Duration::from_secs(60), "auxiliar_falso", ALERTA,
                    "Um programa tentou se passar pelo app do aluno do Atalaia", json!({"pid": pid, "caminho": caminho}));
            }
            return;
        }
        {
            let mut central = central();
            let retrato: Vec<Value> = central.retrato.values().cloned().collect();
            central.saida.insert(sessao, retrato);
        }
        while let Some(estado) = ler(cano.0) {
            let mut prontos: Vec<(Retorno, Value)> = Vec::new();
            let resposta = {
                let mut central = central();
                central.vistos.insert(sessao, Instant::now());
                let ativa = central.emissor.is_some();
                if let Some(emissor) = central.emissor.clone() {
                    for janela in estado["janelas"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
                        let (palavra, programa) = (janela["palavra"].as_str().unwrap_or("?"), janela["programa"].as_str().unwrap_or("?"));
                        let titulo: String = janela["titulo"].as_str().unwrap_or("").chars().take(120).collect();
                        let na_frente = janela["foco"].as_bool() == Some(true);
                        let foco = if na_frente { "em primeiro plano" } else { "aberta" };
                        // A mesma janela parada atrás das outras não é uma ocorrência nova a cada volta;
                        // na frente, o aluno está usando: repete com espaço menor.
                        let (chave, espaco) = if na_frente { ("frente", 120) } else { ("fundo", 900) };
                        let busca = crate::politica::eh_navegador(programa) && crate::politica::titulo_e_busca(&titulo);
                        let gravidade = if busca { AVISO } else { ALERTA };
                        emissor.emitir_espacado(&format!("janela|{programa}|{palavra}|{titulo}|{chave}"), Duration::from_secs(espaco), "janela_ia", gravidade,
                            &format!("Janela {foco} com \"{palavra}\" no título: {titulo} ({programa})"),
                            json!({"palavra": palavra, "programa": programa, "titulo": titulo, "foco": janela["foco"]}));
                    }
                    for fechada in estado["abas_fechadas"].as_array().into_iter().flatten().take(100) {
                        let dominio: String = fechada["dominio"].as_str().unwrap_or("").chars().take(253).collect();
                        let gravidade = gravidade_de_aba(central.politica.as_deref(), &dominio);
                        emissor.emitir("aba_fechada", gravidade, &format!("Aba de {dominio} fechada pelo agente (site não permitido)"), fechada.clone());
                    }
                    for acao in estado["do_aluno"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
                        if let Some(acao) = DoAluno::de_json(acao) {
                            if acao == DoAluno::Ciente && central.retrato.get("aluno").is_some_and(|a| a["nome"].as_str().is_some_and(|n| !n.is_empty()) && a["recusado"] != true) {
                                central.retrato.insert("z_monitorado".into(), ParaTela::Monitorado.para_json());
                                guardar_ciente(&central.retrato);
                            }
                            if matches!(acao, DoAluno::NaoSouEu | DoAluno::Identificar { .. }) {
                                esquecer_ciente(&mut central.retrato);
                            }
                            // Quem o agente reapresenta à central se a linha cair antes da resposta.
                            match &acao {
                                DoAluno::Identificar { matricula } => crate::estado::guardar_aluno(matricula, crate::estado::situacao::ENVIADA),
                                DoAluno::NaoSouEu => crate::estado::esquecer_aluno(),
                                _ => {}
                            }
                            registrar_acao(&emissor, acao);
                        }
                    }
                }
                if ativa && estado["janela"].is_object() {
                    let janela = &estado["janela"];
                    let programa: String = janela["programa"].as_str().unwrap_or("").chars().take(80).collect();
                    let titulo: String = janela["titulo"].as_str().unwrap_or("").chars().take(200).collect();
                    central.janela = Some((json!({"programa": programa, "titulo": titulo}), Instant::now()));
                }
                for resposta in estado["respostas"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
                    if let Some(retorno) = resposta["id"].as_str().and_then(|id| central.esperando.remove(id)) {
                        prontos.push((retorno, resposta.clone()));
                    }
                }
                let sessao_tela = central.retrato.get("sessao").cloned().unwrap_or(Value::Null);
                json!({
                    "ativa": ativa,
                    "palavras": central.palavras,
                    "regras_de_site": if ativa { central.regras_de_site.clone() } else { Value::Null },
                    "pagina_bloqueio": central.pagina_bloqueio,
                    "disciplina": sessao_tela["disciplina"],
                    "inicio": sessao_tela["inicio"],
                    "permitidos": sessao_tela["permitidos"],
                    "para_tela": central.saida.get_mut(&sessao).map(std::mem::take).unwrap_or_default(),
                    "pedidos": if ativa { central.pedidos.remove(&sessao).unwrap_or_default() } else { Vec::new() },
                })
            };
            for (retorno, resposta) in prontos {
                retorno(resposta);
            }
            if !escrever(cano.0, &resposta) {
                break;
            }
        }
        let mut central = central();
        central.vistos.remove(&sessao);
        central.saida.remove(&sessao);
        central.pedidos.remove(&sessao);                 // quem espera recebe o erro no prazo
    }
}

fn escutar() {
    unsafe {
        // SYSTEM e Administradores: tudo. Usuários interativos: ler e escrever no cano.
        let mut descritor: *mut c_void = nulo();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(w("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)(A;;GRGW;;;AU)").as_ptr(), 1, &mut descritor, nulo());
        let atributos = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: descritor, bInheritHandle: 0 };
        loop {
            let cano = CreateNamedPipeW(w(CANO).as_ptr(), PIPE_ACCESS_DUPLEX, PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT,
                                        PIPE_UNLIMITED_INSTANCES, 64 * 1024, 64 * 1024, 0, &atributos);
            let Some(cano) = Alca::nova(cano) else {
                std::thread::sleep(Duration::from_secs(2));
                continue;
            };
            if ConnectNamedPipe(cano.0, nulo()) == 0 && super::util::ultimo_erro() != 535 {
                continue;
            }
            let _ = std::thread::Builder::new().name("auxiliar".into()).stack_size(256 * 1024).spawn(move || atender(cano));
        }
        #[allow(unreachable_code)]
        { LocalFree(descritor); }
    }
}

/// Abre o app do aluno (ou, sem ele, o auxiliar deste executável) na sessão indicada, com a
/// conta de quem está logado nela. Devolve o pid.
fn abrir_na_sessao(sessao: u32) -> Option<(u32, Alca)> {
    unsafe {
        let mut token: HANDLE = nulo();
        if WTSQueryUserToken(sessao, &mut token) == 0 {
            return None;
        }
        let token = Alca(token);
        let mut ambiente: *mut c_void = nulo();
        CreateEnvironmentBlock(&mut ambiente, token.0, 0);
        let (exe, linha) = match app_do_aluno() {
            Some(app) => (app.clone(), format!("\"{app}\" --agente")),
            None => (meu_executavel(), format!("\"{}\" auxiliar", meu_executavel())),
        };
        let mut linha = w(&linha);
        let mut area = w("winsta0\\default");
        let mut inicio: STARTUPINFOW = std::mem::zeroed();
        inicio.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        inicio.lpDesktop = area.as_mut_ptr();
        let mut info: PROCESS_INFORMATION = std::mem::zeroed();
        // 0x400 = ambiente em Unicode; 0x08000000 = sem janela de console.
        // O proprietário SYSTEM impede que o aluno reescreva a DACL para encerrar o app.
        // Administradores continuam podendo fazer manutenção; a sessão só pode consultar.
        let mut descritor: *mut c_void = nulo();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(w("O:SYG:SYD:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x00121410;;;IU)").as_ptr(), 1, &mut descritor, nulo()) == 0 {
            if !ambiente.is_null() { DestroyEnvironmentBlock(ambiente); }
            return None;
        }
        let seguranca = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descritor, bInheritHandle: 0 };
        let ok = CreateProcessAsUserW(token.0, w(&exe).as_ptr(), linha.as_mut_ptr(), &seguranca, std::ptr::null(), 0,
                                      0x0000_0400 | 0x0800_0000, ambiente, std::ptr::null(), &inicio, &mut info);
        windows_sys::Win32::Foundation::LocalFree(descritor);
        if !ambiente.is_null() {
            DestroyEnvironmentBlock(ambiente);
        }
        if ok == 0 {
            return None;
        }
        let _t = Alca(info.hThread);
        Some((info.dwProcessId, Alca(info.hProcess)))
    }
}

/// Encerra todos os auxiliares e apps do aluno (instalação e desinstalação).
pub fn encerrar_todos() {
    let eu = std::process::id();
    for (pid, _, nome) in processo::retrato() {
        if pid == eu {
            continue;
        }
        if nome.eq_ignore_ascii_case(APP_DO_ALUNO) {
            processo::encerrar(pid);
        } else if nome.eq_ignore_ascii_case("atalaia-agente.exe") {
            if let Some(info) = processo::info(pid, None, 0) {
                if info.cmdline.iter().any(|a| a == "auxiliar") {
                    processo::encerrar(pid);
                }
            }
        }
    }
}

/// Durante a avaliação: garante um app do aluno (ou auxiliar) vivo em cada sessão ativa.
pub fn detector() -> Box<dyn Detector> {
    EmThread::novo("auxiliar", |contexto: Contexto| {
        let atualizar = |central: &mut Central| {
            let politica = contexto.politica();
            central.palavras = politica.palavras_janela.clone();
            central.pagina_bloqueio = politica.pagina_bloqueio;
            central.regras_de_site = if politica.fechar_abas { politica.regras_de_site() } else { Value::Null };
            central.politica = Some(politica);
        };
        {
            let mut central = central();
            central.vistos.clear();
            central.emissor = Some(contexto.emissor.clone());
            atualizar(&mut central);
        }
        if !ESCUTA_LIGADA.swap(true, Ordering::AcqRel) {
            let _ = std::thread::Builder::new().name("cano".into()).stack_size(128 * 1024).spawn(escutar);
        }
        crate::estado::registrar(&format!("auxiliar de sessão: {}", app_do_aluno().unwrap_or_else(|| "faixa do próprio agente".into())));
        // sessão -> (pid, aberto em, já respondeu alguma vez)
        let mut abertos: HashMap<u32, (u32, Instant, bool, Alca)> = HashMap::new();
        loop {
            atualizar(&mut central());
            for sessao in sessoes().into_iter().filter(|s| s.estado == 0) {
                let contato = central().vistos.get(&sessao.id).map(|v| v.elapsed());
                let vivo = contato.map_or(false, |c| c < Duration::from_secs(4));
                let morreu = abertos.get(&sessao.id).is_some_and(|a| unsafe { WaitForSingleObject(a.3.0, 0) == 0 });
                match abertos.get_mut(&sessao.id) {
                    Some(aberto) if !morreu && vivo => aberto.2 = true,
                    Some(aberto) if !morreu && aberto.1.elapsed() < Duration::from_secs(8) => {}      // ainda subindo
                    Some(aberto) => {
                        // Estava de pé e calou: encerrado ou suspenso pelo estudante.
                        if aberto.2 {
                            contexto.emissor.emitir_espacado(&format!("auxiliar|{}", sessao.id), Duration::from_secs(10), "auxiliar_ausente", ALERTA,
                                &format!("App do aluno parou de responder na sessão de {} (encerrado ou suspenso); o agente abriu outro", sessao.usuario),
                                json!({"usuario": sessao.usuario, "sessao": sessao.id}));
                        }
                        processo::encerrar(aberto.0);
                        if let Some((pid, processo)) = abrir_na_sessao(sessao.id) {
                            *aberto = (pid, Instant::now(), false, processo);
                        } else {
                            aberto.1 = Instant::now();
                        }
                    }
                    None => {
                        if let Some((pid, processo)) = abrir_na_sessao(sessao.id) {
                            abertos.insert(sessao.id, (pid, Instant::now(), false, processo));
                        }
                    }
                }
            }
            if !contexto.dormir(Duration::from_millis(250)) {
                break;
            }
        }
        // Fim da avaliação: os apps recebem "ativa: false" e fecham sozinhos.
        {
            let mut central = central();
            central.emissor = None;
            central.janela = None;
            central.pedidos.clear();
        }
        std::thread::sleep(Duration::from_millis(1500));
        for (pid, _, _, _) in abertos.values() {
            processo::encerrar(*pid);
        }
    })
}

// ================================================================== lado do estudante (sessão)
//
// Auxiliar simples, usado quando o app do aluno não está instalado: a mesma biblioteca do app,
// com uma faixa no topo, caixas de mensagem e uma janela que cobre a tela no bloqueio e na pausa.

struct Tela {
    sessao: atalaia_sessao::Sessao,
    cobertura: usize,
    texto_cobertura: String,
}

// A sessão só é usada pela thread das janelas.
unsafe impl Send for Tela {}

static TELA: Mutex<Option<Tela>> = Mutex::new(None);

fn caixa(texto: String, titulo: &'static str, depois: Option<DoAluno>) {
    std::thread::spawn(move || unsafe {
        MessageBoxW(nulo(), w(&texto).as_ptr(), w(titulo).as_ptr(), MB_OK | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND);
        if let Some(acao) = depois {
            if let Some(tela) = TELA.lock().unwrap().as_ref() {
                tela.sessao.enviar(acao);
            }
        }
    });
}

unsafe fn cobrir(bloquear: bool, texto: String) {
    let mut guarda = TELA.lock().unwrap();
    let Some(tela) = guarda.as_mut() else { return };
    let janela = tela.cobertura as HWND;
    tela.texto_cobertura = if texto.trim().is_empty() { "Tela bloqueada pelo professor".into() } else { texto };
    drop(guarda);
    if bloquear {
        let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let (l, a) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
        SetWindowPos(janela, HWND_TOPMOST, x, y, l, a, SWP_SHOWWINDOW);
        InvalidateRect(janela, std::ptr::null(), 1);
    } else {
        ShowWindow(janela, SW_HIDE);
    }
}

unsafe fn novidades(faixa: HWND) {
    loop {
        let novidade = match TELA.lock().unwrap().as_ref() {
            Some(tela) => tela.sessao.proxima(),
            None => return,
        };
        let Some(novidade) = novidade else { break };
        match novidade {
            ParaTela::Mensagem { texto, de } => {
                caixa(if de.is_empty() { texto } else { format!("{texto}\n\n— {de}") }, "Atalaia — mensagem do professor", None);
            }
            ParaTela::BloquearTela { bloquear, texto } => cobrir(bloquear, texto),
            ParaTela::Encerrar => {
                PostQuitMessage(0);
                return;
            }
            ParaTela::Sessao { estado, .. } if estado == "encerrada" => {
                PostQuitMessage(0);
                return;
            }
            _ => {}
        }
    }
    let largura = GetSystemMetrics(SM_CXSCREEN);
    let l = 720.min(largura);
    SetWindowPos(faixa, HWND_TOPMOST, (largura - l) / 2, 0, l, 26, SWP_NOACTIVATE | SWP_SHOWWINDOW);
}

unsafe fn pintar(janela: HWND, cor: u32, texto: &str, quebra: bool) {
    let mut pintura: PAINTSTRUCT = std::mem::zeroed();
    let tinta = BeginPaint(janela, &mut pintura);
    let mut area: RECT = std::mem::zeroed();
    GetClientRect(janela, &mut area);
    let pincel = CreateSolidBrush(cor);
    FillRect(tinta, &area, pincel);
    DeleteObject(pincel);
    SetBkMode(tinta, 1);                                 // fundo transparente
    SetTextColor(tinta, 0x00FF_FFFF);
    let mut texto = w(texto);
    let formato = if quebra { DT_CENTER | DT_WORDBREAK } else { DT_CENTER | DT_VCENTER | DT_SINGLELINE };
    if quebra {
        area.top += (area.bottom - area.top) / 2 - 20;
    }
    DrawTextW(tinta, texto.as_mut_ptr(), -1, &mut area, formato);
    EndPaint(janela, &pintura);
}

unsafe extern "system" fn procedimento(janela: HWND, mensagem: u32, w_: WPARAM, l: LPARAM) -> LRESULT {
    match mensagem {
        WM_TIMER => {
            novidades(janela);
            0
        }
        WM_PAINT => {
            pintar(janela, 0x0020_20B4, TEXTO_DA_FAIXA, false);     // vermelho escuro (0x00BBGGRR)
            0
        }
        WM_CLOSE => 0,                                   // a faixa não fecha
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(janela, mensagem, w_, l),
    }
}

unsafe extern "system" fn procedimento_cobertura(janela: HWND, mensagem: u32, w_: WPARAM, l: LPARAM) -> LRESULT {
    match mensagem {
        WM_PAINT => {
            let texto = TELA.lock().unwrap().as_ref().map(|t| t.texto_cobertura.clone()).unwrap_or_default();
            pintar(janela, 0x0030_2018, &texto, true);
            0
        }
        WM_CLOSE => 0,
        _ => DefWindowProcW(janela, mensagem, w_, l),
    }
}

unsafe fn registrar_classe(nome: &[u16], procedimento: WNDPROC) {
    let mut registro: WNDCLASSW = std::mem::zeroed();
    registro.lpfnWndProc = procedimento;
    registro.hInstance = GetModuleHandleW(std::ptr::null());
    registro.lpszClassName = nome.as_ptr();
    RegisterClassW(&registro);
}

/// Papel `auxiliar`: roda na sessão do estudante até a avaliação acabar.
pub fn rodar() -> Result<(), String> {
    unsafe {
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let sessao = atalaia_sessao::conectar()?;
        let modulo = GetModuleHandleW(std::ptr::null());
        let (classe, classe_cobertura) = (w("AtalaiaFaixa"), w("AtalaiaCobertura"));
        registrar_classe(&classe, Some(procedimento));
        registrar_classe(&classe_cobertura, Some(procedimento_cobertura));
        let faixa = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                                    classe.as_ptr(), w("Atalaia").as_ptr(), WS_POPUP, 0, 0, 720, 26, nulo(), nulo(), modulo, std::ptr::null());
        let cobertura = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, classe_cobertura.as_ptr(), w("Atalaia").as_ptr(), WS_POPUP,
                                        0, 0, 100, 100, nulo(), nulo(), modulo, std::ptr::null());
        if faixa.is_null() || cobertura.is_null() {
            return Err(format!("não consegui criar as janelas do auxiliar (erro {})", super::util::ultimo_erro()));
        }
        SetLayeredWindowAttributes(faixa, 0, 225, LWA_ALPHA);
        *TELA.lock().unwrap() = Some(Tela { sessao, cobertura: cobertura as usize, texto_cobertura: String::new() });
        caixa(TEXTO_DO_AVISO.to_string(), "Atalaia — avaliação monitorada", Some(DoAluno::Ciente));
        SetTimer(faixa, 1, 300, None);
        let mut mensagem: MSG = std::mem::zeroed();
        while GetMessageW(&mut mensagem, nulo(), 0, 0) > 0 {
            TranslateMessage(&mensagem);
            DispatchMessageW(&mensagem);
        }
        TELA.lock().unwrap().take();
    }
    Ok(())
}
