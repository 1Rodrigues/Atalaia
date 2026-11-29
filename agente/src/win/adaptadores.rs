//! Placas de rede e sessões de usuário, como o Windows as enxerga.

use super::util::{de_ponteiro, Alca};
use std::ffi::c_void;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use windows_sys::Win32::NetworkManagement::IpHelper::{GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH};
use windows_sys::Win32::Networking::WinSock::{SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6};
use windows_sys::Win32::System::RemoteDesktop::{WTSEnumerateSessionsW, WTSFreeMemory, WTSQuerySessionInformationW,
    WTSClientProtocolType, WTSUserName, WTSGetActiveConsoleSessionId, WTS_SESSION_INFOW, WTSSessionInfo, WTSINFOW};

const GAA_FLAG_INCLUDE_GATEWAYS: u32 = 0x80;
const GAA_FLAG_SKIP_ANYCAST: u32 = 0x2;
const GAA_FLAG_SKIP_MULTICAST: u32 = 0x4;
const GAA_FLAG_SKIP_DNS_SERVER: u32 = 0x8;
pub const TIPO_LOOPBACK: u32 = 24;

#[derive(Debug, Clone, PartialEq)]
pub struct Adaptador {
    pub id: String,
    pub nome: String,
    pub descricao: String,
    pub tipo: u32,
    pub ativo: bool,
    pub ipv4: Vec<(Ipv4Addr, u8)>,
    pub gateways: Vec<IpAddr>,
    pub sufixo_dns: String,
}

unsafe fn endereco(sockaddr: *const SOCKADDR) -> Option<IpAddr> {
    if sockaddr.is_null() {
        return None;
    }
    match (*sockaddr).sa_family {
        2 => {
            let v4 = &*(sockaddr as *const SOCKADDR_IN);
            Some(IpAddr::V4(Ipv4Addr::from(v4.sin_addr.S_un.S_addr.to_ne_bytes())))
        }
        23 => {
            let v6 = &*(sockaddr as *const SOCKADDR_IN6);
            Some(IpAddr::V6(Ipv6Addr::from(v6.sin6_addr.u.Byte)))
        }
        _ => None,
    }
}

/// Todas as placas de rede (menos a de loopback).
pub fn adaptadores() -> Vec<Adaptador> {
    let mut saida = Vec::new();
    let mut tamanho = 32 * 1024u32;
    let mut buffer: Vec<u64> = Vec::new();
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    for _ in 0..3 {
        buffer.resize(tamanho as usize / 8 + 1, 0);
        let resultado = unsafe {
            GetAdaptersAddresses(0, flags, std::ptr::null(), buffer.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH, &mut tamanho)
        };
        if resultado == 0 {
            break;
        }
        if resultado != 111 {                          // 111 = buffer pequeno: tenta de novo
            return saida;
        }
    }
    unsafe {
        let mut atual = buffer.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !atual.is_null() {
            let a = &*atual;
            atual = a.Next;
            if a.IfType == TIPO_LOOPBACK {
                continue;
            }
            let mut adaptador = Adaptador {
                id: std::ffi::CStr::from_ptr(a.AdapterName as *const std::ffi::c_char).to_string_lossy().into_owned(),
                nome: de_ponteiro(a.FriendlyName), descricao: de_ponteiro(a.Description), tipo: a.IfType,
                ativo: a.OperStatus == 1, ipv4: Vec::new(), gateways: Vec::new(), sufixo_dns: de_ponteiro(a.DnsSuffix),
            };
            let mut unicast = a.FirstUnicastAddress;
            while !unicast.is_null() {
                if let Some(IpAddr::V4(ip)) = endereco((*unicast).Address.lpSockaddr) {
                    adaptador.ipv4.push((ip, (*unicast).OnLinkPrefixLength));
                }
                unicast = (*unicast).Next;
            }
            let mut gateway = a.FirstGatewayAddress;
            while !gateway.is_null() {
                if let Some(ip) = endereco((*gateway).Address.lpSockaddr) {
                    adaptador.gateways.push(ip);
                }
                gateway = (*gateway).Next;
            }
            saida.push(adaptador);
        }
    }
    saida
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sessao {
    pub id: u32,
    /// 0 = ativa, 1 = conectada, 4 = desconectada (constantes do WTS).
    pub estado: i32,
    pub usuario: String,
    pub remota: bool,
    pub console: bool,
}

unsafe fn consulta_texto(sessao: u32, classe: i32) -> String {
    let mut ponteiro: *mut u16 = std::ptr::null_mut();
    let mut bytes = 0u32;
    if WTSQuerySessionInformationW(std::ptr::null_mut(), sessao, classe, &mut ponteiro, &mut bytes) == 0 || ponteiro.is_null() {
        return String::new();
    }
    let texto = de_ponteiro(ponteiro);
    WTSFreeMemory(ponteiro as *mut c_void);
    texto
}

/// Quando o usuário da sessão do console entrou no Windows (FILETIME), para saber se houve
/// logoff/login entre dois momentos. `None` sem ninguém no console.
pub fn logon_do_console() -> Option<i64> {
    unsafe {
        let sessao = WTSGetActiveConsoleSessionId();
        let mut ponteiro: *mut u16 = std::ptr::null_mut();
        let mut bytes = 0u32;
        if WTSQuerySessionInformationW(std::ptr::null_mut(), sessao, WTSSessionInfo, &mut ponteiro, &mut bytes) == 0
            || ponteiro.is_null() || (bytes as usize) < std::mem::size_of::<WTSINFOW>() {
            return None;
        }
        let info = std::ptr::read_unaligned(ponteiro as *const WTSINFOW);
        WTSFreeMemory(ponteiro as *mut c_void);
        (info.LogonTime != 0).then_some(info.LogonTime)
    }
}

/// Sessões de usuário abertas na máquina (com alguém logado).
pub fn sessoes() -> Vec<Sessao> {
    let mut saida = Vec::new();
    unsafe {
        let mut lista: *mut WTS_SESSION_INFOW = std::ptr::null_mut();
        let mut quantas = 0u32;
        if WTSEnumerateSessionsW(std::ptr::null_mut(), 0, 1, &mut lista, &mut quantas) == 0 || lista.is_null() {
            return saida;
        }
        let console = WTSGetActiveConsoleSessionId();
        for item in std::slice::from_raw_parts(lista, quantas as usize) {
            let usuario = consulta_texto(item.SessionId, WTSUserName);
            if usuario.is_empty() {
                continue;
            }
            let mut ponteiro: *mut u16 = std::ptr::null_mut();
            let mut bytes = 0u32;
            let mut protocolo = 0u16;
            if WTSQuerySessionInformationW(std::ptr::null_mut(), item.SessionId, WTSClientProtocolType, &mut ponteiro, &mut bytes) != 0
                && !ponteiro.is_null() {
                protocolo = *ponteiro;
                WTSFreeMemory(ponteiro as *mut c_void);
            }
            saida.push(Sessao { id: item.SessionId, estado: item.State, usuario, remota: protocolo == 2,
                                console: item.SessionId == console });
        }
        WTSFreeMemory(lista as *mut c_void);
    }
    saida
}

/// Quem está sentado na máquina: o usuário da sessão ativa (de preferência, a do console).
pub fn usuario_ativo() -> Option<String> {
    let sessoes = sessoes();
    sessoes.iter().find(|s| s.console && s.estado == 0)
        .or_else(|| sessoes.iter().find(|s| s.estado == 0))
        .or_else(|| sessoes.first()).map(|s| s.usuario.clone())
}

#[allow(dead_code)]
fn _mantem_alca(_: Alca) {}
