//! Auxiliar na sessão do estudante.
//!
//! Serviços do Windows vivem na "sessão 0": não enxergam janelas nem conseguem desenhar na tela.
//! Durante uma avaliação o núcleo abre, na sessão de quem está logado, este mesmo executável no
//! papel `auxiliar`. Ele faz três coisas e só existe enquanto a avaliação dura:
//!
//! 1. mostra o aviso de monitoramento ao estudante (item 11.3 do edital);
//! 2. mantém uma faixa permanente no topo da tela;
//! 3. olha os TÍTULOS das janelas abertas e avisa o núcleo apenas quando um deles contém uma
//!    palavra da lista do professor ("ChatGPT", "Copilot"...). Título que não casa nunca sai da
//!    sessão do estudante. Nenhum conteúdo de tela ou de página é lido.
//!
//! O auxiliar roda com a conta do estudante, então ele pode encerrá-lo ou suspendê-lo. O núcleo
//! percebe o silêncio em poucos segundos, alerta o professor e abre outro.

use super::adaptadores::sessoes;
use super::processo;
use super::util::{de_w, nulo, w, Alca};
use crate::detectores::{Contexto, Detector, EmThread, Emissor};
use crate::politica;
use crate::protocolo::ALERTA;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HANDLE, HWND, LocalFree, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect, SetBkMode,
    SetTextColor, DT_CENTER, DT_SINGLELINE, DT_VCENTER, PAINTSTRUCT};
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, ReadFile, WriteFile, OPEN_EXISTING, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId,
    GetNamedPipeClientSessionId, SetNamedPipeHandleState, PIPE_READMODE_MESSAGE, PIPE_TYPE_MESSAGE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT};
use windows_sys::Win32::System::RemoteDesktop::WTSQueryUserToken;
use windows_sys::Win32::System::Threading::{CreateProcessAsUserW, GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CANO: &str = r"\\.\pipe\atalaia-auxiliar";
const TEXTO_DA_FAIXA: &str = "AVALIAÇÃO EM ANDAMENTO  ·  este computador está sendo monitorado (Atalaia)";
const TEXTO_DO_AVISO: &str = "Este computador está sendo monitorado durante a avaliação.\n\n\
O que é observado, somente enquanto a avaliação durar:\n\
  • programas abertos e extensões de IA em editores e navegadores;\n\
  • endereços dos sites acessados (não o conteúdo das páginas);\n\
  • dispositivos conectados (pendrive, celular, outra rede);\n\
  • tentativas de encerrar o monitoramento.\n\n\
Não são coletados: teclas digitadas, senhas, conteúdo de telas, de páginas ou de arquivos.\n\
Os registros ficam apenas no computador do professor, na rede do laboratório.";

// ================================================================== lado do núcleo (serviço)

struct Central {
    emissor: Option<Emissor>,
    palavras: Vec<String>,
    /// sessão -> último contato do auxiliar
    vistos: HashMap<u32, Instant>,
}

static ESCUTA_LIGADA: AtomicBool = AtomicBool::new(false);

fn central() -> std::sync::MutexGuard<'static, Central> {
    static CENTRAL: std::sync::OnceLock<Mutex<Central>> = std::sync::OnceLock::new();
    CENTRAL.get_or_init(|| Mutex::new(Central { emissor: None, palavras: Vec::new(), vistos: HashMap::new() }))
        .lock().unwrap_or_else(|envenenado| envenenado.into_inner())
}

pub fn presente() -> bool {
    ESCUTA_LIGADA.load(Ordering::Acquire)
        && central().vistos.values().any(|v| v.elapsed() < Duration::from_secs(4))
}

fn meu_executavel() -> String {
    std::env::current_exe().map(|c| c.display().to_string()).unwrap_or_default()
}

unsafe fn ler(cano: HANDLE) -> Option<Value> {
    let mut buffer = vec![0u8; 32 * 1024];
    let mut lidos = 0u32;
    if ReadFile(cano, buffer.as_mut_ptr(), buffer.len() as u32, &mut lidos, nulo()) == 0 || lidos == 0 {
        return None;
    }
    serde_json::from_slice(&buffer[..lidos as usize]).ok()
}

unsafe fn escrever(cano: HANDLE, mensagem: &Value) -> bool {
    let texto = mensagem.to_string();
    let mut escritos = 0u32;
    WriteFile(cano, texto.as_ptr(), texto.len() as u32, &mut escritos, nulo()) != 0
}

fn atender(cano: Alca) {
    unsafe {
        // Só o próprio executável do agente é aceito do outro lado do cano.
        let (mut pid, mut sessao) = (0u32, 0u32);
        GetNamedPipeClientProcessId(cano.0, &mut pid);
        GetNamedPipeClientSessionId(cano.0, &mut sessao);
        let legitimo = processo::info(pid, None, 0).and_then(|p| p.caminho)
            .map_or(false, |c| c.eq_ignore_ascii_case(&meu_executavel()));
        if !legitimo {
            if let Some(emissor) = central().emissor.clone() {
                emissor.emitir_espacado("auxiliar_falso", Duration::from_secs(60), "auxiliar_falso", ALERTA,
                    "Um programa tentou se passar pelo auxiliar do agente", json!({"pid": pid}));
            }
            return;
        }
        while let Some(pedido) = ler(cano.0) {
            let (emissor, palavras) = {
                let mut central = central();
                central.vistos.insert(sessao, Instant::now());
                (central.emissor.clone(), central.palavras.clone())
            };
            if let Some(emissor) = &emissor {
                for janela in pedido["janelas"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
                    let (palavra, programa) = (janela["palavra"].as_str().unwrap_or("?"), janela["programa"].as_str().unwrap_or("?"));
                    let titulo: String = janela["titulo"].as_str().unwrap_or("").chars().take(120).collect();
                    let foco = if janela["foco"].as_bool() == Some(true) { "em primeiro plano" } else { "aberta" };
                    emissor.emitir_espacado(&format!("janela|{programa}|{palavra}"), Duration::from_secs(30), "janela_ia", ALERTA,
                        &format!("Janela {foco} com \"{palavra}\" no título: {titulo} ({programa})"),
                        json!({"palavra": palavra, "programa": programa, "titulo": titulo, "foco": janela["foco"]}));
                }
            }
            if !escrever(cano.0, &json!({"ativa": emissor.is_some(), "palavras": palavras})) {
                break;
            }
        }
        central().vistos.remove(&sessao);
    }
}

fn escutar() {
    unsafe {
        // SYSTEM e Administradores: tudo. Usuários interativos: ler e escrever no cano.
        let mut descritor: *mut c_void = nulo();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(w("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)(A;;GRGW;;;AU)").as_ptr(), 1, &mut descritor, nulo());
        let atributos = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: descritor, bInheritHandle: 0 };
        loop {
            let cano = CreateNamedPipeW(w(CANO).as_ptr(), PIPE_ACCESS_DUPLEX, PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_WAIT,
                                        PIPE_UNLIMITED_INSTANCES, 32 * 1024, 32 * 1024, 0, &atributos);
            let Some(cano) = Alca::nova(cano) else {
                std::thread::sleep(Duration::from_secs(2));
                continue;
            };
            if ConnectNamedPipe(cano.0, nulo()) == 0 && super::util::ultimo_erro() != 535 {
                continue;
            }
            let _ = std::thread::Builder::new().name("auxiliar".into()).stack_size(128 * 1024).spawn(move || atender(cano));
        }
        #[allow(unreachable_code)]
        { LocalFree(descritor); }
    }
}

/// Abre o auxiliar na sessão indicada, com a conta de quem está logado nela. Devolve o pid.
fn abrir_na_sessao(sessao: u32) -> Option<u32> {
    unsafe {
        let mut token: HANDLE = nulo();
        if WTSQueryUserToken(sessao, &mut token) == 0 {
            return None;
        }
        let token = Alca(token);
        let mut ambiente: *mut c_void = nulo();
        CreateEnvironmentBlock(&mut ambiente, token.0, 0);
        let exe = meu_executavel();
        let mut linha = w(&format!("\"{exe}\" auxiliar"));
        let mut area = w("winsta0\\default");
        let mut inicio: STARTUPINFOW = std::mem::zeroed();
        inicio.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        inicio.lpDesktop = area.as_mut_ptr();
        let mut info: PROCESS_INFORMATION = std::mem::zeroed();
        // 0x400 = ambiente em Unicode; 0x08000000 = sem janela de console.
        let ok = CreateProcessAsUserW(token.0, w(&exe).as_ptr(), linha.as_mut_ptr(), std::ptr::null(), std::ptr::null(), 0,
                                      0x0000_0400 | 0x0800_0000, ambiente, std::ptr::null(), &inicio, &mut info);
        if !ambiente.is_null() {
            DestroyEnvironmentBlock(ambiente);
        }
        if ok == 0 {
            return None;
        }
        let (_p, _t) = (Alca(info.hProcess), Alca(info.hThread));
        Some(info.dwProcessId)
    }
}

/// Encerra todos os auxiliares (instalação e desinstalação).
pub fn encerrar_todos() {
    let eu = std::process::id();
    for (pid, _, nome) in processo::retrato() {
        if pid != eu && nome.eq_ignore_ascii_case("atalaia-agente.exe") {
            if let Some(info) = processo::info(pid, None, 0) {
                if info.cmdline.iter().any(|a| a == "auxiliar") {
                    processo::encerrar(pid);
                }
            }
        }
    }
}

/// Durante a avaliação: garante um auxiliar vivo em cada sessão ativa.
pub fn detector() -> Box<dyn Detector> {
    EmThread::novo("auxiliar", |contexto: Contexto| {
        {
            let mut central = central();
            central.vistos.clear();
            central.emissor = Some(contexto.emissor.clone());
            central.palavras = contexto.politica().palavras_janela.clone();
        }
        if !ESCUTA_LIGADA.swap(true, Ordering::AcqRel) {
            let _ = std::thread::Builder::new().name("cano".into()).stack_size(128 * 1024).spawn(escutar);
        }
        // sessão -> (pid, aberto em, já respondeu alguma vez)
        let mut abertos: HashMap<u32, (u32, Instant, bool)> = HashMap::new();
        loop {
            central().palavras = contexto.politica().palavras_janela.clone();
            for sessao in sessoes().into_iter().filter(|s| s.estado == 0) {
                let contato = central().vistos.get(&sessao.id).map(|v| v.elapsed());
                let vivo = contato.map_or(false, |c| c < Duration::from_secs(4));
                match abertos.get_mut(&sessao.id) {
                    Some(aberto) if vivo => aberto.2 = true,
                    Some(aberto) if aberto.1.elapsed() < Duration::from_secs(6) => {}      // ainda subindo
                    Some(aberto) => {
                        // Estava de pé e calou: encerrado ou suspenso pelo estudante.
                        if aberto.2 {
                            contexto.emissor.emitir_espacado(&format!("auxiliar|{}", sessao.id), Duration::from_secs(10), "auxiliar_ausente", ALERTA,
                                &format!("Auxiliar de tela parou de responder na sessão de {} (encerrado ou suspenso); o agente abriu outro", sessao.usuario),
                                json!({"usuario": sessao.usuario, "sessao": sessao.id}));
                        }
                        processo::encerrar(aberto.0);
                        if let Some(pid) = abrir_na_sessao(sessao.id) {
                            *aberto = (pid, Instant::now(), false);
                        } else {
                            aberto.1 = Instant::now();
                        }
                    }
                    None => {
                        if let Some(pid) = abrir_na_sessao(sessao.id) {
                            abertos.insert(sessao.id, (pid, Instant::now(), false));
                        }
                    }
                }
            }
            if !contexto.dormir(Duration::from_secs(1)) {
                break;
            }
        }
        // Fim da avaliação: os auxiliares recebem "ativa: false" e saem sozinhos.
        central().emissor = None;
        std::thread::sleep(Duration::from_millis(1500));
        for (pid, _, _) in abertos.values() {
            processo::encerrar(*pid);
        }
    })
}

// ================================================================== lado do estudante (sessão)

struct Tela {
    cano: usize,
    palavras: Vec<String>,
    ativa: bool,
    avisou: bool,
    batidas: u32,
    ociosas: u32,
    relatadas: HashMap<String, Instant>,
    achadas: Vec<Value>,
    faixa: usize,
}

static TELA: Mutex<Option<Tela>> = Mutex::new(None);

unsafe fn programa_da_janela(janela: HWND) -> String {
    let mut pid = 0u32;
    GetWindowThreadProcessId(janela, &mut pid);
    let Some(processo) = Alca::nova(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid)) else { return String::new() };
    let mut caminho = [0u16; 512];
    let mut tamanho = caminho.len() as u32;
    if QueryFullProcessImageNameW(processo.0, 0, caminho.as_mut_ptr(), &mut tamanho) == 0 {
        return String::new();
    }
    de_w(&caminho).rsplit('\\').next().unwrap_or("").to_string()
}

unsafe extern "system" fn cada_janela(janela: HWND, _parametro: LPARAM) -> i32 {
    if IsWindowVisible(janela) == 0 {
        return 1;
    }
    let mut titulo = [0u16; 300];
    let letras = GetWindowTextW(janela, titulo.as_mut_ptr(), titulo.len() as i32);
    if letras <= 0 {
        return 1;
    }
    let titulo = de_w(&titulo);
    let mut guarda = TELA.lock().unwrap();
    let Some(tela) = guarda.as_mut() else { return 0 };
    if janela as usize == tela.faixa {
        return 1;
    }
    let Some(palavra) = politica::palavra_em(&titulo, &tela.palavras) else { return 1 };
    let programa = programa_da_janela(janela);
    // Num editor o título traz nomes de arquivos ("gemini.py"): não é indício de uso.
    if politica::ide_de(&programa).is_some() || programa.eq_ignore_ascii_case("atalaia-agente.exe") {
        return 1;
    }
    let chave = format!("{programa}|{palavra}");
    if tela.relatadas.get(&chave).map_or(true, |q| q.elapsed() > Duration::from_secs(30)) {
        tela.relatadas.insert(chave, Instant::now());
        tela.achadas.push(json!({"palavra": palavra, "programa": programa, "titulo": titulo,
                                 "foco": GetForegroundWindow() == janela}));
    }
    1
}

unsafe fn batida(janela: HWND) {
    let (cano, ativa) = {
        let mut guarda = TELA.lock().unwrap();
        let Some(tela) = guarda.as_mut() else { return };
        tela.batidas += 1;
        // Fora de avaliação o auxiliar não olha nada e só pergunta ao núcleo a cada 2 s.
        if !tela.ativa && tela.batidas % 4 != 0 {
            return;
        }
        (tela.cano as HANDLE, tela.ativa)
    };
    if ativa {
        EnumWindows(Some(cada_janela), 0);
    }
    let achadas = std::mem::take(&mut TELA.lock().unwrap().as_mut().unwrap().achadas);
    let resposta = if escrever(cano, &json!({"t": "estado", "pid": GetCurrentProcessId(), "janelas": achadas})) { ler(cano) } else { None };
    let Some(resposta) = resposta else {
        PostQuitMessage(0);                              // o núcleo sumiu: sai (ele abre outro ao voltar)
        return;
    };
    let mut guarda = TELA.lock().unwrap();
    let tela = guarda.as_mut().unwrap();
    tela.ativa = resposta["ativa"].as_bool().unwrap_or(false);
    tela.palavras = resposta["palavras"].as_array().map(|a| a.iter().filter_map(|p| p.as_str().map(str::to_string)).collect()).unwrap_or_default();
    if tela.ativa {
        tela.ociosas = 0;
        let largura = GetSystemMetrics(SM_CXSCREEN);
        let (l, a) = (720.min(largura), 26);
        SetWindowPos(janela, HWND_TOPMOST, (largura - l) / 2, 0, l, a, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        if !tela.avisou {
            tela.avisou = true;
            std::thread::spawn(|| {
                MessageBoxW(nulo(), w(TEXTO_DO_AVISO).as_ptr(), w("Atalaia — avaliação monitorada").as_ptr(),
                            MB_OK | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND);
            });
        }
    } else {
        ShowWindow(janela, SW_HIDE);
        tela.ociosas += 1;
        if tela.avisou || tela.ociosas > 5 {
            PostQuitMessage(0);                          // a avaliação acabou: o auxiliar não fica
        }
    }
}

unsafe extern "system" fn procedimento(janela: HWND, mensagem: u32, w_: WPARAM, l: LPARAM) -> LRESULT {
    match mensagem {
        WM_TIMER => {
            batida(janela);
            0
        }
        WM_PAINT => {
            let mut pintura: PAINTSTRUCT = std::mem::zeroed();
            let tinta = BeginPaint(janela, &mut pintura);
            let mut area: RECT = std::mem::zeroed();
            GetClientRect(janela, &mut area);
            let pincel = CreateSolidBrush(0x0020_20B4);  // vermelho escuro (formato 0x00BBGGRR)
            FillRect(tinta, &area, pincel);
            DeleteObject(pincel);
            SetBkMode(tinta, 1);                         // fundo transparente
            SetTextColor(tinta, 0x00FF_FFFF);
            let mut texto = w(TEXTO_DA_FAIXA);
            DrawTextW(tinta, texto.as_mut_ptr(), -1, &mut area, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            EndPaint(janela, &pintura);
            0
        }
        WM_CLOSE => 0,                                   // a faixa não fecha
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(janela, mensagem, w_, l),
    }
}

/// Papel `auxiliar`: roda na sessão do estudante até a avaliação acabar.
pub fn rodar() -> Result<(), String> {
    unsafe {
        let mut cano = None;
        for _ in 0..20 {
            // 0xC0000000 = leitura e escrita
            cano = Alca::nova(CreateFileW(w(CANO).as_ptr(), 0xC000_0000, 0, std::ptr::null(), OPEN_EXISTING, 0, nulo()));
            if cano.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        let cano = cano.ok_or("o agente não está em avaliação (auxiliar só roda durante uma avaliação)")?;
        let modo = PIPE_READMODE_MESSAGE;
        SetNamedPipeHandleState(cano.0, &modo, std::ptr::null(), std::ptr::null());

        let classe = w("AtalaiaFaixa");
        let modulo = GetModuleHandleW(std::ptr::null());
        let mut registro: WNDCLASSW = std::mem::zeroed();
        registro.lpfnWndProc = Some(procedimento);
        registro.hInstance = modulo;
        registro.lpszClassName = classe.as_ptr();
        RegisterClassW(&registro);
        let janela = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                                     classe.as_ptr(), w("Atalaia").as_ptr(), WS_POPUP, 0, 0, 720, 26, nulo(), nulo(), modulo, std::ptr::null());
        if janela.is_null() {
            return Err(format!("não consegui criar a faixa (erro {})", super::util::ultimo_erro()));
        }
        SetLayeredWindowAttributes(janela, 0, 225, LWA_ALPHA);
        *TELA.lock().unwrap() = Some(Tela { cano: cano.0 as usize, palavras: Vec::new(), ativa: true, avisou: false, batidas: 0,
                                            ociosas: 0, relatadas: HashMap::new(), achadas: Vec::new(), faixa: janela as usize });
        SetTimer(janela, 1, 500, None);
        let mut mensagem: MSG = std::mem::zeroed();
        while GetMessageW(&mut mensagem, nulo(), 0, 0) > 0 {
            TranslateMessage(&mensagem);
            DispatchMessageW(&mensagem);
        }
        drop(cano);
    }
    Ok(())
}
