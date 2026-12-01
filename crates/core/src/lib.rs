//! Núcleo do protótipo Atalaia: dados simulados, estado da sala e simulador de eventos.
//! Mock: nada aqui acessa rede, SUAP real ou processos; só `exportar` grava arquivos.

pub mod catalogo;
pub mod depuracao;
pub mod exportar;
pub mod historico;
pub mod importar;
pub mod lab;
pub mod model;
pub mod relatorio;
pub mod sala;
pub mod suap;

pub use lab::{Formato, Laboratorio, Mesa};
pub use model::*;
pub use sala::{Demo, Detectar, Distribuicao, Sala};
