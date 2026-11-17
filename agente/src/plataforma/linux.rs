//! Linux: só para desenvolvimento. Processos por varredura do `/proc`, extensões pelo detector
//! portátil. Sem serviço, sem vigia e sem auxiliar.

use crate::detectores::processos::{Avaliador, InfoProcesso};
use crate::detectores::{extensoes, Contexto, Detector, EmThread, Emissor};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub fn nome_do_computador() -> String {
    fs::read_to_string("/proc/sys/kernel/hostname").map(|n| n.trim().to_string()).unwrap_or_else(|_| "?".into())
}

fn tempo_ligado() -> f64 {
    fs::read_to_string("/proc/uptime").ok()
        .and_then(|t| t.split_whitespace().next().and_then(|n| n.parse().ok())).unwrap_or(0.0)
}

/// Hora (relógio de parede) em que a máquina foi ligada.
pub fn ligado_em() -> f64 {
    fs::read_to_string("/proc/stat").ok()
        .and_then(|t| t.lines().find_map(|l| l.strip_prefix("btime ").and_then(|n| n.trim().parse().ok())))
        .unwrap_or_else(|| crate::protocolo::relogio() - tempo_ligado())
}

/// Milissegundos em que a máquina esteve acordada (não conta suspensão).
pub fn tempo_acordado_ms() -> u64 {
    static INICIO: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    INICIO.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Milissegundos desde que a máquina ligou (conta suspensão).
pub fn tempo_total_ms() -> u64 {
    (tempo_ligado() * 1000.0) as u64
}

pub fn enderecos_de_difusao() -> Vec<String> {
    Vec::new()
}

pub fn usuario_logado() -> Option<String> {
    std::env::var("USER").ok().filter(|u| !u.is_empty())
}

pub fn descricao_do_sistema() -> String {
    let versao = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    format!("Linux {}", versao.trim())
}

pub fn rede_ativa() -> bool {
    fs::read_dir("/sys/class/net").map(|itens| itens.flatten().any(|i| {
        i.file_name() != "lo" && fs::read_to_string(i.path().join("operstate")).map_or(false, |e| e.trim() == "up")
    })).unwrap_or(false)
}

pub fn auxiliar_presente() -> bool {
    false
}

pub fn conferir_parceiro(_papel: &str, _emissor: Option<&Emissor>) {}

fn ler_processo(pid: u32) -> Option<InfoProcesso> {
    let base = format!("/proc/{pid}");
    let nome = fs::read_to_string(format!("{base}/comm")).ok()?.trim().to_string();
    let caminho = fs::read_link(format!("{base}/exe")).ok().map(|c| c.display().to_string());
    let cmdline: Vec<String> = fs::read(format!("{base}/cmdline")).ok()?
        .split(|b| *b == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect();
    let pai = fs::read_to_string(format!("{base}/stat")).ok()
        .and_then(|s| s.rsplit(") ").next().and_then(|r| r.split_whitespace().nth(1).and_then(|p| p.parse().ok()))).unwrap_or(0);
    // O "comm" do Linux corta em 15 letras; o nome do arquivo é mais fiel.
    let nome = caminho.as_deref().and_then(|c| c.rsplit('/').next()).map(str::to_string).unwrap_or(nome);
    Some(InfoProcesso { pid, pai, nome, caminho, cmdline, sessao: 1, ..Default::default() })
}

fn pids() -> HashSet<u32> {
    fs::read_dir("/proc").map(|itens| {
        itens.flatten().filter_map(|i| i.file_name().to_string_lossy().parse().ok()).collect()
    }).unwrap_or_default()
}

pub fn listar_processos() -> Vec<InfoProcesso> {
    pids().into_iter().filter_map(ler_processo).collect()
}

fn casas_de_usuario() -> Vec<PathBuf> {
    std::env::var("HOME").ok().map(|c| vec![PathBuf::from(c)]).unwrap_or_default()
}

fn ides_abertas() -> HashSet<String> {
    listar_processos().iter().filter_map(|p| crate::politica::ide_de(&p.nome)).map(str::to_string).collect()
}

fn processos(contexto: Contexto) {
    let avaliador = Avaliador { emissor: contexto.emissor.clone() };
    // pid -> executável. No Linux um processo troca de programa sem trocar de pid (exec), então
    // o executável é conferido a cada passada.
    let mut vistos: std::collections::HashMap<u32, Option<PathBuf>> = std::collections::HashMap::new();
    let mut inicio = true;
    loop {
        let politica = contexto.politica();
        let mut atuais = std::collections::HashMap::new();
        for pid in pids() {
            let exe = fs::read_link(format!("/proc/{pid}/exe")).ok();
            // Processo morrendo perde o executável: não é um programa novo.
            let morrendo = exe.is_none() && vistos.contains_key(&pid);
            if vistos.get(&pid) != Some(&exe) && !morrendo {
                if let Some(mut p) = ler_processo(pid) {
                    p.nome_do_pai = ler_processo(p.pai).map(|pai| pai.nome);
                    avaliador.avaliar(&p, &politica, &contexto, inicio);
                    for pasta in Avaliador::pastas_de_extensoes(&p) {
                        extensoes::registrar_pasta(pasta, extensoes::Origem::Editor);
                    }
                }
            }
            atuais.insert(pid, exe);
        }
        vistos = atuais;
        inicio = false;
        if !contexto.dormir(Duration::from_millis(500)) {
            break;
        }
    }
}

pub fn detectores() -> Vec<Box<dyn Detector>> {
    vec![EmThread::novo("processos", processos), extensoes::detector(casas_de_usuario, ides_abertas)]
}
