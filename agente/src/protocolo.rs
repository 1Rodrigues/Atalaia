//! Vocabulário combinado com o painel (versão 1 do protocolo, a mesma de `atalaia/comum`).

use serde_json::{json, Value};
use std::time::{SystemTime, UNIX_EPOCH};

pub const VERSAO_PROTOCOLO: i64 = 1;
pub const PORTA_DESCOBERTA: u16 = 48555;
/// De quanto em quanto tempo o agente diz "estou vivo".
pub const INTERVALO_SINAL_MS: u64 = 2000;

/// O que este agente sabe fazer além do protocolo v1, anunciado no `ola` (`recursos`).
/// A interface esconde o botão do que não estiver aqui. Cada recurso entra nesta lista no
/// mesmo commit que o implementa; as mensagens da sessão ficam em `sessao/src/mensagens.rs`.
const RECURSOS: &[&str] = &["pausa", "encerrar"];
/// O que precisa da sessão do aluno (app do aluno ou auxiliar, pela `atalaia-sessao`).
const RECURSOS_DA_SESSAO: &[&str] = &[
    "mensagem",
    "bloquear_tela",
    "captura",
    "captura_consentida",
    "abas",
    "fechar_aba",
    "janela",
];
/// No Ubuntu (X11), o app do aluno faz o mesmo, menos fechar aba: quem barra o site é a política
/// do navegador. "abas" traz só o título da aba ativa de cada janela.
const RECURSOS_DA_SESSAO_LINUX: &[&str] = &[
    "mensagem",
    "bloquear_tela",
    "captura",
    "captura_consentida",
    "abas",
    "janela",
];

pub fn recursos() -> Vec<&'static str> {
    let mut lista = RECURSOS.to_vec();
    if cfg!(windows) {
        lista.extend_from_slice(RECURSOS_DA_SESSAO);
    } else if cfg!(target_os = "linux") {
        lista.extend_from_slice(RECURSOS_DA_SESSAO_LINUX);
    }
    lista
}

pub const INFO: &str = "info";
pub const AVISO: &str = "aviso";
pub const ALERTA: &str = "alerta";

/// Hora do relógio da máquina, em segundos desde 1970.
pub fn relogio() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// Identificador único de um evento (32 caracteres hexadecimais aleatórios).
pub fn novo_id() -> String {
    use ring::rand::SecureRandom;
    let mut bytes = [0u8; 16];
    if ring::rand::SystemRandom::new().fill(&mut bytes).is_err() {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        bytes.copy_from_slice(&n.to_le_bytes());
    }
    hex(&bytes)
}

pub fn hex(bytes: &[u8]) -> String {
    let mut saida = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        saida.push_str(&format!("{:02x}", b));
    }
    saida
}

/// Monta um evento no formato que trafega e é gravado pelo painel.
pub fn novo_evento(
    sessao_id: &str,
    ts: f64,
    tipo: &str,
    gravidade: &str,
    descricao: &str,
    detalhes: Value,
) -> Value {
    json!({
        "id": novo_id(),
        "sessao_id": sessao_id,
        "ts": ts,
        "tipo": tipo,
        "gravidade": gravidade,
        "descricao": descricao,
        "detalhes": if detalhes.is_object() { detalhes } else { json!({}) },
    })
}
