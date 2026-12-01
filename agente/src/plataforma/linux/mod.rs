//! Linux (alvo: Ubuntu). Fachada para o núcleo: as mesmas funções que `win/plataforma.rs` oferece.

mod auxiliar;
mod dispositivos;
mod ia_local;
mod navegadores;
mod processos;
mod rede;
pub mod servico;
pub mod sessoes;
pub use servico::comando;

use crate::detectores::processos::InfoProcesso;
use crate::detectores::{extensoes, Detector, EmThread, Emissor};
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

/// Endereços de difusão das placas com IPv4, para achar o painel na rede local.
pub fn enderecos_de_difusao() -> Vec<String> {
    let mut saida = Vec::new();
    for (_, difusao) in ipv4_por_placa() {
        if !saida.contains(&difusao) {
            saida.push(difusao);
        }
    }
    saida
}

/// Placas ligadas que têm endereço IPv4.
fn enderecos_por_placa() -> Vec<String> {
    ipv4_por_placa().into_iter().map(|(placa, _)| placa).collect()
}

/// (placa, endereço de difusão) de cada IPv4 das placas ligadas, sem a de loopback.
fn ipv4_por_placa() -> Vec<(String, String)> {
    let mut saida = Vec::new();
    unsafe {
        let mut lista: *mut libc::ifaddrs = std::ptr::null_mut();
        if libc::getifaddrs(&mut lista) != 0 {
            return saida;
        }
        let mut atual = lista;
        while !atual.is_null() {
            let item = &*atual;
            let ligada = item.ifa_flags & (libc::IFF_UP as u32) != 0 && item.ifa_flags & (libc::IFF_LOOPBACK as u32) == 0;
            if ligada && !item.ifa_addr.is_null() && (*item.ifa_addr).sa_family as i32 == libc::AF_INET && !item.ifa_netmask.is_null() {
                let ip = u32::from_be((*(item.ifa_addr as *const libc::sockaddr_in)).sin_addr.s_addr);
                let mascara = u32::from_be((*(item.ifa_netmask as *const libc::sockaddr_in)).sin_addr.s_addr);
                let difusao = std::net::Ipv4Addr::from(ip | !mascara).to_string();
                let placa = std::ffi::CStr::from_ptr(item.ifa_name).to_string_lossy().into_owned();
                saida.push((placa, difusao));
            }
            atual = item.ifa_next;
        }
        libc::freeifaddrs(lista);
    }
    saida
}

/// Quem está na frente da tela (o login do laboratório é a matrícula). O agente instalado roda
/// como root e pergunta ao logind; fora do root (desenvolvimento e testes) vale a conta que rodou
/// o agente.
pub fn usuario_logado() -> Option<String> {
    if !rodando_como_root() {
        return std::env::var("USER").ok().filter(|u| !u.is_empty());
    }
    sessoes::da_frente().map(|s| s.usuario).filter(|u| !u.is_empty())
}

pub fn rodando_como_root() -> bool {
    unsafe { libc::geteuid() == 0 }
}

/// Ligação do computador e login em que o aluno identificado vale (ver `estado::mesmo_momento`):
/// sair da conta e entrar de novo é outra sessão do logind, com outro início.
pub fn momento_da_sessao() -> serde_json::Value {
    let logon = sessoes::da_frente().filter(|_| rodando_como_root()).map(|s| format!("{}@{}", s.usuario, s.inicio / 1_000_000))
        .or_else(usuario_logado);
    serde_json::json!({"ligado": ligado_em().round() as i64, "logon": logon})
}

/// "Ubuntu 24.04.1 LTS (Linux 6.8.0-49-generic)".
pub fn descricao_do_sistema() -> String {
    let versao = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let nome = fs::read_to_string("/etc/os-release").ok().and_then(|t| {
        t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|v| v.trim_matches('"').to_string())
    });
    match nome {
        Some(nome) => format!("{nome} (Linux {})", versao.trim()),
        None => format!("Linux {}", versao.trim()),
    }
}

pub fn rede_ativa() -> bool {
    fs::read_dir("/sys/class/net").map(|itens| itens.flatten().any(|i| {
        i.file_name() != "lo" && fs::read_to_string(i.path().join("operstate")).map_or(false, |e| e.trim() == "up")
    })).unwrap_or(false)
}

pub fn auxiliar_presente() -> bool {
    auxiliar::presente()
}

pub fn conferir_parceiro(papel: &str, emissor: Option<&Emissor>) {
    servico::conferir_parceiro(papel, emissor);
}

/// O app do aluno, na sessão gráfica (`auxiliar.rs`): a tela, a janela em foco e os pedidos.
pub fn para_tela(novidade: &atalaia_sessao::ParaTela) {
    auxiliar::para_tela(novidade);
}

pub fn janela_em_foco() -> Option<serde_json::Value> {
    auxiliar::janela_em_foco()
}

pub fn pedir_a_sessao(pedido: serde_json::Value, espera: Duration, retorno: Box<dyn FnOnce(serde_json::Value) + Send>) {
    auxiliar::pedir(pedido, espera, retorno);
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
        && uid != uid_de("/proc/self"))
        || caminho.as_deref().is_some_and(servico_da_sessao);
    let usuario = uid.as_deref().and_then(nome_do_uid);
    Some(InfoProcesso { pid, pai, nome, caminho, cmdline, sessao: 1, de_sistema, usuario, ..Default::default() })
}

/// Serviços de fundo da sessão do GNOME e do Ubuntu: rodam com a conta do estudante, mas são
/// do sistema (loja de aplicativos, contas on-line, agenda, indexador, avisos de atualização).
/// Conversam sozinhos com sites fora da lista; contá-los como programa do estudante enche o
/// relatório de falsas ocorrências. Só valem na pasta do sistema, onde o estudante não escreve.
fn servico_da_sessao(caminho: &str) -> bool {
    const NOMES: &[&str] = &[
        "gnome-shell", "gnome-software", "snap-store", "snapd-desktop-integration", "update-notifier",
        "goa-daemon", "goa-identity-service", "gnome-session-binary", "gnome-keyring-daemon",
        "ubuntu-report", "ubuntu-advantage-desktop-daemon",
    ];
    const PREFIXOS: &[&str] = &["gsd-", "evolution-", "tracker-", "gvfsd", "xdg-desktop-portal", "at-spi"];
    let Some((pasta, nome)) = caminho.rsplit_once('/') else { return false };
    let do_sistema = ["/usr/bin", "/usr/libexec", "/usr/lib", "/snap/snap-store", "/snap/snapd-desktop-integration"]
        .iter().any(|p| pasta == *p || pasta.starts_with(&format!("{p}/")));
    do_sistema && (NOMES.contains(&nome) || PREFIXOS.iter().any(|p| nome.starts_with(p)))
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

/// Pastas pessoais de quem tem sessão aberta (as extensões de IA dos editores ficam nelas).
fn casas_de_usuario() -> Vec<PathBuf> {
    if !rodando_como_root() {
        return std::env::var("HOME").ok().map(PathBuf::from).into_iter().collect();
    }
    let senhas = fs::read_to_string("/etc/passwd").unwrap_or_default();
    let mut saida: Vec<PathBuf> = Vec::new();
    for sessao in sessoes::sessoes() {
        let casa = senhas.lines().find_map(|l| {
            let campos: Vec<&str> = l.split(':').collect();
            (campos.len() > 5 && campos[0] == sessao.usuario).then(|| PathBuf::from(campos[5]))
        });
        if let Some(casa) = casa.filter(|c| !saida.contains(c)) {
            saida.push(casa);
        }
    }
    saida
}

fn ides_abertas() -> HashSet<String> {
    listar_processos().iter().filter_map(|p| crate::politica::ide_de(&p.nome)).map(str::to_string).collect()
}

pub fn detectores() -> Vec<Box<dyn Detector>> {
    vec![
        EmThread::novo("processos", processos::rodar),
        rede::detector(),
        dispositivos::detector(),
        ia_local::detector(),
        auxiliar::detector(),
        extensoes::detector(casas_de_usuario, ides_abertas),
        crate::navegadores::detector(),
    ]
}

/// Grava (`Some`) ou desfaz (`None`) a política gerenciada dos navegadores.
pub fn politica_dos_navegadores(regras: Option<&crate::navegadores::Regras>) -> Result<Vec<String>, String> {
    navegadores::aplicar(regras)
}

#[cfg(test)]
mod testes {
    use super::servico_da_sessao;

    #[test]
    fn servicos_do_gnome_so_na_pasta_do_sistema() {
        assert!(servico_da_sessao("/usr/bin/gnome-shell"));
        assert!(servico_da_sessao("/usr/libexec/gsd-housekeeping"));
        assert!(servico_da_sessao("/usr/libexec/evolution-calendar-factory"));
        assert!(servico_da_sessao("/snap/snap-store/1173/usr/bin/snap-store"));
        assert!(!servico_da_sessao("/home/aluno/gnome-shell"));
        assert!(!servico_da_sessao("/usr/local/bin/gnome-software"));
        assert!(!servico_da_sessao("/usr/bin/firefox"));
        assert!(!servico_da_sessao("/usr/libexec/gnome-shell-portal-helper"));
    }
}
