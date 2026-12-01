//! Janelas da sessão do aluno: títulos com palavras da lista, janela em foco e captura da tela.
//! Só é chamado durante a avaliação. Título que não casa com a lista nunca sai daqui; da janela em
//! foco vão o programa e o título (contrato: `sinal.resumo.janela`).

use crate::comum;
use ::windows::core::BOOL;
use ::windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use ::windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT,
    DIB_RGB_COLORS, HALFTONE, SRCCOPY,
};
use ::windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetSystemMetrics, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub fn titulo_de(janela: HWND) -> String {
    let mut titulo = [0u16; 512];
    let letras = unsafe { GetWindowTextW(janela, &mut titulo) };
    String::from_utf16_lossy(&titulo[..letras.max(0) as usize])
}

pub fn pid_de(janela: HWND) -> u32 {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(janela, Some(&mut pid)) };
    pid
}

/// Caminho completo do executável de um processo.
pub fn caminho_do_programa(pid: u32) -> Option<String> {
    unsafe {
        let processo = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut caminho = [0u16; 1024];
        let mut tamanho = caminho.len() as u32;
        let ok = QueryFullProcessImageNameW(
            processo,
            PROCESS_NAME_WIN32,
            ::windows::core::PWSTR(caminho.as_mut_ptr()),
            &mut tamanho,
        );
        let _ = CloseHandle(processo);
        ok.ok()?;
        Some(String::from_utf16_lossy(&caminho[..tamanho as usize]))
    }
}

pub fn programa_de(pid: u32) -> String {
    caminho_do_programa(pid)
        .map(|c| c.rsplit('\\').next().unwrap_or("").to_string())
        .unwrap_or_default()
}

/// Janelas visíveis com título (de outros programas: as do próprio app não contam).
pub fn janelas_visiveis() -> Vec<HWND> {
    unsafe extern "system" fn cada(janela: HWND, lista: LPARAM) -> BOOL {
        let lista = &mut *(lista.0 as *mut Vec<HWND>);
        if IsWindowVisible(janela).as_bool() {
            lista.push(janela);
        }
        BOOL(1)
    }
    let mut lista: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(cada), LPARAM(&mut lista as *mut Vec<HWND> as isize));
    }
    let eu = std::process::id();
    lista.retain(|j| pid_de(*j) != eu);
    lista
}

/// Títulos que contêm uma palavra da lista do professor (o que o auxiliar Win32 fazia).
pub fn titulos_com_palavras(
    palavras: &[String],
    relatadas: &mut HashMap<String, Instant>,
) -> Vec<Value> {
    if palavras.is_empty() {
        return Vec::new();
    }
    let foco = unsafe { GetForegroundWindow() };
    let mut achadas = Vec::new();
    for janela in janelas_visiveis() {
        let titulo = titulo_de(janela);
        if titulo.trim().is_empty() {
            continue;
        }
        let Some(palavra) = comum::palavra_em(&titulo, palavras) else {
            continue;
        };
        let programa = programa_de(pid_de(janela));
        if comum::eh_editor(&programa) || comum::nome_base(&programa).starts_with("atalaia") {
            continue;
        }
        let chave = format!("{programa}|{palavra}");
        if relatadas
            .get(&chave)
            .is_some_and(|quando| quando.elapsed() < Duration::from_secs(30))
        {
            continue;
        }
        relatadas.insert(chave, Instant::now());
        let titulo: String = titulo.chars().take(200).collect();
        achadas.push(json!({"palavra": palavra, "programa": programa, "titulo": titulo, "foco": janela == foco}));
    }
    achadas
}

/// Programa e título da janela em primeiro plano.
pub fn janela_em_foco() -> Option<Value> {
    let janela = unsafe { GetForegroundWindow() };
    if janela.0.is_null() {
        return None;
    }
    let titulo: String = titulo_de(janela).chars().take(200).collect();
    Some(json!({"programa": programa_de(pid_de(janela)), "titulo": titulo}))
}

/// Captura de todos os monitores, reduzida a `largura_max`, em JPEG. Devolve (jpeg, largura, altura).
pub fn capturar(largura_max: i32) -> Result<(Vec<u8>, u32, u32), String> {
    unsafe {
        let (x, y) = (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
        );
        let (largura, altura) = (
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        );
        if largura <= 0 || altura <= 0 {
            return Err("sem tela para capturar (sessão bloqueada ou desconectada)".into());
        }
        let escala = (largura_max as f64 / largura as f64).min(1.0);
        let (destino_l, destino_a) = (
            ((largura as f64 * escala).round() as i32).max(1),
            ((altura as f64 * escala).round() as i32).max(1),
        );

        let tela = GetDC(None);
        if tela.is_invalid() {
            return Err("não consegui abrir a tela".into());
        }
        let memoria = CreateCompatibleDC(Some(tela));
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: destino_l,
            biHeight: -destino_a, // de cima para baixo
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let resultado = (|| {
            let imagem = CreateDIBSection(Some(memoria), &info, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|e| format!("não consegui preparar a imagem: {e}"))?;
            let antes = SelectObject(memoria, imagem.into());
            SetStretchBltMode(memoria, HALFTONE);
            let copiou = StretchBlt(
                memoria,
                0,
                0,
                destino_l,
                destino_a,
                Some(tela),
                x,
                y,
                largura,
                altura,
                SRCCOPY | CAPTUREBLT,
            );
            SelectObject(memoria, antes);
            let saida = if copiou.as_bool() && !bits.is_null() {
                let pixels = std::slice::from_raw_parts(
                    bits as *const u8,
                    (destino_l * destino_a * 4) as usize,
                );
                let mut jpeg = Vec::new();
                jpeg_encoder::Encoder::new(&mut jpeg, 70)
                    .encode(
                        pixels,
                        destino_l as u16,
                        destino_a as u16,
                        jpeg_encoder::ColorType::Bgra,
                    )
                    .map(|_| (jpeg, destino_l as u32, destino_a as u32))
                    .map_err(|e| format!("não consegui gerar o JPEG: {e}"))
            } else {
                Err("o Windows não deixou copiar a tela".into())
            };
            let _ = DeleteObject(imagem.into());
            saida
        })();
        let _ = DeleteDC(memoria);
        ReleaseDC(None, tela);
        resultado
    }
}

/// A própria janela acompanha a área virtual atual. A sonda precisa ser uma janela de
/// aplicativo: o Shell não atribui área a toolwindows/no-activate sem WS_EX_APPWINDOW.
/// Mantém a sonda entre tiques enquanto o Shell registra a janela, sem bloquear a UI.
pub fn seguir_area_virtual(alca: isize, cobertura: bool) -> Result<bool, String> {
    use ::windows::core::{w, GUID};
    use ::windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use ::windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
    use ::windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SW_SHOWNOACTIVATE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_POPUP,
    };
    use std::cell::RefCell;

    struct Sonda(HWND, Instant);
    impl Drop for Sonda {
        fn drop(&mut self) {
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }
    struct Areas {
        gerente: Result<IVirtualDesktopManager, String>,
        sonda: Option<Sonda>,
    }
    thread_local! {
        static AREAS: RefCell<Areas> = RefCell::new(Areas {
            gerente: unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_INPROC_SERVER)
                    .map_err(|e| format!("gerente de áreas virtuais: {e}"))
            },
            sonda: None,
        });
    }
    AREAS.with(|areas| unsafe {
        let mut areas = areas.borrow_mut();
        let gerente = areas.gerente.as_ref().map_err(Clone::clone)?.clone();
        let janela = HWND(alca as *mut _);
        // O Shell sobe a barra de tarefas ao trocar de área. Reafirma a cobertura sem
        // roubar foco nem alterar a ordem das janelas durante o uso normal da pílula.
        if cobertura && GetForegroundWindow() != janela {
            SetWindowPos(
                janela,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
            )
            .map_err(|e| format!("manter cobertura da tela: {e}"))?;
        }
        if gerente
            .IsWindowOnCurrentVirtualDesktop(janela)
            .map_err(|e| format!("consultar área da janela: {e}"))?
            .as_bool()
        {
            areas.sonda = None;
            return Ok(false);
        }
        // Uma janela comum em foco evita criar sonda. Explorer/área vazia podem não ter GUID.
        let foco = GetForegroundWindow();
        let area_atual = |alvo| {
            if !gerente
                .IsWindowOnCurrentVirtualDesktop(alvo)
                .ok()?
                .as_bool()
            {
                return None;
            }
            gerente
                .GetWindowDesktopId(alvo)
                .ok()
                .filter(|id| *id != GUID::zeroed())
        };
        let mut destino = area_atual(foco);
        if destino.is_none() {
            if areas
                .sonda
                .as_ref()
                .is_some_and(|s| s.1.elapsed() > Duration::from_secs(1))
            {
                areas.sonda = None;
            }
            if areas.sonda.is_none() {
                let sonda = CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_APPWINDOW,
                    w!("STATIC"),
                    w!(""),
                    WS_POPUP,
                    -32000,
                    -32000,
                    1,
                    1,
                    None,
                    None,
                    None,
                    None,
                )
                .map_err(|e| format!("sonda de área virtual: {e}"))?;
                let _ = ShowWindow(sonda, SW_SHOWNOACTIVATE);
                areas.sonda = Some(Sonda(sonda, Instant::now()));
            }
            destino = area_atual(areas.sonda.as_ref().unwrap().0);
        }
        let Some(destino) = destino else {
            return Ok(false);
        };
        gerente
            .MoveWindowToDesktop(janela, &destino)
            .map_err(|e| format!("mover janela para área atual: {e}"))?;
        areas.sonda = None;
        Ok(true)
    })
}
