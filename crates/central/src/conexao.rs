//! Uma conexão com um agente, do aperto de mão ao adeus. Roda numa thread própria.
//!
//! Desafio HMAC → `ola` → `bemvindo`; depois o agente manda `sinal`, `eventos`, `resposta`,
//! `identificacao` e `despedida`, e a central manda o que estiver na fila de saída da máquina
//! (sessão, comandos, `aluno`). Quando a fila some (a máquina caiu pela vigia, foi substituída
//! por uma conexão nova ou esquecida), a thread fecha a linha e sai.

use crate::central::{Como, Interno, Maquina, Nucleo};
use crate::{agora, pareamento, AVISO, INFO, VERSAO_PROTOCOLO};
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::protocol::frame::coding::CloseCode;
use tungstenite::protocol::{CloseFrame, WebSocketConfig};
use tungstenite::{Message, WebSocket};

type Linha = WebSocket<rustls::StreamOwned<rustls::ServerConnection, TcpStream>>;

/// Até 4 MB por mensagem (uma captura em JPEG reduzido cabe com folga). Acima disso, só a
/// conexão de quem mandou cai.
const TAMANHO_MAXIMO: usize = 4 * 1024 * 1024;
/// Conexões esperando o `ola`: no total e por endereço.
const PENDENTES_TOTAL: usize = 64;
const PENDENTES_POR_IP: usize = 8;
/// Prazo para o `ola` (inclui o aperto de mão TLS).
const PRAZO_OLA: Duration = Duration::from_secs(5);
/// Tamanho máximo do `resumo` do sinal, serializado.
const LIMITE_RESUMO: usize = 2048;

/// Vaga de conexão pendente; libera ao sair (ou quando o `ola` confere).
struct Vaga {
    interno: Arc<Interno>,
    ip: std::net::IpAddr,
    ocupada: bool,
}

impl Vaga {
    fn pedir(interno: &Arc<Interno>, ip: std::net::IpAddr) -> Option<Vaga> {
        let mut pendentes = interno
            .pendentes_ip
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let total: usize = pendentes.values().sum();
        if total >= PENDENTES_TOTAL || pendentes.get(&ip).copied().unwrap_or(0) >= PENDENTES_POR_IP
        {
            return None;
        }
        *pendentes.entry(ip).or_default() += 1;
        Some(Vaga {
            interno: interno.clone(),
            ip,
            ocupada: true,
        })
    }

    fn liberar(&mut self) {
        if std::mem::take(&mut self.ocupada) {
            let mut pendentes = self
                .interno
                .pendentes_ip
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if let Some(n) = pendentes.get_mut(&self.ip) {
                *n -= 1;
                if *n == 0 {
                    pendentes.remove(&self.ip);
                }
            }
        }
    }
}

impl Drop for Vaga {
    fn drop(&mut self) {
        self.liberar();
    }
}

/// Id de máquina aceito: 8 a 64 letras, números, `_` ou `-` (o agente usa 32 hexadecimais).
pub(crate) fn formato_maquina(id: &str) -> bool {
    (8..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Resumo do sinal: objeto pequeno, com `usuario` em texto curto.
fn validar_resumo(resumo: &Value) -> Value {
    if !resumo.is_object() || resumo.to_string().len() > LIMITE_RESUMO {
        return json!({});
    }
    let mut limpo = resumo.clone();
    if let Some(usuario) = limpo.get("usuario") {
        let usuario: String = usuario.as_str().unwrap_or("").chars().take(60).collect();
        limpo["usuario"] = if usuario.is_empty() {
            Value::Null
        } else {
            json!(usuario)
        };
    }
    limpo
}

// O erro da resposta HTTP (404) é grande, mas só aparece quando alguém erra o caminho.
#[allow(clippy::result_large_err)]
pub fn atender(interno: Arc<Interno>, tcp: TcpStream, origem: SocketAddr) {
    // Antes da prova do segredo, qualquer um da rede chega aqui: limita quantos esperam.
    let Some(mut vaga) = Vaga::pedir(&interno, origem.ip()) else {
        crate::depurar(|| {
            format!("conexão de {origem} recusada: conexões demais esperando o pareamento")
        });
        return;
    };
    crate::depurar(|| format!("conexão TCP de {origem}"));
    let _ = tcp.set_nonblocking(false);
    let _ = tcp.set_nodelay(true);
    let _ = tcp.set_read_timeout(Some(PRAZO_OLA));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(5)));
    let Ok(tls) = rustls::ServerConnection::new(interno.tls.clone()) else {
        return;
    };
    let fluxo = rustls::StreamOwned::new(tls, tcp);
    let so_agente = |pedido: &Request, resposta: Response| -> Result<Response, ErrorResponse> {
        if pedido.uri().path() == "/agente" {
            Ok(resposta)
        } else {
            Err(tungstenite::http::Response::builder()
                .status(404)
                .body(None)
                .expect("resposta 404"))
        }
    };
    let config = WebSocketConfig {
        max_message_size: Some(TAMANHO_MAXIMO),
        max_frame_size: Some(TAMANHO_MAXIMO),
        ..WebSocketConfig::default()
    };
    let mut ws = match tungstenite::accept_hdr_with_config(fluxo, so_agente, Some(config)) {
        Ok(ws) => ws,
        Err(e) => {
            crate::depurar(|| format!("{origem}: TLS/WebSocket não fechou ({e})"));
            return;
        }
    };

    let Some((maquina_id, conexao, saida)) = apertar_maos(&interno, &mut ws, origem) else {
        return;
    };
    vaga.liberar();
    let _ = ws
        .get_ref()
        .sock
        .set_read_timeout(Some(Duration::from_millis(200)));

    loop {
        if interno.parar.load(Ordering::Acquire) {
            fechar(&mut ws, CloseCode::Away, "painel encerrado");
            return;
        }
        // Fila de saída: o que a central quer dizer ao agente.
        let mut caiu = false;
        loop {
            match saida.try_recv() {
                Ok(mensagem) => {
                    if ws.send(Message::Text(mensagem.to_string())).is_err() {
                        caiu = true;
                        break;
                    }
                }
                Err(TryRecvError::Empty) => break,
                // A central largou esta linha (vigia, conexão nova ou máquina esquecida).
                Err(TryRecvError::Disconnected) => {
                    fechar(&mut ws, CloseCode::Library(4409), "substituida");
                    return;
                }
            }
        }
        if caiu {
            break;
        }
        match ws.read() {
            Ok(Message::Text(texto)) => {
                let Ok(dados) = serde_json::from_str::<Value>(&texto) else {
                    continue;
                };
                let resposta = tratar(&mut interno.nucleo(), &maquina_id, &dados);
                if let Some(resposta) = resposta {
                    if ws.send(Message::Text(resposta.to_string())).is_err() {
                        break;
                    }
                }
            }
            Ok(Message::Close(_)) => break,
            // Ping do agente (a resposta sai sozinha) ou outro quadro: também é sinal de vida.
            Ok(_) => tocar(&interno, &maquina_id),
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                let _ = ws.flush();
            }
            Err(_) => break,
        }
    }

    // A linha caiu. Só marca a queda se esta ainda é a conexão atual da máquina.
    let mut nucleo = interno.nucleo();
    let atual = nucleo
        .maquinas
        .get(&maquina_id)
        .is_some_and(|m| m.conexao == conexao);
    if atual {
        let descricao = match nucleo
            .maquinas
            .get(&maquina_id)
            .and_then(|m| m.despedida.clone())
        {
            Some(motivo) => format!("Agente avisou antes de sair: {motivo}"),
            None => "Conexão caiu de repente (agente encerrado, máquina desligada ou rede cortada)"
                .to_string(),
        };
        crate::depurar(|| format!("{maquina_id} ({origem}) desconectou: {descricao}"));
        nucleo.marcar_desconectada(&maquina_id, &descricao);
    } else {
        crate::depurar(|| {
            format!("{maquina_id} ({origem}): conexão antiga encerrada (já havia outra)")
        });
    }
}

/// Desafio, conferência da assinatura, cadastro e boas-vindas.
/// Devolve o id da máquina, o número desta conexão e a fila de saída.
fn apertar_maos(
    interno: &Interno,
    ws: &mut Linha,
    origem: SocketAddr,
) -> Option<(String, u64, mpsc::Receiver<Value>)> {
    let desafio = pareamento::aleatorio_hex(16);
    ws.send(Message::Text(
        json!({"t": "desafio", "nonce": desafio, "v": VERSAO_PROTOCOLO}).to_string(),
    ))
    .ok()?;
    let Some(ola) = ler_json(ws) else {
        crate::depurar(|| format!("{origem}: não mandou o olá a tempo"));
        return None;
    };
    let maquina_id = ola["maquina_id"].as_str().unwrap_or("").to_string();
    if !formato_maquina(&maquina_id) {
        crate::depurar(|| format!("{origem}: olá com identificação inválida"));
        fechar(ws, CloseCode::Library(4400), "mensagem invalida");
        return None;
    }
    let assinatura_ok = pareamento::conferir(
        &interno.token,
        &format!("{desafio}|{maquina_id}"),
        ola["assinatura"].as_str().unwrap_or(""),
    );
    if ola["t"] != "ola"
        || ola["v"].as_i64() != Some(VERSAO_PROTOCOLO)
        || maquina_id.is_empty()
        || maquina_id == crate::central::MAQUINA_PAINEL
        || !assinatura_ok
    {
        crate::depurar(|| {
            format!(
            "{origem} ({maquina_id}, {}): pareamento inválido (assinatura {}, protocolo {}). A chave deste PC é de outra mesa ou de antes de \"Gerar nova chave\"",
            ola["hostname"].as_str().unwrap_or("?"), if assinatura_ok { "certa" } else { "errada" }, ola["v"])
        });
        fechar(ws, CloseCode::Library(4401), "pareamento invalido");
        return None;
    }

    let texto = |campo: &str, limite: usize| -> String {
        ola[campo]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(limite)
            .collect()
    };
    let (hostname, so, versao) = (texto("hostname", 80), texto("so", 80), texto("versao", 20));
    let hostname = if hostname.is_empty() {
        "?".to_string()
    } else {
        hostname
    };
    let usuario = texto("usuario", 80);
    let local = ola["local"]["laboratorio"]
        .as_str()
        .zip(ola["local"]["pc"].as_u64())
        .and_then(|(lab, pc)| {
            let lab: String = lab.trim().chars().take(32).collect();
            (!lab.is_empty() && (1..=9999).contains(&pc)).then_some((lab, pc as u32))
        });
    // Mesa de um laboratório: só entram os computadores instalados nele.
    if let (Some(fixo), Some((lab, pc))) = (&interno.laboratorio, &local) {
        if !lab.eq_ignore_ascii_case(fixo) {
            crate::depurar(|| {
                format!(
                    "{origem} ({hostname}): recusado, é do {lab} (PC {pc}) e esta mesa é do {fixo}"
                )
            });
            fechar(ws, CloseCode::Library(4403), "outro laboratorio");
            return None;
        }
    }
    crate::depurar(|| {
        format!(
            "{origem}: entrou {hostname} ({maquina_id}) · {} · agente {versao} · {so} · usuário {}",
            local
                .as_ref()
                .map(|(l, p)| format!("{l} PC {p}"))
                .unwrap_or_else(|| "sem lugar na planta".into()),
            if usuario.is_empty() {
                "nenhum"
            } else {
                usuario.as_str()
            }
        )
    });
    let recursos: Vec<String> = ola["recursos"]
        .as_array()
        .map(|lista| {
            lista
                .iter()
                .filter_map(|r| r.as_str())
                .map(|r| r.chars().take(40).collect())
                .take(40)
                .collect()
        })
        .unwrap_or_default();

    let (entrada, saida) = mpsc::channel();
    let (conexao, sessao) = {
        let mut nucleo = interno.nucleo();
        nucleo
            .banco
            .registrar_maquina(&maquina_id, &hostname, &so, &versao, local.as_ref())
            .ok()?;
        let salva = nucleo
            .banco
            .maquinas()
            .ok()?
            .into_iter()
            .find(|m| m.id == maquina_id)?;
        let conexao = nucleo.proxima_conexao;
        nucleo.proxima_conexao += 1;
        let maquina = nucleo
            .maquinas
            .entry(maquina_id.clone())
            .or_insert_with(|| Maquina::nova(salva.clone()));
        maquina.salva = salva;
        // Mesmo id com a linha antiga de pé: pode ser o agente reiniciado, mas também alguém
        // usando o segredo de outra máquina. Nunca em silêncio.
        let substituida = maquina.conectada && maquina.saida.is_some();
        let ip_anterior = maquina.ip.clone();
        maquina.ip = Some(origem.ip().to_string());
        maquina.saida = Some(entrada); // a fila antiga cai aqui: a conexão anterior se encerra
        maquina.conexao = conexao;
        maquina.conectada = true;
        maquina.ultimo_sinal = Instant::now();
        maquina.resumo = json!({"usuario": if usuario.is_empty() { None } else { Some(&usuario) }});
        maquina.recursos = recursos;
        maquina.despedida = None;
        let fora = maquina.caiu_em.take().map(|caiu| agora() - caiu);
        let ip_novo = origem.ip().to_string();
        let sessao = nucleo.sessao.clone();
        if substituida {
            nucleo.registrar(&maquina_id, "conexao_substituida", AVISO,
                             &format!("Nova conexão com a identidade desta máquina derrubou a anterior (de {} para {ip_novo})",
                                      ip_anterior.as_deref().unwrap_or("?")), json!({}));
        } else if let Some(anterior) = ip_anterior.filter(|ip| sessao.is_some() && *ip != ip_novo) {
            nucleo.registrar(
                &maquina_id,
                "ip_mudou",
                AVISO,
                &format!("A máquina voltou de outro endereço: {anterior} → {ip_novo}"),
                json!({}),
            );
        }
        if let Some(sessao) = &sessao {
            if !usuario.is_empty() {
                let _ = nucleo.banco.identificar(
                    &sessao.id,
                    &maquina_id,
                    None,
                    None,
                    Some(&usuario),
                    None,
                );
            }
            if let Some(fora) = fora {
                nucleo.registrar(
                    &maquina_id,
                    "reconectou",
                    INFO,
                    &format!("Voltou a responder após {fora:.0} s fora do ar"),
                    json!({"segundos": fora}),
                );
            }
        }
        nucleo.emitir_maquina(&maquina_id);
        (conexao, sessao)
    };
    let bemvindo =
        json!({"t": "bemvindo", "hora": agora(), "sessao": sessao.map(|s| s.para_agente())});
    ws.send(Message::Text(bemvindo.to_string())).ok()?;
    Some((maquina_id, conexao, saida))
}

/// Trata uma mensagem do agente; devolve o que responder na hora, se houver.
fn tratar(nucleo: &mut Nucleo, maquina_id: &str, dados: &Value) -> Option<Value> {
    let maquina = nucleo.maquinas.get_mut(maquina_id)?;
    maquina.ultimo_sinal = Instant::now();
    match dados["t"].as_str()? {
        "sinal" => {
            let resumo = validar_resumo(&dados["resumo"]);
            if resumo != maquina.resumo {
                maquina.resumo = resumo;
                nucleo.emitir_maquina(maquina_id);
            }
            None
        }
        "eventos" => {
            let lote = dados["lote"].as_array().cloned().unwrap_or_default();
            crate::depurar(|| {
                lote.iter()
                    .map(|e| {
                        format!(
                            "{maquina_id} evento {} [{}] {}",
                            e["tipo"].as_str().unwrap_or("?"),
                            e["nivel"].as_str().unwrap_or("?"),
                            e["descricao"].as_str().unwrap_or("")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            });
            let ids = nucleo.receber_eventos(maquina_id, &lote);
            Some(json!({"t": "recebido", "ids": ids}))
        }
        "resposta" => {
            // Só vale a resposta da máquina a quem o comando foi mandado.
            let id = dados["id"].as_str().unwrap_or("");
            if nucleo
                .pendentes
                .get(id)
                .is_some_and(|(dono, _)| dono == maquina_id)
            {
                if let Some((_, quem_espera)) = nucleo.pendentes.remove(id) {
                    let _ = quem_espera.send(dados.clone());
                }
            }
            None
        }
        "identificacao" => {
            nucleo.sessao.as_ref()?;
            // Em rajada, vale uma: a identificação gera evento e consulta o banco.
            if !nucleo.pode_identificar(maquina_id) {
                return None;
            }
            let matricula = dados["matricula"].as_str().unwrap_or("").trim();
            // `retomada: true`: o agente continua com o aluno já identificado neste login do
            // Windows; `false`: pedido novo; sem o campo, agente anterior à participação única.
            let como = match dados["retomada"].as_bool() {
                Some(true) => Como::Retomada,
                Some(false) => Como::Pedido,
                None => Como::Legado,
            };
            // Conta do Windows que não é matrícula (conta genérica do laboratório, como "aluno"):
            // não identifica ninguém. A resposta sem nome faz o app do aluno pedir a matrícula.
            if !crate::central::parece_matricula(matricula) {
                return nucleo.identificar_conta(maquina_id, matricula, como);
            }
            nucleo.identificar(
                maquina_id,
                matricula,
                dados["nome"].as_str().unwrap_or(""),
                como,
            )
        }
        "despedida" => {
            maquina.despedida = Some(
                dados["motivo"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take(200)
                    .collect(),
            );
            None
        }
        _ => None,
    }
}

fn tocar(interno: &Interno, maquina_id: &str) {
    if let Some(maquina) = interno.nucleo().maquinas.get_mut(maquina_id) {
        maquina.ultimo_sinal = Instant::now();
    }
}

fn ler_json(ws: &mut Linha) -> Option<Value> {
    loop {
        match ws.read().ok()? {
            Message::Text(texto) => return serde_json::from_str(&texto).ok(),
            Message::Close(_) => return None,
            _ => continue,
        }
    }
}

fn fechar(ws: &mut Linha, codigo: CloseCode, motivo: &str) {
    let _ = ws.close(Some(CloseFrame {
        code: codigo,
        reason: motivo.to_string().into(),
    }));
    let _ = ws.flush();
}
