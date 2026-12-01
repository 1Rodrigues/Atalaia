//! Canal nomeado com o núcleo do agente: uma mensagem JSON por escrita, resposta por leitura.

use ::windows::core::{s, w, PCWSTR};
use ::windows::Win32::Foundation::{
    CloseHandle, ERROR_MORE_DATA, GENERIC_READ, GENERIC_WRITE, HANDLE,
};
use ::windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_NONE, OPEN_EXISTING,
};
use ::windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use ::windows::Win32::System::Pipes::{
    GetNamedPipeServerSessionId, SetNamedPipeHandleState, PIPE_READMODE_MESSAGE,
};
use serde_json::Value;
use std::time::Duration;

const CANO: &str = r"\\.\pipe\atalaia-auxiliar";

pub struct Cano(HANDLE);

// A alça só é usada pela thread da conversa.
unsafe impl Send for Cano {}

impl Drop for Cano {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

impl Cano {
    /// Abre o canal (o núcleo pode estar subindo: tenta por 10 s) e confere que do outro lado
    /// está um serviço do Windows. Um programa do aluno não roda na sessão 0.
    pub fn abrir() -> Result<Cano, String> {
        let nome: Vec<u16> = CANO.encode_utf16().chain([0]).collect();
        let mut ultimo = String::new();
        for _ in 0..20 {
            let alca = unsafe {
                CreateFileW(
                    PCWSTR(nome.as_ptr()),
                    (GENERIC_READ | GENERIC_WRITE).0,
                    FILE_SHARE_NONE,
                    None,
                    OPEN_EXISTING,
                    FILE_FLAGS_AND_ATTRIBUTES(0),
                    None,
                )
            };
            match alca {
                Ok(alca) => {
                    let cano = Cano(alca);
                    let mut sessao = u32::MAX;
                    unsafe {
                        GetNamedPipeServerSessionId(cano.0, &mut sessao)
                            .map_err(|e| format!("não consegui conferir o agente: {e}"))?;
                        let modo = PIPE_READMODE_MESSAGE;
                        SetNamedPipeHandleState(cano.0, Some(&modo), None, None).map_err(|e| {
                            format!("não consegui preparar o canal com o agente: {e}")
                        })?;
                    }
                    // No Wine (testes no Linux) todo processo está na mesma sessão: não dá para conferir.
                    if sessao != 0 && !no_wine() {
                        return Err("o canal do agente foi aberto por um programa que não é o serviço do Atalaia".into());
                    }
                    return Ok(cano);
                }
                Err(erro) => ultimo = erro.to_string(),
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        Err(format!(
            "o agente do Atalaia não está em avaliação nesta máquina ({ultimo})"
        ))
    }

    /// Manda uma mensagem e espera a resposta. `None`: o núcleo fechou o canal.
    pub fn conversar(&self, mensagem: &Value) -> Option<Value> {
        let texto = mensagem.to_string();
        let mut escritos = 0u32;
        unsafe { WriteFile(self.0, Some(texto.as_bytes()), Some(&mut escritos), None) }.ok()?;
        let mut tudo = Vec::new();
        let mut bloco = vec![0u8; 64 * 1024];
        loop {
            let mut lidos = 0u32;
            let resultado = unsafe { ReadFile(self.0, Some(&mut bloco), Some(&mut lidos), None) };
            tudo.extend_from_slice(&bloco[..lidos as usize]);
            match resultado {
                Ok(()) => break,
                Err(erro) if erro.code() == ERROR_MORE_DATA.to_hresult() => continue,
                Err(_) => return None,
            }
        }
        serde_json::from_slice(&tudo).ok()
    }
}

fn no_wine() -> bool {
    unsafe {
        GetModuleHandleW(w!("ntdll.dll"))
            .is_ok_and(|ntdll| GetProcAddress(ntdll, s!("wine_get_version")).is_some())
    }
}
