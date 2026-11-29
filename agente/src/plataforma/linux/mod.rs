//! Linux (alvo: Ubuntu). Fachada para o núcleo: as mesmas funções que `win/plataforma.rs` oferece.

mod navegadores;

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

/// Ligação do computador e login em que o aluno identificado vale (ver `estado::mesmo_momento`).
pub fn momento_da_sessao() -> serde_json::Value {
    serde_json::json!({"ligado": ligado_em().round() as i64, "logon": usuario_logado()})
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

/// Sem app do aluno no Linux: a tela, a janela em foco e os pedidos da sessão são só do Windows.
pub fn para_tela(_novidade: &atalaia_sessao::ParaTela) {}

pub fn janela_em_foco() -> Option<serde_json::Value> {
    None
}

pub fn pedir_a_sessao(_pedido: serde_json::Value, _espera: Duration, retorno: Box<dyn FnOnce(serde_json::Value) + Send>) {
    retorno(serde_json::json!({"ok": false, "erro": "este agente não tem o app do aluno (só no Windows)"}));
}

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
    let uid = uid_de(&base);
    // Conta de sistema: abaixo de 1000, a não ser que seja a mesma do agente (testes como root).
    let de_sistema = uid.as_deref().map_or(true, |u| u.parse::<u32>().map_or(true, |n| n < 1000)
        && uid != uid_de("/proc/self"));
    let usuario = uid.as_deref().and_then(nome_do_uid);
    Some(InfoProcesso { pid, pai, nome, caminho, cmdline, sessao: 1, de_sistema, usuario, ..Default::default() })
}

fn uid_de(base: &str) -> Option<String> {
    fs::read_to_string(format!("{base}/status")).ok().and_then(|s| {
        s.lines().find_map(|l| l.strip_prefix("Uid:")).and_then(|r| r.split_whitespace().next().map(str::to_string))
    })
}

fn nome_do_uid(uid: &str) -> Option<String> {
    let senhas = fs::read_to_string("/etc/passwd").ok()?;
    senhas.lines().find_map(|l| {
        let mut campos = l.split(':');
        let nome = campos.next()?;
        (campos.nth(1)? == uid).then(|| nome.to_string())
    })
}

pub fn info_processo(pid: u32) -> Option<InfoProcesso> {
    ler_processo(pid)
}

/// Memória residente do processo, em MB.
pub fn memoria_mb(pid: u32) -> Option<u64> {
    let statm = fs::read_to_string(format!("/proc/{pid}/statm")).ok()?;
    let paginas: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    Some(paginas * 4096 / (1024 * 1024))
}

/// Camada de desenvolvimento: pede o fim pelo `kill` do sistema (SIGTERM).
pub fn encerrar_processo(pid: u32) -> bool {
    std::process::Command::new("kill").arg(pid.to_string()).stderr(std::process::Stdio::null())
        .status().is_ok_and(|s| s.success())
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
                    let pegou = avaliador.avaliar(&p, &politica, &contexto, inicio);
                    // "Bloqueio ativo", como no Windows: programa da lista aberto durante a prova.
                    if pegou && politica.encerrar_processos && !p.de_sistema && !inicio && encerrar_processo(pid) {
                        contexto.emissor.emitir("processo_encerrado", crate::protocolo::INFO,
                            &format!("Programa não autorizado encerrado pelo agente: {}", p.nome),
                            serde_json::json!({"programa": p.nome, "pid": pid, "motivo": "politica"}));
                    }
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
    vec![
        EmThread::novo("processos", processos),
        extensoes::detector(casas_de_usuario, ides_abertas),
        crate::navegadores::detector(),
    ]
}

/// Grava (`Some`) ou desfaz (`None`) a política gerenciada dos navegadores.
pub fn politica_dos_navegadores(regras: Option<&crate::navegadores::Regras>) -> Result<Vec<String>, String> {
    navegadores::aplicar(regras)
}
