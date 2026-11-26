//! Central do Atalaia: recebe os agentes do laboratório, guarda o registro da avaliação e
//! repassa as novidades ao painel do professor.
//!
//! Porte de `atalaia/painel` (Python) para rodar dentro do app do professor. Fala a versão 1
//! do protocolo com as extensões da integração (`docs/protocolo.md`).
//!
//! Tudo roda em threads: uma escuta os agentes (TLS + WebSocket em `wss://:8443/agente`), uma por
//! agente conectado, uma responde à descoberta por UDP e uma vigia os sinais de vida. O painel
//! chama os métodos de [`Central`] e recolhe as mudanças com [`Central::novidades`].

pub mod banco;
pub mod cadeia;
pub mod certificado;
mod conexao;
mod farol;
pub mod pareamento;
pub mod politica;

mod central;

pub use banco::{Evento, Integridade, Participante, ResumoSessao, Sessao};
pub use central::{codigo_da_pasta, endereco_local, parece_matricula, Central, Configuracao, MaquinaPublica, NovaSessao, Novidade, Situacao};

pub const VERSAO_PROTOCOLO: i64 = 1;
pub const PORTA_AGENTES: u16 = 8443;
pub const PORTA_DESCOBERTA: u16 = 48555;
/// Silêncio maior que isto = máquina desconectada.
pub const LIMITE_SEM_SINAL: f64 = 7.0;

pub const INFO: &str = "info";
pub const AVISO: &str = "aviso";
pub const ALERTA: &str = "alerta";

/// Hora do relógio, em segundos desde 1970.
pub fn agora() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or_default()
}

/// Pasta de dados da central. A mesma do painel Python, para aproveitar o pareamento já feito.
/// `ATALAIA_DADOS` troca o endereço (testes e desenvolvimento).
pub fn pasta_padrao() -> std::path::PathBuf {
    if let Some(dados) = std::env::var_os("ATALAIA_DADOS") {
        return dados.into();
    }
    if cfg!(windows) {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::env::var_os("USERPROFILE").map(std::path::PathBuf::from).unwrap_or_default()
                .join("AppData").join("Local"));
        return base.join("Atalaia").join("painel");
    }
    let base = std::env::var_os("XDG_DATA_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| {
        std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default().join(".local").join("share")
    });
    base.join("atalaia-painel")
}
