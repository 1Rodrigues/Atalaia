//! O que depende do sistema operacional. O alvo é o Windows (`windows.rs` e `crate::win`); o
//! Linux tem o mínimo para desenvolver e testar o núcleo contra o painel de verdade.

#[cfg(not(windows))]
mod linux;
#[cfg(not(windows))]
pub use linux::*;

#[cfg(windows)]
pub use crate::win::plataforma::*;
