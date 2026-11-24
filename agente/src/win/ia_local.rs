//! IA rodando na própria máquina, mesmo renomeada e em porta fora do padrão.
//!
//! O nome do programa e o número da porta são fáceis de trocar; o jeito de RESPONDER não é. A cada
//! porta TCP nova em escuta por um programa do usuário, o agente faz uma pergunta HTTP local
//! (127.0.0.1) típica de servidores de modelos — API do Ollama e API no formato OpenAI, usada por
//! llama.cpp, LM Studio, Jan, KoboldCpp, vLLM — e reconhece a resposta.

use super::processo;
use crate::detectores::{Contexto, Detector, EmThread};
use crate::protocolo::ALERTA;
use serde_json::json;
use std::collections::HashSet;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::time::Duration;
use windows_sys::Win32::NetworkManagement::IpHelper::GetExtendedTcpTable;

const TABELA_OUVINTES: i32 = 3;                           // TCP_TABLE_OWNER_PID_LISTENER
const TABELA_CONEXOES: i32 = 4;                           // TCP_TABLE_OWNER_PID_CONNECTIONS

fn tabela(familia: u32, classe: i32) -> Vec<u8> {
    let mut tamanho = 64 * 1024u32;
    let mut buffer = vec![0u8; tamanho as usize];
    for _ in 0..3 {
        let r = unsafe { GetExtendedTcpTable(buffer.as_mut_ptr() as *mut _, &mut tamanho, 0, familia, classe, 0) };
        if r == 0 {
            return buffer;
        }
        buffer.resize(tamanho as usize + 4096, 0);
        tamanho = buffer.len() as u32;
    }
    Vec::new()
}

fn u32_em(dados: &[u8], i: usize) -> u32 {
    dados.get(i..i + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
}

fn porta_em(dados: &[u8], i: usize) -> u16 {
    dados.get(i..i + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]))
}

/// Portas TCP em escuta: (pid, porta).
pub fn ouvintes() -> HashSet<(u32, u16)> {
    let mut saida = HashSet::new();
    // IPv4: estado, endereço local, porta local, endereço remoto, porta remota, pid (6 × 4 bytes).
    let v4 = tabela(2, TABELA_OUVINTES);
    for n in 0..u32_em(&v4, 0) as usize {
        let linha = 4 + n * 24;
        saida.insert((u32_em(&v4, linha + 20), porta_em(&v4, linha + 8)));
    }
    // IPv6: local[16], escopo, porta local, remoto[16], escopo, porta remota, estado, pid (56 bytes).
    let v6 = tabela(23, TABELA_OUVINTES);
    for n in 0..u32_em(&v6, 0) as usize {
        let linha = 4 + n * 56;
        saida.insert((u32_em(&v6, linha + 52), porta_em(&v6, linha + 20)));
    }
    saida.remove(&(0, 0));
    saida
}

/// Conexões TCP abertas: (pid, endereço remoto, porta remota).
pub fn conexoes() -> HashSet<(u32, IpAddr, u16)> {
    let mut saida = HashSet::new();
    let v4 = tabela(2, TABELA_CONEXOES);
    for n in 0..u32_em(&v4, 0) as usize {
        let linha = 4 + n * 24;
        if let Some(ip) = v4.get(linha + 12..linha + 16) {
            saida.insert((u32_em(&v4, linha + 20), IpAddr::V4(Ipv4Addr::new(ip[0], ip[1], ip[2], ip[3])), porta_em(&v4, linha + 16)));
        }
    }
    let v6 = tabela(23, TABELA_CONEXOES);
    for n in 0..u32_em(&v6, 0) as usize {
        let linha = 4 + n * 56;
        if let Some(ip) = v6.get(linha + 24..linha + 40) {
            let ip = Ipv6Addr::from(<[u8; 16]>::try_from(ip).unwrap());
            saida.insert((u32_em(&v6, linha + 52), ip.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(IpAddr::V6(ip)), porta_em(&v6, linha + 44)));
        }
    }
    saida
}

fn perguntar(porta: u16, caminho: &str) -> Option<String> {
    for endereco in ["127.0.0.1", "::1"] {
        let destino = SocketAddr::new(endereco.parse().ok()?, porta);
        let Ok(mut conexao) = TcpStream::connect_timeout(&destino, Duration::from_millis(400)) else { continue };
        let _ = conexao.set_read_timeout(Some(Duration::from_millis(900)));
        let _ = conexao.set_write_timeout(Some(Duration::from_millis(400)));
        if conexao.write_all(format!("GET {caminho} HTTP/1.0\r\nHost: localhost\r\nAccept: */*\r\n\r\n").as_bytes()).is_err() {
            continue;
        }
        let mut resposta = Vec::new();
        let mut pedaco = [0u8; 2048];
        while resposta.len() < 4096 {
            match conexao.read(&mut pedaco) {
                Ok(0) | Err(_) => break,
                Ok(n) => resposta.extend_from_slice(&pedaco[..n]),
            }
        }
        if !resposta.is_empty() {
            return Some(String::from_utf8_lossy(&resposta).to_lowercase());
        }
    }
    None
}

/// Que servidor de IA responde nesta porta, se algum.
pub fn assinatura(porta: u16) -> Option<&'static str> {
    let raiz = perguntar(porta, "/")?;
    if !raiz.starts_with("http/") {
        return None;                                   // não fala HTTP: não é da nossa conta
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
        let mut conhecidos: HashSet<(u32, u16)> = HashSet::new();
        let mut primeira = true;
        let eu = std::process::id();
        loop {
            let atuais = ouvintes();
            for (pid, porta) in atuais.difference(&conhecidos) {
                if *pid == eu || *pid <= 4 {
                    continue;
                }
                let Some(info) = processo::info(*pid, None, 0) else { continue };
                // Serviços do próprio Windows (RPC, compartilhamento) não são sondados.
                let do_windows = info.caminho.as_deref().map_or(true, |c| {
                    let c = c.to_lowercase();
                    c.contains("\\windows\\system32\\") || c.contains("\\windows\\syswow64\\")
                });
                if do_windows {
                    continue;
                }
                if let Some(servidor) = assinatura(*porta) {
                    let quando = if primeira { " (já estava no ar no início)" } else { "" };
                    contexto.emissor.emitir_espacado(&format!("ia_local|{porta}"), Duration::from_secs(60), "ia_local", ALERTA,
                        &format!("IA local respondendo na porta {porta}: {servidor}, programa {}{quando}", info.nome),
                        json!({"porta": porta, "programa": info.nome, "pid": pid, "caminho": info.caminho,
                               "servidor": servidor, "nome_original": info.nome_original}));
                }
            }
            conhecidos = atuais;
            primeira = false;
            if !contexto.dormir(Duration::from_secs(2)) {
                break;
            }
        }
    })
}
