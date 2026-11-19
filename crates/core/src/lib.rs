//! Núcleo do protótipo Atalaia: dados simulados, estado da sala e simulador de eventos.
//! Mock: nenhuma função aqui acessa rede, SUAP real, processos ou arquivos.

pub mod historico;
pub mod model;
pub mod relatorio;
pub mod sala;
pub mod suap;

pub use model::*;
pub use sala::{Demo, Detectar, Sala};
