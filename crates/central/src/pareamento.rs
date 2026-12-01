//! Pareamento com os agentes: segredo do laboratório, código `ATL1-...` e assinaturas HMAC.
//!
//! Formato igual ao de `atalaia/comum/pareamento.py` e `agente/src/pareamento.rs`.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::json;

pub const PREFIXO: &str = "ATL1-";

/// Bytes aleatórios em hexadecimal (o segredo usa 32 bytes, 64 caracteres).
pub fn aleatorio_hex(bytes: usize) -> String {
    let mut buffer = vec![0u8; bytes];
    SystemRandom::new()
        .fill(&mut buffer)
        .expect("gerador de números aleatórios do sistema");
    hex(&buffer)
}

pub fn novo_token() -> String {
    aleatorio_hex(32)
}

/// Junta segredo, impressão digital do certificado e porta num texto para colar na instalação.
pub fn montar_codigo(token: &str, impressao_digital: &str, porta: u16) -> String {
    let bruto = json!({"t": token, "f": impressao_digital, "p": porta}).to_string();
    format!("{PREFIXO}{}", URL_SAFE_NO_PAD.encode(bruto))
}

pub fn assinar(token: &str, mensagem: &str) -> String {
    let chave = hmac::Key::new(hmac::HMAC_SHA256, token.as_bytes());
    hex(hmac::sign(&chave, mensagem.as_bytes()).as_ref())
}

/// Confere uma assinatura em tempo constante.
pub fn conferir(token: &str, mensagem: &str, assinatura: &str) -> bool {
    let Some(bytes) = de_hex(assinatura) else {
        return false;
    };
    let chave = hmac::Key::new(hmac::HMAC_SHA256, token.as_bytes());
    hmac::verify(&chave, mensagem.as_bytes(), &bytes).is_ok()
}

pub fn sha256_hex(dados: &[u8]) -> String {
    hex(ring::digest::digest(&ring::digest::SHA256, dados).as_ref())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn de_hex(texto: &str) -> Option<Vec<u8>> {
    if !texto.len().is_multiple_of(2) {
        return None;
    }
    (0..texto.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(texto.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn assinatura_igual_a_do_python_e_do_agente() {
        assert_eq!(
            assinar("segredo", "nonce|maquina"),
            "0de2ac8bef57adc25457500b1772679b1859e8613667a3ecae59f9a894880483"
        );
        assert!(conferir("segredo", "a|b", &assinar("segredo", "a|b")));
        assert!(!conferir("segredo", "a|b", &assinar("outro", "a|b")));
        assert!(!conferir("segredo", "a|b", "zz"));
    }

    #[test]
    fn codigo_abre_do_jeito_que_o_agente_espera() {
        let impressao = "0123456789abcdef".repeat(4);
        let codigo = montar_codigo("abc", &impressao, 8443);
        let corpo = URL_SAFE_NO_PAD
            .decode(codigo.strip_prefix(PREFIXO).unwrap())
            .unwrap();
        let dados: serde_json::Value = serde_json::from_slice(&corpo).unwrap();
        assert_eq!(dados, json!({"t": "abc", "f": impressao, "p": 8443}));
        assert!(!codigo.contains('='));
    }
}
