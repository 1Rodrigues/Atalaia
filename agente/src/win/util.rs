//! Miudezas da API do Windows: textos em UTF-16, alças que se fecham sozinhas, registro.

use std::ffi::c_void;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Registry::{RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ};

/// Texto para a API: UTF-16 terminado em zero.
pub fn w(texto: &str) -> Vec<u16> {
    texto.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Texto vindo da API: lê até o primeiro zero.
pub fn de_w(dados: &[u16]) -> String {
    let fim = dados.iter().position(|c| *c == 0).unwrap_or(dados.len());
    String::from_utf16_lossy(&dados[..fim])
}

/// Texto vindo de um ponteiro terminado em zero.
///
/// # Safety
/// O ponteiro precisa ser nulo ou apontar para UTF-16 terminado em zero.
pub unsafe fn de_ponteiro(ponteiro: *const u16) -> String {
    if ponteiro.is_null() {
        return String::new();
    }
    let mut tamanho = 0;
    while *ponteiro.add(tamanho) != 0 {
        tamanho += 1;
        if tamanho > 32_768 {
            break;
        }
    }
    String::from_utf16_lossy(std::slice::from_raw_parts(ponteiro, tamanho))
}

pub fn ultimo_erro() -> u32 {
    unsafe { GetLastError() }
}

/// Alça do Windows fechada automaticamente.
pub struct Alca(pub HANDLE);

impl Alca {
    pub fn nova(alca: HANDLE) -> Option<Alca> {
        if alca.is_null() || alca == INVALID_HANDLE_VALUE { None } else { Some(Alca(alca)) }
    }
}

impl Drop for Alca {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

unsafe impl Send for Alca {}
unsafe impl Sync for Alca {}

/// Lê um texto do registro (HKLM).
pub fn registro_texto(chave: &str, valor: &str) -> Option<String> {
    unsafe {
        let mut aberta: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, w(chave).as_ptr(), 0, KEY_READ, &mut aberta) != 0 {
            return None;
        }
        let mut buffer = vec![0u16; 512];
        let mut bytes = (buffer.len() * 2) as u32;
        let resultado = RegQueryValueExW(aberta, w(valor).as_ptr(), std::ptr::null(), std::ptr::null_mut(),
                                         buffer.as_mut_ptr() as *mut u8, &mut bytes);
        RegCloseKey(aberta);
        (resultado == 0).then(|| de_w(&buffer[..(bytes as usize / 2).min(buffer.len())]))
    }
}

pub fn nulo<T>() -> *mut T {
    std::ptr::null_mut()
}

