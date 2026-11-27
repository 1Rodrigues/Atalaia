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
pub mod chave;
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

/// Pasta de dados da central.
///
/// No Windows, o PC da mesa do professor guarda a central na pasta do computador
/// (`%ProgramData%\Atalaia\painel`, criada pelo Setup): qualquer professor que entrar no
/// Windows daquela mesa usa o mesmo laboratório, sem configurar nada. Sem o Setup (cópia solta do
/// `atalaia.exe`, desenvolvimento), fica na pasta do usuário, como antes.
/// `ATALAIA_DADOS` troca o endereço (testes e desenvolvimento).
pub fn pasta_padrao() -> std::path::PathBuf {
    if let Some(dados) = std::env::var_os("ATALAIA_DADOS") {
        return dados.into();
    }
    if let Some(mesa) = pasta_da_mesa().filter(|p| p.is_dir()) {
        return mesa;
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

/// Pasta da central quando o computador é a mesa do professor de um laboratório (Windows:
/// `%ProgramData%\Atalaia\painel`). `ATALAIA_MESA` troca o endereço nos testes.
pub fn pasta_da_mesa() -> Option<std::path::PathBuf> {
    if let Some(mesa) = std::env::var_os("ATALAIA_MESA") {
        return Some(mesa.into());
    }
    if !cfg!(windows) {
        return None;
    }
    let base = std::env::var_os("ProgramData").map(std::path::PathBuf::from).unwrap_or_else(|| r"C:\ProgramData".into());
    Some(base.join("Atalaia").join("painel"))
}

/// Gera um segredo novo para a central em `pasta` e devolve o código de pareamento novo.
/// As chaves de instalação antigas deixam de valer.
pub fn trocar_segredo(pasta: &std::path::Path) -> Result<String, String> {
    std::fs::create_dir_all(pasta).map_err(|e| format!("pasta {}: {e}", pasta.display()))?;
    banco::Banco::abrir(&pasta.join("atalaia.db"))?.trocar_token()?;
    codigo_da_pasta(pasta)
}
