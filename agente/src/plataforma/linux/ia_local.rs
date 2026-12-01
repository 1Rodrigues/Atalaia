//! IA rodando na própria máquina, mesmo renomeada e em porta fora do padrão (Ollama, llama.cpp,
//! LM Studio, Jan, KoboldCpp...). A mesma ideia do Windows (`win/ia_local.rs`): a cada porta TCP
//! nova em escuta por um programa do usuário, uma pergunta HTTP local típica de servidor de
//! modelos; quem responde no formato denuncia o que é.

use super::ler_processo;
use crate::detectores::{Contexto, Detector, EmThread};
use crate::protocolo::ALERTA;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

/// Portas TCP em escuta: inode do socket -> porta. Só dois arquivos pequenos do `/proc/net`.
fn portas_em_escuta() -> HashMap<String, u16> {
    let mut por_inode: HashMap<String, u16> = HashMap::new();
    for arquivo in ["/proc/net/tcp", "/proc/net/tcp6"] {
        for linha in fs::read_to_string(arquivo).unwrap_or_default().lines().skip(1) {
            let c: Vec<&str> = linha.split_whitespace().collect();
            if c.len() > 9 && c[3] == "0A" {
                if let Some(porta) = c[1].rsplit(':').next().and_then(|p| u16::from_str_radix(p, 16).ok()) {
                    por_inode.insert(c[9].to_string(), porta);
                }
            }
        }
    }
    por_inode
}

/// Dono de cada socket procurado, pelos descritores dos processos. Caro (lê os descritores de
/// todos): só roda quando aparece uma porta nova em escuta.
fn donos(procurados: &HashMap<String, u16>) -> HashSet<(u32, u16)> {
    let mut saida = HashSet::new();
    for item in fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Ok(pid) = item.file_name().to_string_lossy().parse::<u32>() else { continue };
        for fd in fs::read_dir(item.path().join("fd")).into_iter().flatten().flatten() {
            if let Ok(alvo) = fs::read_link(fd.path()) {
                let alvo = alvo.to_string_lossy();
                if let Some(inode) = alvo.strip_prefix("socket:[").and_then(|r| r.strip_suffix(']')) {
                    if let Some(porta) = procurados.get(inode) {
                        saida.insert((pid, *porta));
                    }
                }
            }
        }
    }
    saida
}

#[cfg(test)]
fn ouvintes() -> HashSet<(u32, u16)> {
    donos(&portas_em_escuta())
}

fn perguntar(porta: u16, caminho: &str) -> Option<String> {
    let endereco = SocketAddr::from(([127, 0, 0, 1], porta));
    let mut conexao = TcpStream::connect_timeout(&endereco, Duration::from_millis(400)).ok()?;
    conexao.set_read_timeout(Some(Duration::from_millis(800))).ok()?;
    conexao.write_all(format!("GET {caminho} HTTP/1.0\r\nHost: 127.0.0.1\r\nUser-Agent: atalaia\r\n\r\n").as_bytes()).ok()?;
    let mut resposta = Vec::new();
    let _ = conexao.take(16 * 1024).read_to_end(&mut resposta);
    (!resposta.is_empty()).then(|| String::from_utf8_lossy(&resposta).to_lowercase())
}

/// Que servidor de IA responde nesta porta, se algum.
pub fn assinatura(porta: u16) -> Option<&'static str> {
    let raiz = perguntar(porta, "/")?;
    if !raiz.starts_with("http/") {
        return None;
    }
    if raiz.contains("ollama is running") {
        return Some("Ollama");
    }
    if raiz.contains("koboldcpp") || raiz.contains("kobold") {
        return Some("KoboldCpp");
    }
    if raiz.contains("llama.cpp") || raiz.contains("llamacpp") {
        return Some("llama.cpp");
    }
    if raiz.contains("text generation web ui") || raiz.contains("open webui") || raiz.contains("open-webui") {
        return Some("interface web de modelos");
    }
    if let Some(tags) = perguntar(porta, "/api/tags") {
        if tags.contains(" 200") && tags.contains("\"models\"") {
            return Some("servidor com API do Ollama");
        }
    }
    if let Some(modelos) = perguntar(porta, "/v1/models") {
        if modelos.contains(" 200") && modelos.contains("\"object\"") && (modelos.contains("\"list\"") || modelos.contains("\"model\"")) {
            return Some("servidor de modelos com API no formato OpenAI");
        }
    }
    None
}

pub fn detector() -> Box<dyn Detector> {
    EmThread::novo("ia_local", |contexto: Contexto| {
        let mut conhecidas: HashMap<String, u16> = HashMap::new();
        let mut primeira = true;
        let eu = std::process::id();
        loop {
            let atuais = portas_em_escuta();
            let novas: HashMap<String, u16> = atuais.iter().filter(|(inode, _)| !conhecidas.contains_key(*inode))
                .map(|(i, p)| (i.clone(), *p)).collect();
            for (pid, porta) in if novas.is_empty() { HashSet::new() } else { donos(&novas) } {
                if pid == eu {
                    continue;
                }
                let Some(info) = ler_processo(pid) else { continue };
                // Serviços do sistema (CUPS, systemd-resolved, sshd) não são sondados.
                if info.de_sistema {
                    continue;
                }
                if let Some(servidor) = assinatura(porta) {
                    let quando = if primeira { " (já estava no ar no início)" } else { "" };
                    contexto.emissor.emitir_espacado(&format!("ia_local|{porta}"), Duration::from_secs(60), "ia_local", ALERTA,
                        &format!("IA local respondendo na porta {porta}: {servidor}, programa {}{quando}", info.nome),
                        json!({"porta": porta, "programa": info.nome, "pid": pid, "caminho": info.caminho, "servidor": servidor}));
                }
            }
            conhecidas = atuais;
            primeira = false;
            if !contexto.dormir(Duration::from_secs(3)) {
                break;
            }
        }
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn reconhece_o_ollama_pela_resposta() {
        let servidor = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let porta = servidor.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            if let Ok((mut c, _)) = servidor.accept() {
                let mut lixo = [0u8; 512];
                let _ = c.read(&mut lixo);
                let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\nOllama is running");
            }
        });
        // o próprio teste aparece como dono da porta em escuta
        assert!(ouvintes().contains(&(std::process::id(), porta)));
        assert_eq!(assinatura(porta), Some("Ollama"));
        let _ = t.join();
    }
}
