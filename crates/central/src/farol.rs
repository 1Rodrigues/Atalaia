//! Farol: responde aos agentes que perguntam por broadcast UDP "onde está o painel?".
//!
//! A resposta vai só para quem perguntou, assinada com o segredo do laboratório; uma resposta
//! forjada não passaria da assinatura nem da conferência do certificado TLS.

use crate::{pareamento, VERSAO_PROTOCOLO};
use serde_json::{json, Value};
use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Liga o farol numa thread. Se a porta estiver ocupada, devolve o erro e a central segue sem
/// ele (aí o IP do painel precisa ser informado na instalação dos agentes).
pub fn ligar(
    token: String,
    porta_agentes: u16,
    porta: u16,
    parar: Arc<AtomicBool>,
) -> Result<(), String> {
    let soquete = UdpSocket::bind(("0.0.0.0", porta)).map_err(|e| {
        crate::depurar(|| format!("farol: não consegui abrir a porta UDP {porta}: {e}"));
        format!("farol na porta {porta}: {e}")
    })?;
    let _ = soquete.set_read_timeout(Some(Duration::from_millis(500)));
    std::thread::Builder::new()
        .name("atalaia-farol".into())
        .spawn(move || {
            let mut buffer = [0u8; 512];
            while !parar.load(Ordering::Acquire) {
                let Ok((lidos, origem)) = soquete.recv_from(&mut buffer) else { continue };
                match responder(&token, porta_agentes, &buffer[..lidos]) {
                    Some(resposta) => {
                        let enviado = soquete.send_to(resposta.as_bytes(), origem);
                        crate::depurar(|| format!("farol: {origem} perguntou onde está o painel; resposta {}",
                            match enviado { Ok(_) => "enviada".to_string(), Err(e) => format!("NÃO enviada ({e})") }));
                    }
                    None => crate::depurar(|| format!("farol: {lidos} bytes de {origem} que não são uma pergunta do Atalaia")),
                }
            }
        })
        .map_err(|e| format!("farol: {e}"))?;
    Ok(())
}

fn responder(token: &str, porta_agentes: u16, dados: &[u8]) -> Option<String> {
    let pergunta: Value = serde_json::from_slice(dados).ok()?;
    if pergunta["atalaia"].as_i64() != Some(VERSAO_PROTOCOLO) || pergunta["q"] != "onde" {
        return None;
    }
    let nonce: String = match &pergunta["nonce"] {
        Value::String(s) => s.chars().take(64).collect(),
        Value::Null => return None,
        outro => outro.to_string().chars().take(64).collect(),
    };
    let mac = pareamento::assinar(token, &format!("{nonce}|{porta_agentes}"));
    Some(
        json!({"atalaia": VERSAO_PROTOCOLO, "porta": porta_agentes, "nonce": nonce, "mac": mac})
            .to_string(),
    )
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn responde_so_a_pergunta_certa() {
        let resposta = responder(
            "segredo",
            8443,
            br#"{"atalaia":1,"q":"onde","nonce":"abc"}"#,
        )
        .unwrap();
        let resposta: Value = serde_json::from_str(&resposta).unwrap();
        assert_eq!(resposta["porta"], 8443);
        assert!(pareamento::conferir(
            "segredo",
            "abc|8443",
            resposta["mac"].as_str().unwrap()
        ));
        assert!(responder("segredo", 8443, br#"{"atalaia":2,"q":"onde","nonce":"a"}"#).is_none());
        assert!(responder("segredo", 8443, b"lixo").is_none());
    }
}
