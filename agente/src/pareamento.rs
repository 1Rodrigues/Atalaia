//! Pareamento com o painel: código `ATL1-...`, assinatura HMAC e impressão digital.

use crate::protocolo::hex;
use ring::hmac;
use serde_json::Value;

pub const PREFIXO: &str = "ATL1-";

#[derive(Debug, Clone, PartialEq)]
pub struct Codigo {
    pub token: String,
    pub impressao_digital: String,
    pub porta: u16,
}

/// Decodifica base64 no alfabeto "urlsafe" (aceita também o padrão), sem exigir enchimento.
pub fn base64_decodificar(texto: &str) -> Option<Vec<u8>> {
    let mut saida = Vec::with_capacity(texto.len() * 3 / 4);
    let (mut acumulado, mut bits) = (0u32, 0u32);
    for c in texto.bytes() {
        let valor = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => return None,
        } as u32;
        acumulado = (acumulado << 6) | valor;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            saida.push((acumulado >> bits) as u8);
            acumulado &= (1 << bits) - 1;
        }
    }
    Some(saida)
}

/// Desempacota o código de pareamento mostrado no painel.
pub fn abrir_codigo(codigo: &str) -> Result<Codigo, String> {
    let codigo = codigo.trim();
    let corpo = codigo.strip_prefix(PREFIXO).ok_or("código de pareamento inválido (prefixo)")?;
    let bruto = base64_decodificar(corpo).ok_or("código de pareamento inválido")?;
    let dados: Value = serde_json::from_slice(&bruto).map_err(|_| "código de pareamento inválido")?;
    let token = dados["t"].as_str().ok_or("código de pareamento inválido")?.to_string();
    let impressao = dados["f"].as_str().ok_or("código de pareamento inválido")?.to_lowercase();
    let porta = dados["p"].as_u64().filter(|p| *p > 0 && *p < 65536).ok_or("código de pareamento inválido")? as u16;
    if impressao.len() != 64 || !impressao.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("código de pareamento inválido (impressão digital)".into());
    }
    Ok(Codigo { token, impressao_digital: impressao, porta })
}

/// Assinatura HMAC-SHA256 em hexadecimal: prova que quem escreveu conhece o segredo.
pub fn assinar(token: &str, mensagem: &str) -> String {
    let chave = hmac::Key::new(hmac::HMAC_SHA256, token.as_bytes());
    hex(hmac::sign(&chave, mensagem.as_bytes()).as_ref())
}

/// Confere uma assinatura em tempo constante.
pub fn conferir(token: &str, mensagem: &str, assinatura: &str) -> bool {
    let chave = hmac::Key::new(hmac::HMAC_SHA256, token.as_bytes());
    let Some(bytes) = de_hex(assinatura) else { return false };
    hmac::verify(&chave, mensagem.as_bytes(), &bytes).is_ok()
}

pub fn de_hex(texto: &str) -> Option<Vec<u8>> {
    if texto.len() % 2 != 0 {
        return None;
    }
    (0..texto.len()).step_by(2).map(|i| u8::from_str_radix(texto.get(i..i + 2)?, 16).ok()).collect()
}

pub fn sha256_hex(dados: &[u8]) -> String {
    hex(ring::digest::digest(&ring::digest::SHA256, dados).as_ref())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn abre_codigo_gerado_pelo_painel() {
        // base64url de {"t":"abc","f":"<64 hex>","p":8443}
        let impressao = "0123456789abcdef".repeat(4);
        let bruto = format!("{{\"t\":\"abc\",\"f\":\"{}\",\"p\":8443}}", impressao);
        let codigo = format!("ATL1-{}", base64url(bruto.as_bytes()));
        let aberto = abrir_codigo(&codigo).unwrap();
        assert_eq!(aberto, Codigo { token: "abc".into(), impressao_digital: impressao, porta: 8443 });
        assert!(abrir_codigo("XYZ-abc").is_err());
        assert!(abrir_codigo("ATL1-!!!").is_err());
    }

    #[test]
    fn assinatura_igual_a_do_python() {
        // hmac.new(b"segredo", b"nonce|maquina", sha256).hexdigest()
        assert_eq!(assinar("segredo", "nonce|maquina"),
                   "0de2ac8bef57adc25457500b1772679b1859e8613667a3ecae59f9a894880483");
        assert!(conferir("segredo", "a|b", &assinar("segredo", "a|b")));
        assert!(!conferir("segredo", "a|b", &assinar("outro", "a|b")));
        assert!(!conferir("segredo", "a|b", "zz"));
    }

    fn base64url(dados: &[u8]) -> String {
        const ALFABETO: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut saida = String::new();
        for bloco in dados.chunks(3) {
            let n = (bloco[0] as u32) << 16 | (*bloco.get(1).unwrap_or(&0) as u32) << 8 | *bloco.get(2).unwrap_or(&0) as u32;
            saida.push(ALFABETO[(n >> 18) as usize & 63] as char);
            saida.push(ALFABETO[(n >> 12) as usize & 63] as char);
            if bloco.len() > 1 { saida.push(ALFABETO[(n >> 6) as usize & 63] as char); }
            if bloco.len() > 2 { saida.push(ALFABETO[n as usize & 63] as char); }
        }
        saida
    }
}
