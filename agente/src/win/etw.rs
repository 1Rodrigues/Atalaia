//! Sessão ETW em tempo real: o Windows avisa o agente, em vez de o agente varrer o sistema.
//!
//! Três provedores do próprio Windows, sem driver e sem captura de pacotes:
//! - `Microsoft-Windows-Kernel-Process`: início e fim de cada processo, na hora;
//! - `Microsoft-Windows-DNS-Client`: cada consulta de nome, com o PID de quem pediu, e a resposta;
//! - `Microsoft-Windows-Kernel-Network`: cada conexão TCP aberta e cada destino UDP, por processo.
//!
//! O custo é por CONEXÃO, não por pacote: baixar 3 GB gera um evento. Os eventos de dados do
//! provedor de rede (enviado/recebido) são filtrados dentro do kernel, pelo identificador.

use super::util::w;
use std::collections::HashSet;
use std::ffi::c_void;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows_sys::core::GUID;
use windows_sys::Win32::System::Diagnostics::Etw::*;

const NOME_DA_SESSAO: &str = "AtalaiaAvaliacao";
const KERNEL_PROCESS: GUID = GUID::from_u128(0x22fb2cd6_0e7b_422b_a0c7_2fad1fd0e716);
const DNS_CLIENT: GUID = GUID::from_u128(0x1c95126e_7eea_49a9_a3fe_a378b03ddb4d);
const KERNEL_NETWORK: GUID = GUID::from_u128(0x7dd42a49_5329_4832_8dfd_43d979153a88);
const FILTRO_POR_ID: u32 = 0x8000_0200;                  // EVENT_FILTER_TYPE_EVENT_ID
const TCP_V4: u16 = 12;
const TCP_V6: u16 = 28;
const UDP_V4: u16 = 42;
const UDP_V6: u16 = 58;
/// Acima disso (eventos UDP por segundo) o agente deixa de ouvir UDP por um minuto.
const TETO_UDP_POR_SEGUNDO: u32 = 3000;

#[derive(Debug)]
pub enum Evento {
    ProcessoIniciou { pid: u32, pai: u32, imagem: String },
    ProcessoTerminou { pid: u32 },
    /// Um processo pediu o endereço de um nome.
    Consulta { pid: u32, nome: String },
    /// A resposta: os endereços daquele nome.
    Resposta { nome: String, enderecos: Vec<IpAddr> },
    /// Um processo abriu conexão TCP (ou mandou UDP) para um endereço.
    Conexao { pid: u32, ip: IpAddr, porta: u16, udp: bool },
}

#[repr(C)]
struct FiltroDeIds {
    incluir: u8,
    reservado: u8,
    quantos: u16,
    ids: [u16; 8],
}

struct Contexto {
    saida: Sender<Evento>,
    udp_no_segundo: AtomicU32,
    vistos_udp: std::sync::Mutex<HashSet<(u32, IpAddr, u16)>>,
}

pub struct Sessao {
    controle: u64,
    consumo: u64,
    parar: Arc<AtomicBool>,
    threads: Vec<std::thread::JoinHandle<()>>,
    contexto: *mut Contexto,
}

unsafe impl Send for Sessao {}

fn propriedades() -> Vec<u64> {
    // EVENT_TRACE_PROPERTIES seguido do espaço para o nome da sessão.
    let tamanho = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() + 2 * 260 * 2;
    let mut buffer = vec![0u64; tamanho / 8 + 1];
    let p = buffer.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES;
    unsafe {
        (*p).Wnode.BufferSize = (buffer.len() * 8) as u32;
        (*p).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        (*p).Wnode.ClientContext = 1;                    // relógio de alta resolução
        (*p).LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        (*p).BufferSize = 64;                            // KB por buffer
        (*p).MinimumBuffers = 4;
        (*p).MaximumBuffers = 32;
        (*p).FlushTimer = 1;
        (*p).LoggerNameOffset = std::mem::size_of::<EVENT_TRACE_PROPERTIES>() as u32;
    }
    buffer
}

/// Encerra uma sessão que tenha sobrado de uma execução anterior (agente morto à força).
pub fn parar_sessao_orfa() {
    let mut p = propriedades();
    unsafe {
        ControlTraceW(CONTROLTRACE_HANDLE { Value: 0 }, w(NOME_DA_SESSAO).as_ptr(),
                      p.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES, EVENT_TRACE_CONTROL_STOP);
    }
}

unsafe fn habilitar(controle: u64, provedor: &GUID, palavras: u64, ids: &[u16]) -> u32 {
    let mut filtro = FiltroDeIds { incluir: 1, reservado: 0, quantos: ids.len() as u16, ids: [0; 8] };
    filtro.ids[..ids.len()].copy_from_slice(ids);
    let mut descritor = EVENT_FILTER_DESCRIPTOR { Ptr: &filtro as *const _ as u64, Size: 4 + 2 * ids.len() as u32, Type: FILTRO_POR_ID };
    let mut parametros: ENABLE_TRACE_PARAMETERS = std::mem::zeroed();
    parametros.Version = 2;
    parametros.EnableFilterDesc = &mut descritor;
    parametros.FilterDescCount = 1;
    let resultado = EnableTraceEx2(CONTROLTRACE_HANDLE { Value: controle }, provedor, 1, 4, palavras, 0, 0, &parametros);
    if resultado == 0 {
        return 0;
    }
    // Windows antigo sem filtro por identificador: habilita sem filtro (o agente filtra depois).
    EnableTraceEx2(CONTROLTRACE_HANDLE { Value: controle }, provedor, 1, 4, palavras, 0, 0, std::ptr::null())
}

fn texto_em(dados: &[u8], inicio: usize) -> (String, usize) {
    let mut unidades = Vec::new();
    let mut i = inicio;
    while i + 1 < dados.len() {
        let c = u16::from_le_bytes([dados[i], dados[i + 1]]);
        i += 2;
        if c == 0 {
            break;
        }
        unidades.push(c);
    }
    (String::from_utf16_lossy(&unidades), i)
}

fn u32_em(dados: &[u8], inicio: usize) -> Option<u32> {
    Some(u32::from_le_bytes(dados.get(inicio..inicio + 4)?.try_into().ok()?))
}

unsafe fn propriedade(registro: *mut EVENT_RECORD, nome: &str) -> Option<Vec<u8>> {
    let nome = w(nome);
    let descritor = PROPERTY_DATA_DESCRIPTOR { PropertyName: nome.as_ptr() as u64, ArrayIndex: u32::MAX, Reserved: 0 };
    let mut tamanho = 0u32;
    if TdhGetPropertySize(registro, 0, std::ptr::null(), 1, &descritor, &mut tamanho) != 0 || tamanho == 0 || tamanho > 65536 {
        return None;
    }
    let mut buffer = vec![0u8; tamanho as usize];
    (TdhGetProperty(registro, 0, std::ptr::null(), 1, &descritor, tamanho, buffer.as_mut_ptr()) == 0).then_some(buffer)
}

/// Endereços dentro de uma resposta de DNS do provedor ("type: 5 x.cdn.net;::ffff:1.2.3.4;...").
pub fn enderecos_da_resposta(texto: &str) -> Vec<IpAddr> {
    texto.split(';').filter_map(|parte| {
        let parte = parte.trim();
        match parte.parse::<IpAddr>().ok()? {
            IpAddr::V6(v6) => Some(v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(IpAddr::V6(v6))),
            v4 => Some(v4),
        }
    }).collect()
}

unsafe extern "system" fn ao_evento(registro: *mut EVENT_RECORD) {
    let r = &*registro;
    let contexto = &*(r.UserContext as *const Contexto);
    let id = r.EventHeader.EventDescriptor.Id;
    let provedor = r.EventHeader.ProviderId;
    let dados: &[u8] = if r.UserData.is_null() { &[] } else {
        std::slice::from_raw_parts(r.UserData as *const u8, r.UserDataLength as usize)
    };
    let igual = |a: &GUID, b: &GUID| a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4;
    if igual(&provedor, &KERNEL_NETWORK) {
        let (v6, udp) = match id {
            TCP_V4 => (false, false),
            TCP_V6 => (true, false),
            UDP_V4 => (false, true),
            UDP_V6 => (true, true),
            _ => return,
        };
        let Some(pid) = u32_em(dados, 0) else { return };
        let (ip, fim) = if v6 {
            let Some(bytes) = dados.get(8..24) else { return };
            (IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(bytes).unwrap())), 40)
        } else {
            let Some(bytes) = dados.get(8..12) else { return };
            (IpAddr::V4(Ipv4Addr::new(bytes[0], bytes[1], bytes[2], bytes[3])), 16)
        };
        let Some(porta) = dados.get(fim..fim + 2) else { return };
        let porta = u16::from_be_bytes([porta[0], porta[1]]);
        if udp {
            contexto.udp_no_segundo.fetch_add(1, Ordering::Relaxed);
            // UDP: só interessa HTTP/3 (443), DNS direto (53) e DNS cifrado (853), uma vez por destino.
            if !matches!(porta, 443 | 53 | 853) {
                return;
            }
            let mut vistos = contexto.vistos_udp.lock().unwrap();
            if vistos.len() > 4096 {
                vistos.clear();
            }
            if !vistos.insert((pid, ip, porta)) {
                return;
            }
        }
        let _ = contexto.saida.send(Evento::Conexao { pid, ip, porta, udp });
    } else if igual(&provedor, &DNS_CLIENT) {
        let pid = r.EventHeader.ProcessId;
        let (nome, depois) = texto_em(dados, 0);
        if nome.is_empty() {
            return;
        }
        match id {
            3006 => { let _ = contexto.saida.send(Evento::Consulta { pid, nome }); }
            3008 => {
                // nome, tipo (u32), opções (u64), situação (u32), resultados (texto)
                let (resultados, _) = texto_em(dados, depois + 16);
                let enderecos = enderecos_da_resposta(&resultados);
                let _ = contexto.saida.send(Evento::Consulta { pid, nome: nome.clone() });
                if !enderecos.is_empty() {
                    let _ = contexto.saida.send(Evento::Resposta { nome, enderecos });
                }
            }
            _ => {}
        }
    } else if igual(&provedor, &KERNEL_PROCESS) {
        let Some(pid) = u32_em(dados, 0) else { return };
        match id {
            1 => {
                let pai = propriedade(registro, "ParentProcessID").and_then(|b| u32_em(&b, 0)).unwrap_or(r.EventHeader.ProcessId);
                let imagem = propriedade(registro, "ImageName").map(|b| texto_em(&b, 0).0).unwrap_or_default();
                let _ = contexto.saida.send(Evento::ProcessoIniciou { pid, pai, imagem });
            }
            2 => { let _ = contexto.saida.send(Evento::ProcessoTerminou { pid }); }
            _ => {}
        }
    }
}

impl Sessao {
    /// Abre a sessão e começa a entregar eventos em `saida`.
    pub fn iniciar(saida: Sender<Evento>) -> Result<Sessao, String> {
        unsafe {
            let nome = w(NOME_DA_SESSAO);
            let mut controle = CONTROLTRACE_HANDLE { Value: 0 };
            let mut p = propriedades();
            let mut resultado = StartTraceW(&mut controle, nome.as_ptr(), p.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES);
            if resultado == 183 {                        // já existe: sobrou de uma execução anterior
                parar_sessao_orfa();
                p = propriedades();
                resultado = StartTraceW(&mut controle, nome.as_ptr(), p.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES);
            }
            if resultado != 0 {
                return Err(format!("StartTrace falhou (erro {resultado})"));
            }
            let controle = controle.Value;
            let mut erros = Vec::new();
            for (rotulo, r) in [
                ("processos", habilitar(controle, &KERNEL_PROCESS, 0x10, &[1, 2])),
                ("DNS", habilitar(controle, &DNS_CLIENT, 0, &[3006, 3008])),
                ("rede", habilitar(controle, &KERNEL_NETWORK, 0x30, &[TCP_V4, TCP_V6, UDP_V4, UDP_V6])),
            ] {
                if r != 0 {
                    erros.push(format!("{rotulo}: erro {r}"));
                }
            }
            if erros.len() == 3 {
                parar_sessao_orfa();
                return Err(format!("nenhum provedor ETW pôde ser habilitado ({})", erros.join(", ")));
            }
            let contexto = Box::into_raw(Box::new(Contexto { saida, udp_no_segundo: AtomicU32::new(0),
                                                             vistos_udp: std::sync::Mutex::new(HashSet::new()) }));
            let mut registro: EVENT_TRACE_LOGFILEW = std::mem::zeroed();
            registro.LoggerName = nome.as_ptr() as *mut u16;
            registro.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            registro.Anonymous2.EventRecordCallback = Some(ao_evento);
            registro.Context = contexto as *mut c_void;
            let consumo = OpenTraceW(&mut registro);
            if consumo.Value == u64::MAX || consumo.Value == 0xFFFF_FFFF {
                parar_sessao_orfa();
                drop(Box::from_raw(contexto));
                return Err(format!("OpenTrace falhou (erro {})", super::util::ultimo_erro()));
            }
            let consumo = consumo.Value;
            let parar = Arc::new(AtomicBool::new(false));
            let mut threads = Vec::new();
            // Quem consome: bloqueia em ProcessTrace até a sessão ser encerrada.
            threads.push(std::thread::Builder::new().name("etw".into()).spawn(move || {
                let alca = PROCESSTRACE_HANDLE { Value: consumo };
                ProcessTrace(&alca, 1, std::ptr::null(), std::ptr::null());
            }).map_err(|e| e.to_string())?);
            // Quem apressa: pede a descarga dos buffers 4 vezes por segundo (sem isso o Windows
            // segura os eventos por até 1 s) e protege contra enxurrada de UDP.
            let parar_apressador = parar.clone();
            let contexto_usize = contexto as usize;
            threads.push(std::thread::Builder::new().name("etw-descarga".into()).spawn(move || {
                let contexto = &*(contexto_usize as *const Contexto);
                let mut janela = Instant::now();
                let udp_desligado_ate = AtomicU64::new(0);
                let inicio = Instant::now();
                while !parar_apressador.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(250));
                    let mut p = propriedades();
                    ControlTraceW(CONTROLTRACE_HANDLE { Value: controle }, std::ptr::null(),
                                  p.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES, EVENT_TRACE_CONTROL_FLUSH);
                    if janela.elapsed() >= Duration::from_secs(1) {
                        janela = Instant::now();
                        let udp = contexto.udp_no_segundo.swap(0, Ordering::Relaxed);
                        let agora = inicio.elapsed().as_secs();
                        let desligado = udp_desligado_ate.load(Ordering::Relaxed);
                        if desligado == 0 && udp > TETO_UDP_POR_SEGUNDO {
                            habilitar(controle, &KERNEL_NETWORK, 0x30, &[TCP_V4, TCP_V6]);
                            udp_desligado_ate.store(agora + 60, Ordering::Relaxed);
                        } else if desligado != 0 && agora >= desligado {
                            habilitar(controle, &KERNEL_NETWORK, 0x30, &[TCP_V4, TCP_V6, UDP_V4, UDP_V6]);
                            udp_desligado_ate.store(0, Ordering::Relaxed);
                        }
                    }
                }
            }).map_err(|e| e.to_string())?);
            Ok(Sessao { controle, consumo, parar, threads, contexto })
        }
    }

    pub fn parar(mut self) {
        self.parar.store(true, Ordering::Release);
        unsafe {
            let mut p = propriedades();
            ControlTraceW(CONTROLTRACE_HANDLE { Value: self.controle }, std::ptr::null(),
                          p.as_mut_ptr() as *mut EVENT_TRACE_PROPERTIES, EVENT_TRACE_CONTROL_STOP);
            CloseTrace(PROCESSTRACE_HANDLE { Value: self.consumo });
        }
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
        unsafe { drop(Box::from_raw(self.contexto)) };
    }
}
