//! Fachada do Windows para o núcleo: as mesmas funções que `plataforma/linux.rs` oferece.

use super::adaptadores::{adaptadores, usuario_ativo};
use super::util::{de_w, registro_texto};
use super::{auxiliar, dispositivos, ia_local, monitor, processo, servico};
use crate::detectores::processos::InfoProcesso;
use crate::detectores::{extensoes, Detector, Emissor};
use crate::protocolo::relogio;
use std::collections::HashSet;
use std::path::PathBuf;
use windows_sys::Win32::System::SystemInformation::{ComputerNameDnsHostname, GetComputerNameExW, GetTickCount64};
use windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;

pub fn nome_do_computador() -> String {
    let mut buffer = [0u16; 256];
    let mut tamanho = buffer.len() as u32;
    if unsafe { GetComputerNameExW(ComputerNameDnsHostname, buffer.as_mut_ptr(), &mut tamanho) } != 0 {
        de_w(&buffer)
    } else {
        std::env::var("COMPUTERNAME").unwrap_or_else(|_| "?".into())
    }
}

/// Hora (relógio de parede) em que a máquina foi ligada.
pub fn ligado_em() -> f64 {
    relogio() - tempo_total_ms() as f64 / 1000.0
}

/// Milissegundos desde que a máquina ligou (conta o tempo em suspensão).
pub fn tempo_total_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// Milissegundos em que a máquina esteve acordada (não conta suspensão).
pub fn tempo_acordado_ms() -> u64 {
    let mut cem_nanos = 0u64;
    if unsafe { QueryUnbiasedInterruptTime(&mut cem_nanos) } != 0 { cem_nanos / 10_000 } else { tempo_total_ms() }
}

pub fn enderecos_de_difusao() -> Vec<String> {
    let mut saida = Vec::new();
    for adaptador in adaptadores().iter().filter(|a| a.ativo) {
        for (ip, prefixo) in &adaptador.ipv4 {
            let mascara = if *prefixo == 0 || *prefixo > 32 { 0 } else { u32::MAX << (32 - *prefixo as u32) };
            saida.push(std::net::Ipv4Addr::from(u32::from(*ip) | !mascara).to_string());
        }
    }
    saida
}

pub fn usuario_logado() -> Option<String> {
    usuario_ativo()
}

/// Ligação do computador e login do Windows em que o aluno identificado vale (ver
/// `estado::mesmo_momento`).
pub fn momento_da_sessao() -> serde_json::Value {
    auxiliar::momento_do_windows()
}

pub fn descricao_do_sistema() -> String {
    let chave = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let mut nome = registro_texto(chave, "ProductName").unwrap_or_else(|| "Windows".into());
    let compilacao = registro_texto(chave, "CurrentBuild").unwrap_or_default();
    // O Windows 11 ainda se apresenta como "Windows 10" no registro.
    if compilacao.parse::<u32>().map_or(false, |n| n >= 22000) {
        nome = nome.replace("Windows 10", "Windows 11");
    }
    let versao = registro_texto(chave, "DisplayVersion").unwrap_or_default();
    format!("{nome} {versao} (compilação {compilacao})").replace("  ", " ")
}

pub fn rede_ativa() -> bool {
    adaptadores().iter().any(|a| a.ativo && !a.ipv4.is_empty())
}

pub fn para_tela(novidade: &atalaia_sessao::ParaTela) {
    auxiliar::para_tela(novidade);
}

pub fn janela_em_foco() -> Option<serde_json::Value> {
    auxiliar::janela_em_foco()
}

pub fn pedir_a_sessao(pedido: serde_json::Value, espera: std::time::Duration, retorno: Box<dyn FnOnce(serde_json::Value) + Send>) {
    auxiliar::pedir(pedido, espera, retorno);
}

pub fn auxiliar_presente() -> bool {
    auxiliar::presente()
}

pub fn conferir_parceiro(papel: &str, emissor: Option<&Emissor>) {
    servico::conferir_parceiro(papel, emissor);
}

pub fn info_processo(pid: u32) -> Option<InfoProcesso> {
    let (_, pai, nome) = processo::retrato().into_iter().find(|(p, _, _)| *p == pid)?;
    processo::info(pid, Some(&nome), pai)
}

pub fn memoria_mb(pid: u32) -> Option<u64> {
    processo::memoria_mb(pid)
}

pub fn encerrar_processo(pid: u32) -> bool {
    processo::encerrar(pid)
}

pub fn listar_processos() -> Vec<InfoProcesso> {
    processo::retrato().into_iter().filter_map(|(pid, pai, nome)| processo::info(pid, Some(&nome), pai)).collect()
}

/// Pastas de perfil de quem está logado agora (C:\Users\<usuário>).
pub fn casas_de_usuario() -> Vec<PathBuf> {
    let raiz = registro_texto(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList", "ProfilesDirectory")
        .map(|r| r.replace("%SystemDrive%", &std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())))
        .unwrap_or_else(|| r"C:\Users".into());
    let mut logados: HashSet<String> = super::adaptadores::sessoes().into_iter().map(|s| s.usuario.to_lowercase()).collect();
    logados.extend(monitor::donos_de_processos());
    let mut saida = Vec::new();
    if let Ok(itens) = std::fs::read_dir(&raiz) {
        for item in itens.flatten() {
            let nome = item.file_name().to_string_lossy().to_lowercase();
            // Perfil de domínio pode se chamar "usuario.DOMINIO".
            let dono = nome.split('.').next().unwrap_or("").to_string();
            if item.path().is_dir() && (logados.contains(&nome) || logados.contains(&dono)) {
                saida.push(item.path());
            }
        }
    }
    saida
}

fn ides_abertas() -> HashSet<String> {
    processo::retrato().iter().filter_map(|(_, _, nome)| crate::politica::ide_de(nome)).map(str::to_string).collect()
}

pub fn detectores() -> Vec<Box<dyn Detector>> {
    vec![
        monitor::detector(),
        extensoes::detector(casas_de_usuario, ides_abertas),
        dispositivos::detector(),
        ia_local::detector(),
        auxiliar::detector(),
        crate::navegadores::detector(),
    ]
}

/// Grava (`Some`) ou desfaz (`None`) a política gerenciada dos navegadores.
pub fn politica_dos_navegadores(regras: Option<&crate::navegadores::Regras>) -> Result<Vec<String>, String> {
    super::navegadores::aplicar(regras)
}
