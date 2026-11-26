//! Quem é um processo: caminho, linha de comando, nome original, dono, unidade de origem.

use super::util::{de_ponteiro, de_w, w, Alca};
use crate::detectores::processos::InfoProcesso;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;
use windows_sys::Win32::Foundation::{HANDLE, HLOCAL, LocalFree};
use windows_sys::Win32::Security::{GetLengthSid, GetTokenInformation, IsWellKnownSid, LookupAccountSidW, TokenUser, TOKEN_QUERY, TOKEN_USER,
    WinLocalServiceSid, WinLocalSystemSid, WinNetworkServiceSid};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, GetDriveTypeW, GetFileVersionInfoSizeW, GetFileVersionInfoW,
    VerQueryValueW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW,
    PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::Ioctl::{PropertyStandardQuery, StorageDeviceProperty, IOCTL_STORAGE_QUERY_PROPERTY,
    STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY};
use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows_sys::Win32::System::Threading::{OpenProcess, OpenProcessToken, QueryFullProcessImageNameW,
    TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::UI::Shell::CommandLineToArgvW;

#[link(name = "ntdll")]
extern "system" {
    fn NtQueryInformationProcess(processo: HANDLE, classe: i32, saida: *mut c_void, tamanho: u32, devolvido: *mut u32) -> i32;
    pub fn NtResumeProcess(processo: HANDLE) -> i32;
}

const PROCESS_BASIC_INFORMATION_CLASSE: i32 = 0;
const PROCESS_COMMAND_LINE_CLASSE: i32 = 60;
const DRIVE_REMOVABLE: u32 = 2;
const BUS_USB: i32 = 7;

#[repr(C)]
struct InformacaoBasica {
    saida: isize,
    peb: *mut c_void,
    afinidade: usize,
    prioridade: isize,
    pid: usize,
    pai: usize,
}

#[repr(C)]
struct TextoUnicode {
    tamanho: u16,
    maximo: u16,
    buffer: *const u16,
}

pub fn abrir(pid: u32, acesso: u32) -> Option<Alca> {
    Alca::nova(unsafe { OpenProcess(acesso, 0, pid) })
}

fn caminho_de(processo: &Alca) -> Option<String> {
    let mut buffer = vec![0u16; 1024];
    let mut tamanho = buffer.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(processo.0, 0, buffer.as_mut_ptr(), &mut tamanho) };
    (ok != 0).then(|| String::from_utf16_lossy(&buffer[..tamanho as usize]))
}

fn pai_de(processo: &Alca) -> u32 {
    let mut info: InformacaoBasica = unsafe { std::mem::zeroed() };
    let status = unsafe {
        NtQueryInformationProcess(processo.0, PROCESS_BASIC_INFORMATION_CLASSE, &mut info as *mut _ as *mut c_void,
                                  std::mem::size_of::<InformacaoBasica>() as u32, std::ptr::null_mut())
    };
    if status >= 0 { info.pai as u32 } else { 0 }
}

fn linha_de_comando(processo: &Alca) -> Vec<String> {
    let mut buffer = vec![0u8; 16 * 1024];
    let mut devolvido = 0u32;
    let status = unsafe {
        NtQueryInformationProcess(processo.0, PROCESS_COMMAND_LINE_CLASSE, buffer.as_mut_ptr() as *mut c_void,
                                  buffer.len() as u32, &mut devolvido)
    };
    if status < 0 {
        return Vec::new();
    }
    unsafe {
        let texto = &*(buffer.as_ptr() as *const TextoUnicode);
        if texto.buffer.is_null() || texto.tamanho == 0 {
            return Vec::new();
        }
        let mut linha: Vec<u16> = std::slice::from_raw_parts(texto.buffer, texto.tamanho as usize / 2).to_vec();
        linha.push(0);
        let mut quantos = 0i32;
        let argumentos = CommandLineToArgvW(linha.as_ptr(), &mut quantos);
        if argumentos.is_null() {
            return Vec::new();
        }
        let saida = (0..quantos as usize).map(|i| de_ponteiro(*argumentos.add(i))).collect();
        LocalFree(argumentos as HLOCAL);
        saida
    }
}

/// (roda como SYSTEM ou conta de serviço?, nome da conta dona).
fn dono(processo: &Alca) -> (bool, Option<String>) {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(processo.0, TOKEN_QUERY, &mut token) == 0 {
            return (false, None);
        }
        let token = Alca(token);
        let mut buffer = vec![0u64; 40];
        let mut tamanho = 0u32;
        if GetTokenInformation(token.0, TokenUser, buffer.as_mut_ptr() as *mut c_void, (buffer.len() * 8) as u32, &mut tamanho) == 0 {
            return (false, None);
        }
        let usuario = &*(buffer.as_ptr() as *const TOKEN_USER);
        let sid = usuario.User.Sid;
        if [WinLocalSystemSid, WinLocalServiceSid, WinNetworkServiceSid].iter().any(|tipo| IsWellKnownSid(sid, *tipo) != 0) {
            return (true, None);
        }
        // O nome da conta é consultado uma vez por SID (a consulta pode ir ao domínio).
        let bytes = std::slice::from_raw_parts(sid as *const u8, GetLengthSid(sid) as usize).to_vec();
        if let Some(nome) = CONTAS.lock().unwrap().get_or_insert_with(HashMap::new).get(&bytes) {
            return (false, nome.clone());
        }
        let (mut nome, mut dominio) = ([0u16; 256], [0u16; 256]);
        let (mut tn, mut td, mut uso) = (256u32, 256u32, 0i32);
        let achou = LookupAccountSidW(std::ptr::null(), sid, nome.as_mut_ptr(), &mut tn, dominio.as_mut_ptr(), &mut td, &mut uso) != 0;
        let nome = achou.then(|| de_w(&nome)).filter(|n| !n.is_empty());
        CONTAS.lock().unwrap().get_or_insert_with(HashMap::new).insert(bytes, nome.clone());
        (false, nome)
    }
}

static CONTAS: Mutex<Option<HashMap<Vec<u8>, Option<String>>>> = Mutex::new(None);
static NOMES_ORIGINAIS: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);
static UNIDADES: Mutex<Option<HashMap<char, bool>>> = Mutex::new(None);

/// Nome original gravado no recurso de versão do executável (resiste a renomear o arquivo).
pub fn nome_original(caminho: &str) -> Option<String> {
    let chave = caminho.to_lowercase();
    if let Some(conhecido) = NOMES_ORIGINAIS.lock().unwrap().get_or_insert_with(HashMap::new).get(&chave) {
        return conhecido.clone();
    }
    let lido = unsafe { ler_nome_original(caminho) };
    let mut cache = NOMES_ORIGINAIS.lock().unwrap();
    let cache = cache.get_or_insert_with(HashMap::new);
    if cache.len() > 2000 {
        cache.clear();
    }
    cache.insert(chave, lido.clone());
    lido
}

unsafe fn ler_nome_original(caminho: &str) -> Option<String> {
    let arquivo = w(caminho);
    let mut ignorado = 0u32;
    let tamanho = GetFileVersionInfoSizeW(arquivo.as_ptr(), &mut ignorado);
    if tamanho == 0 || tamanho > 4 << 20 {
        return None;
    }
    let mut dados = vec![0u8; tamanho as usize];
    if GetFileVersionInfoW(arquivo.as_ptr(), 0, tamanho, dados.as_mut_ptr() as *mut c_void) == 0 {
        return None;
    }
    let mut ponteiro: *mut c_void = std::ptr::null_mut();
    let mut comprimento = 0u32;
    let mut idiomas: Vec<(u16, u16)> = Vec::new();
    if VerQueryValueW(dados.as_ptr() as *const c_void, w("\\VarFileInfo\\Translation").as_ptr(), &mut ponteiro, &mut comprimento) != 0
        && !ponteiro.is_null() {
        let pares = std::slice::from_raw_parts(ponteiro as *const u16, comprimento as usize / 2);
        idiomas.extend(pares.chunks_exact(2).map(|p| (p[0], p[1])));
    }
    idiomas.extend([(0x0409, 0x04B0), (0x0409, 0x04E4), (0x0000, 0x04B0)]);
    for (idioma, pagina) in idiomas {
        for campo in ["OriginalFilename", "InternalName"] {
            let consulta = w(&format!("\\StringFileInfo\\{idioma:04x}{pagina:04x}\\{campo}"));
            let mut texto: *mut c_void = std::ptr::null_mut();
            let mut letras = 0u32;
            if VerQueryValueW(dados.as_ptr() as *const c_void, consulta.as_ptr(), &mut texto, &mut letras) != 0
                && !texto.is_null() && letras > 1 {
                let nome = de_w(std::slice::from_raw_parts(texto as *const u16, letras as usize));
                let nome = nome.trim().to_string();
                if !nome.is_empty() {
                    return Some(nome);
                }
            }
        }
    }
    None
}

/// Verdadeiro se a unidade (letra) é um pendrive ou disco ligado por USB.
pub fn unidade_externa(letra: char) -> bool {
    let letra = letra.to_ascii_uppercase();
    if let Some(conhecida) = UNIDADES.lock().unwrap().get_or_insert_with(HashMap::new).get(&letra) {
        return *conhecida;
    }
    let externa = unsafe {
        if GetDriveTypeW(w(&format!("{letra}:\\")).as_ptr()) == DRIVE_REMOVABLE {
            true
        } else {
            // Disco externo aparece como "fixo"; o barramento (USB) é que o denuncia.
            let volume = CreateFileW(w(&format!("\\\\.\\{letra}:")).as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE,
                                     std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
            match Alca::nova(volume) {
                Some(volume) => {
                    let consulta = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceProperty, QueryType: PropertyStandardQuery, AdditionalParameters: [0] };
                    let mut saida = [0u8; 1024];
                    let mut devolvido = 0u32;
                    let ok = DeviceIoControl(volume.0, IOCTL_STORAGE_QUERY_PROPERTY, &consulta as *const _ as *const c_void,
                                             std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32, saida.as_mut_ptr() as *mut c_void,
                                             saida.len() as u32, &mut devolvido, std::ptr::null_mut());
                    if ok != 0 && devolvido as usize >= std::mem::size_of::<STORAGE_DEVICE_DESCRIPTOR>() {
                        let descritor = &*(saida.as_ptr() as *const STORAGE_DEVICE_DESCRIPTOR);
                        descritor.BusType == BUS_USB || descritor.RemovableMedia != 0
                    } else {
                        false
                    }
                }
                None => false,
            }
        }
    };
    UNIDADES.lock().unwrap().get_or_insert_with(HashMap::new).insert(letra, externa);
    externa
}

/// A lista de unidades mudou (pendrive entrou ou saiu): o que se sabia delas deixa de valer.
pub fn esquecer_unidades() {
    if let Some(cache) = UNIDADES.lock().unwrap().as_mut() {
        cache.clear();
    }
}

fn nome_do_arquivo(caminho: &str) -> String {
    caminho.rsplit(['\\', '/']).next().unwrap_or(caminho).to_string()
}

/// Tudo o que dá para saber de um processo vivo. `nome_reserva` vem do evento do sistema, para
/// quando o processo já morreu ou não deixa abrir.
pub fn info(pid: u32, nome_reserva: Option<&str>, pai_reserva: u32) -> Option<InfoProcesso> {
    let mut p = InfoProcesso { pid, pai: pai_reserva, nome: nome_reserva.map(nome_do_arquivo).unwrap_or_default(), ..Default::default() };
    let mut sessao = 0u32;
    if unsafe { ProcessIdToSessionId(pid, &mut sessao) } != 0 {
        p.sessao = sessao;
    }
    if let Some(processo) = abrir(pid, PROCESS_QUERY_LIMITED_INFORMATION) {
        if let Some(caminho) = caminho_de(&processo) {
            p.nome = nome_do_arquivo(&caminho);
            let letra = caminho.chars().next().filter(|_| caminho.as_bytes().get(1) == Some(&b':'));
            p.removivel = letra.map_or(false, |l| l.to_ascii_uppercase() != 'C' && unidade_externa(l));
            p.nome_original = nome_original(&caminho);
            p.caminho = Some(caminho);
        }
        let pai = pai_de(&processo);
        if pai != 0 {
            p.pai = pai;
        }
        p.cmdline = linha_de_comando(&processo);
        (p.de_sistema, p.usuario) = dono(&processo);
    }
    (!p.nome.is_empty()).then_some(p)
}

/// Retrato rápido de todos os processos: (pid, pai, nome do executável).
pub fn retrato() -> Vec<(u32, u32, String)> {
    let mut saida = Vec::new();
    unsafe {
        let Some(foto) = Alca::nova(CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)) else { return saida };
        let mut item: PROCESSENTRY32W = std::mem::zeroed();
        item.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if Process32FirstW(foto.0, &mut item) != 0 {
            loop {
                if item.th32ProcessID != 0 {
                    saida.push((item.th32ProcessID, item.th32ParentProcessID, de_w(&item.szExeFile)));
                }
                if Process32NextW(foto.0, &mut item) == 0 {
                    break;
                }
            }
        }
    }
    saida
}

/// Memória em uso pelo processo (conjunto de trabalho), em MB.
pub fn memoria_mb(pid: u32) -> Option<u64> {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    let processo = abrir(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut contadores: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    contadores.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    let ok = unsafe { K32GetProcessMemoryInfo(processo.0, &mut contadores, contadores.cb) } != 0;
    ok.then(|| contadores.WorkingSetSize as u64 / (1024 * 1024))
}

pub fn encerrar(pid: u32) -> bool {
    abrir(pid, PROCESS_TERMINATE).map_or(false, |processo| unsafe { TerminateProcess(processo.0, 1) } != 0)
}
