//! Lado Windows da sessão do aluno.
//!
//! Uma thread conversa com o núcleo pelo canal nomeado `\\.\pipe\atalaia-auxiliar` (o mesmo do
//! auxiliar Win32): a cada meio segundo manda o estado da sessão do aluno e recebe a resposta.
//! O núcleo confere o executável de quem conecta; daqui, conferimos que do outro lado está um
//! serviço (sessão 0), e não um programa do aluno fingindo ser o núcleo.
//!
//! O que vai ao núcleo (formato interno ao agente; as mensagens da tela seguem `mensagens.rs`):
//! `{"t": "estado", "pid", "janelas": [títulos com palavra da lista], "janela": {programa,
//! titulo} da janela em foco, "respostas": [{id, ...}], "do_aluno": [{"t": "chamar"}, ...]}`.
//!
//! O que volta: `{"ativa", "palavras", "para_tela": [...], "pedidos": [{id, acao, ...}],
//! "pagina_bloqueio", "disciplina", "inicio", "permitidos"}`. Os pedidos (`captura`, `abas`, `fechar_aba`,
//! `fechar_site`) são atendidos aqui, na sessão do aluno, e respondidos na volta seguinte.
//!
//! Nada é olhado fora da avaliação (`ativa: false`): nem janela em foco, nem títulos.

mod abas;
mod cano;
mod tela;
pub use tela::seguir_area_virtual;
mod vigia;

use crate::{DoAluno, ParaTela, Sessao};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

/// O que a sessão do aluno precisa saber para atender os pedidos.
#[derive(Clone, Default)]
pub(crate) struct Regras {
    pub palavras: Vec<String>,
    pub valida: Arc<AtomicBool>,
    pub pagina_bloqueio: bool,
    pub disciplina: String,
    pub inicio: String,
    /// Sites que o professor liberou: a página de bloqueio mostra a lista.
    pub permitidos: Vec<String>,
    pub sites: Option<std::sync::Arc<crate::comum::RegrasDeSite>>,
}

pub fn conectar() -> Result<Sessao, String> {
    let cano = cano::Cano::abrir()?;
    let (para_tela, recebe_tela) = mpsc::channel();
    let (do_aluno, recebe_aluno) = mpsc::channel();
    std::thread::Builder::new()
        .name("atalaia-sessao".into())
        .spawn(move || conversar(cano, para_tela, recebe_aluno))
        .map_err(|e| format!("não consegui ligar a conversa com o agente: {e}"))?;
    Ok(Sessao::nova(recebe_tela, do_aluno))
}

/// Atende os pedidos numa thread própria (com o COM ligado nela): uma captura ou a leitura das
/// abas de um navegador cheio não pode calar a conversa com o núcleo, que acharia o app morto.
enum Retorno {
    Comando(Value),
    Captura(crate::captura::Pendente),
}

fn trabalhador(pedidos: Receiver<(Value, Regras)>, respostas: Sender<Retorno>) {
    let com = abas::Com::iniciar();
    for (pedido, regras) in pedidos {
        let retorno = if pedido["acao"] == "captura" && regras.valida.load(Ordering::Acquire) {
            let prazo = Instant::now() + Duration::from_secs(45);
            let largura = pedido["largura_max"]
                .as_u64()
                .unwrap_or(1600)
                .clamp(320, 3840) as i32;
            match tela::capturar(largura) {
                Ok((imagem, largura, altura)) => Retorno::Captura(crate::captura::Pendente {
                    id: pedido["id"].as_str().unwrap_or_default().into(),
                    imagem: Arc::new(imagem),
                    largura,
                    altura,
                    prazo,
                    sessao_valida: regras.valida.clone(),
                }),
                Err(erro) => Retorno::Comando(
                    json!({"id": pedido["id"], "ok": false, "erro": erro, "captura_local": true}),
                ),
            }
        } else {
            let mut atendido = if regras.valida.load(Ordering::Acquire) {
                atender(&com, &pedido, &regras)
            } else {
                json!({"ok": false, "erro": "avaliação encerrada"})
            };
            atendido["id"] = pedido["id"].clone();
            atendido["captura_local"] = json!(pedido["acao"] == "captura");
            Retorno::Comando(atendido)
        };
        if respostas.send(retorno).is_err() {
            return;
        }
    }
}

fn conversar(cano: cano::Cano, para_tela: Sender<ParaTela>, do_aluno: Receiver<DoAluno>) {
    let (manda_pedido, recebe_pedido) = mpsc::channel::<(Value, Regras)>();
    let (manda_resposta, recebe_resposta) = mpsc::channel::<Retorno>();
    let _ = std::thread::Builder::new()
        .name("atalaia-pedidos".into())
        .spawn(move || trabalhador(recebe_pedido, manda_resposta));
    let alvo = Arc::new(std::sync::Mutex::new(None));
    let (manda_fechada, recebe_fechada) = mpsc::channel();
    vigia::ligar(alvo.clone(), manda_fechada, para_tela.clone());
    let mut regras = Regras::default();
    let mut ativa_alguma_vez = false;
    let mut ociosas = 0u32;
    let mut respostas = Vec::<Value>::new();
    let mut prontas = Vec::<Retorno>::new();
    let mut relatadas: HashMap<String, Instant> = HashMap::new();
    let mut ativa = false;
    let mut inicio_sessao = Value::Null;
    let mut captura: Option<crate::captura::Pendente> = None;
    let mut captura_em_andamento = false;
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
        let (janelas, janela) = if ativa {
            (
                tela::titulos_com_palavras(&regras.palavras, &mut relatadas),
                tela::janela_em_foco(),
            )
        } else {
            (Vec::new(), None)
        };
        let fechadas: Vec<Value> = recebe_fechada.try_iter().collect();
        let estado = json!({"abas_fechadas": fechadas, "t": "estado", "pid": std::process::id(), "janelas": janelas, "janela": janela,
                            "respostas": std::mem::take(&mut respostas), "do_aluno": acoes});
        let Some(resposta) = cano.conversar(&estado) else {
            regras.valida.store(false, Ordering::Release);
            *alvo.lock().unwrap_or_else(|e| e.into_inner()) = None;
            let _ = para_tela.send(ParaTela::Encerrar);
            return;
        };
        ativa = resposta["ativa"].as_bool().unwrap_or(false);
        if !ativa || inicio_sessao != resposta["inicio"] {
            regras.valida.store(false, Ordering::Release);
            regras.valida = Arc::new(AtomicBool::new(ativa));
            inicio_sessao = resposta["inicio"].clone();
            if let Some(local) = captura.take() {
                let _ = para_tela.send(ParaTela::CancelarCaptura {
                    id: local.id.clone(),
                });
                respostas.push(local.responder(false));
                captura_em_andamento = false;
            }
        }
        regras.palavras = textos(&resposta["palavras"]);
        regras.pagina_bloqueio = resposta["pagina_bloqueio"].as_bool().unwrap_or(true);
        regras.disciplina = resposta["disciplina"].as_str().unwrap_or("").to_string();
        regras.inicio = resposta["inicio"]
            .as_f64()
            .map(hora_local)
            .unwrap_or_default();
        regras.permitidos = crate::mensagens::sites_permitidos(&resposta["permitidos"]);
        regras.sites = if ativa {
            crate::comum::RegrasDeSite::de_json(&resposta["regras_de_site"]).map(Arc::new)
        } else {
            None
        };
        *alvo.lock().unwrap_or_else(|e| e.into_inner()) = regras
            .sites
            .as_ref()
            .map(|sites| ((**sites).clone(), regras.clone()));
        for linha in resposta["para_tela"].as_array().into_iter().flatten() {
            if let Some(novidade) = ParaTela::de_json(linha) {
                if para_tela.send(novidade).is_err() {
                    regras.valida.store(false, Ordering::Release);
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
                let _ = manda_pedido.send((pedido.clone(), regras.clone()));
            }
        }
        if ativa {
            ativa_alguma_vez = true;
            ociosas = 0;
        } else {
            ociosas += 1;
            if ativa_alguma_vez || ociosas > 6 {
                regras.valida.store(false, Ordering::Release);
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

fn atender(com: &abas::Com, pedido: &Value, regras: &Regras) -> Value {
    match pedido["acao"].as_str() {
        Some("abas") => match com.navegadores() {
            Ok(navegadores) => json!({"ok": true, "navegadores": navegadores}),
            Err(erro) => json!({"ok": false, "erro": erro}),
        },
        Some("fechar_aba") => {
            let pid = pedido["pid"].as_u64().unwrap_or(0) as u32;
            let titulo = pedido["titulo"].as_str().unwrap_or("");
            com.fechar_por_titulo(pid, titulo, regras)
        }
        Some("fechar_site") => {
            let dominio = pedido["dominio"].as_str().unwrap_or("");
            com.fechar_por_dominio(dominio, regras)
        }
        _ => json!({"ok": false, "erro": "pedido desconhecido"}),
    }
}

fn textos(valor: &Value) -> Vec<String> {
    valor
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// "14:05" no fuso desta máquina, para a página de bloqueio.
fn hora_local(segundos: f64) -> String {
    use ::windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use ::windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    if segundos <= 0.0 {
        return String::new();
    }
    let intervalos = ((segundos + 11_644_473_600.0) * 10_000_000.0) as u64; // desde 1601, em 100 ns
    let arquivo = FILETIME {
        dwLowDateTime: intervalos as u32,
        dwHighDateTime: (intervalos >> 32) as u32,
    };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        if FileTimeToSystemTime(&arquivo, &mut utc).is_err()
            || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err()
        {
            return String::new();
        }
    }
    format!("{:02}:{:02}", local.wHour, local.wMinute)
}
