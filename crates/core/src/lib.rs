//! Núcleo do protótipo Atalaia: dados simulados, estado da sala e simulador de eventos.
//! Mock: nada aqui acessa rede, SUAP real ou processos; só `exportar` grava arquivos.

pub mod exportar;
pub mod historico;
pub mod model;
pub mod relatorio;
pub mod sala;
pub mod suap;

pub use model::*;
pub use sala::{Demo, Detectar, Sala};
