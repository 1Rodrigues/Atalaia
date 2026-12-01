//! Central do Atalaia: recebe os agentes do laboratório, guarda o registro da avaliação e
//! repassa as novidades ao painel do professor.
//!
//! Porte de `atalaia/painel` (Python) para rodar dentro do app do professor. Fala a versão 1
//! do protocolo com as extensões da integração (mensagens tratadas em `conexao.rs`).
//!
//! Tudo roda em threads: uma escuta os agentes (TLS + WebSocket em `wss://:8443/agente`), uma por
//! agente conectado, uma responde à descoberta por UDP e uma vigia os sinais de vida. O painel
//! chama os métodos de [`Central`] e recolhe as mudanças com [`Central::novidades`].

pub mod banco;
pub mod cadeia;
pub mod certificado;
pub mod chave;
mod conexao;
pub mod diagnostico;
mod farol;
pub mod pareamento;
pub mod politica;

mod central;

pub use banco::{Autorizacao, Participacao, estado_autorizacao, estado_participacao, origem};
pub use banco::{Evento, Integridade, Participante, ResumoSessao, Sessao};
pub use central::{
    Central, Configuracao, MaquinaPublica, NovaSessao, Novidade, PedidoDeVolta, Situacao,
    codigo_da_pasta, endereco_local, limpar_nome, matricula_de_professor, parece_matricula,
};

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
            .unwrap_or_else(|| {
                std::env::var_os("USERPROFILE")
                    .map(std::path::PathBuf::from)
                    .unwrap_or_default()
                    .join("AppData")
                    .join("Local")
            });
        return base.join("Atalaia").join("painel");
    }
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(std::path::PathBuf::from)
                .unwrap_or_default()
                .join(".local")
                .join("share")
        });
    base.join("atalaia-painel")
}

/// Pasta da central quando o computador é a mesa do professor de um laboratório (Windows:
/// `%ProgramData%\Atalaia\painel`; Ubuntu: `/var/lib/atalaia-painel`). Ela só vale depois de
/// criada pela preparação da mesa (`atalaia --preparar-mesa`). `ATALAIA_MESA` troca o endereço
/// nos testes.
pub fn pasta_da_mesa() -> Option<std::path::PathBuf> {
    if let Some(mesa) = std::env::var_os("ATALAIA_MESA") {
        return Some(mesa.into());
    }
    if !cfg!(windows) {
        return Some(std::path::PathBuf::from("/var/lib/atalaia-painel"));
    }
    let base = std::env::var_os("ProgramData")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| r"C:\ProgramData".into());
    Some(base.join("Atalaia").join("painel"))
}

/// Arquivo, na pasta da mesa, com o laboratório deste PC da mesa (o prefixo, como `LAB03`).
pub const ARQUIVO_LABORATORIO: &str = "laboratorio.txt";

/// Laboratório escolhido na instalação deste PC da mesa (`None` fora de uma mesa instalada).
pub fn laboratorio_da_mesa() -> Option<String> {
    let pasta = pasta_da_mesa()?;
    let texto = std::fs::read_to_string(pasta.join(ARQUIVO_LABORATORIO)).ok()?;
    let prefixo = texto.lines().next()?.trim().to_uppercase();
    (!prefixo.is_empty()).then_some(prefixo)
}

/// Grava o laboratório deste PC da mesa.
pub fn fixar_laboratorio(pasta: &std::path::Path, prefixo: &str) -> Result<(), String> {
    std::fs::create_dir_all(pasta).map_err(|e| format!("pasta {}: {e}", pasta.display()))?;
    std::fs::write(
        pasta.join(ARQUIVO_LABORATORIO),
        format!("{}\r\n", prefixo.trim().to_uppercase()),
    )
    .map_err(|e| format!("{}: {e}", pasta.join(ARQUIVO_LABORATORIO).display()))
}

/// Linha no registro de depuração da central (só com o modo de depuração ligado).
pub(crate) fn depurar(texto: impl FnOnce() -> String) {
    atalaia_core::depuracao::anotar_com("central", texto);
}

/// Gera um segredo novo para a central em `pasta` e devolve o código de pareamento novo.
/// As chaves de instalação antigas deixam de valer.
pub fn trocar_segredo(pasta: &std::path::Path) -> Result<String, String> {
    std::fs::create_dir_all(pasta).map_err(|e| format!("pasta {}: {e}", pasta.display()))?;
    banco::Banco::abrir(&pasta.join("atalaia.db"))?.trocar_token()?;
    codigo_da_pasta(pasta)
}
