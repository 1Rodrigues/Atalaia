//! Processos no Linux pelos eventos do kernel ("proc connector", netlink), o equivalente do ETW
//! `Kernel-Process` do Windows: o kernel avisa cada programa que começa (exec), na hora, e o
//! agente fica parado entre um aviso e outro. Não precisa de driver nem de módulo.
//!
//! Só o root assina esses avisos. Sem eles (agente de desenvolvimento, kernel sem o recurso), o
//! detector volta à varredura do `/proc` a cada meio segundo.

use super::{encerrar_processo, ler_processo, pids};
use crate::detectores::processos::{Avaliador, InfoProcesso};
use crate::detectores::{extensoes, Contexto};
use crate::politica::Politica;
use crate::protocolo::INFO;
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

const NETLINK_CONNECTOR: i32 = 11;
const CN_IDX_PROC: u32 = 1;
const CN_VAL_PROC: u32 = 1;
const PROC_CN_MCAST_LISTEN: u32 = 1;
const PROC_EVENT_EXEC: u32 = 0x0000_0002;
const NLMSG_DONE: u16 = 3;
/// nlmsghdr (16) + cn_msg (20)
const CABECALHOS: usize = 36;

/// Assinatura dos avisos do kernel. Fecha o socket ao sair.
struct Conector(i32);

impl Drop for Conector {
    fn drop(&mut self) {
        unsafe { libc::close(self.0) };
    }
}

impl Conector {
    fn abrir() -> Result<Conector, String> {
        unsafe {
            let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, NETLINK_CONNECTOR);
            if fd < 0 {
                return Err(format!("netlink: {}", std::io::Error::last_os_error()));
            }
            let conector = Conector(fd);
            let mut endereco: libc::sockaddr_nl = std::mem::zeroed();
            endereco.nl_family = libc::AF_NETLINK as u16;
            endereco.nl_pid = 0;                         // o kernel escolhe
            endereco.nl_groups = CN_IDX_PROC;
            if libc::bind(fd, &endereco as *const _ as *const libc::sockaddr, std::mem::size_of::<libc::sockaddr_nl>() as u32) != 0 {
                return Err(format!("netlink (bind): {}", std::io::Error::last_os_error()));
            }
            // Meio segundo sem aviso: volta para conferir se a avaliação acabou.
            let espera = libc::timeval { tv_sec: 0, tv_usec: 500_000 };
            libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_RCVTIMEO, &espera as *const _ as *const libc::c_void,
                             std::mem::size_of::<libc::timeval>() as u32);
            // Pedido de assinatura: nlmsghdr + cn_msg + PROC_CN_MCAST_LISTEN.
            let mut pedido = Vec::with_capacity(CABECALHOS + 4);
            pedido.extend_from_slice(&((CABECALHOS + 4) as u32).to_ne_bytes());
            pedido.extend_from_slice(&NLMSG_DONE.to_ne_bytes());
            pedido.extend_from_slice(&0u16.to_ne_bytes());
            pedido.extend_from_slice(&0u32.to_ne_bytes());
            pedido.extend_from_slice(&0u32.to_ne_bytes());
            pedido.extend_from_slice(&CN_IDX_PROC.to_ne_bytes());
            pedido.extend_from_slice(&CN_VAL_PROC.to_ne_bytes());
            pedido.extend_from_slice(&0u32.to_ne_bytes());      // seq
            pedido.extend_from_slice(&0u32.to_ne_bytes());      // ack
            pedido.extend_from_slice(&4u16.to_ne_bytes());      // len
            pedido.extend_from_slice(&0u16.to_ne_bytes());      // flags
            pedido.extend_from_slice(&PROC_CN_MCAST_LISTEN.to_ne_bytes());
            if libc::send(fd, pedido.as_ptr() as *const libc::c_void, pedido.len(), 0) < 0 {
                return Err(format!("netlink (assinatura): {}", std::io::Error::last_os_error()));
            }
            Ok(conector)
        }
    }

    /// Pids que acabaram de trocar de programa (exec). Vazio quando o meio segundo passa sem nada.
    fn proximos(&self, buffer: &mut [u8]) -> Result<Vec<u32>, String> {
        let lidos = unsafe { libc::recv(self.0, buffer.as_mut_ptr() as *mut libc::c_void, buffer.len(), 0) };
        if lidos < 0 {
            let erro = std::io::Error::last_os_error();
            return match erro.raw_os_error() {
                Some(libc::EAGAIN) | Some(libc::EINTR) => Ok(Vec::new()),
                // Fila cheia (rajada de processos): perdeu avisos, mas segue; a varredura cobre.
                Some(libc::ENOBUFS) => Ok(Vec::new()),
                _ => Err(erro.to_string()),
            };
        }
        Ok(execs(&buffer[..lidos as usize]))
    }
}

/// Lê as mensagens do kernel e devolve o pid de cada exec.
fn execs(dados: &[u8]) -> Vec<u32> {
    let u32_em = |i: usize| dados.get(i..i + 4).map(|b| u32::from_ne_bytes(b.try_into().unwrap()));
    let mut saida = Vec::new();
    let mut inicio = 0;
    while inicio + CABECALHOS + 16 <= dados.len() {
        let tamanho = u32_em(inicio).unwrap_or(0) as usize;
        // proc_event: what, cpu, timestamp (8), e os dados: pid, tgid.
        let evento = inicio + CABECALHOS;
        if u32_em(evento) == Some(PROC_EVENT_EXEC) {
            if let Some(tgid) = u32_em(evento + 20) {
                saida.push(tgid);
            }
        }
        if tamanho < 16 {
            break;
        }
        inicio += (tamanho + 3) & !3;                    // NLMSG_ALIGN
    }
    saida
}

struct Vigia {
    avaliador: Avaliador,
    contexto: Contexto,
}

impl Vigia {
    fn conferir(&self, p: &mut InfoProcesso, politica: &Politica, no_inicio: bool) {
        p.nome_do_pai = ler_processo(p.pai).map(|pai| pai.nome);
        let pegou = self.avaliador.avaliar(p, politica, &self.contexto, no_inicio);
        // "Bloqueio ativo", como no Windows: programa da lista aberto durante a prova.
        if pegou && politica.encerrar_processos && !p.de_sistema && !no_inicio && encerrar_processo(p.pid) {
            self.contexto.emissor.emitir("processo_encerrado", INFO,
                &format!("Programa não autorizado encerrado pelo agente: {}", p.nome),
                json!({"programa": p.nome, "pid": p.pid, "motivo": "politica"}));
        }
        for pasta in Avaliador::pastas_de_extensoes(p) {
            extensoes::registrar_pasta(pasta, extensoes::Origem::Editor);
        }
    }
}

pub fn rodar(contexto: Contexto) {
    let vigia = Vigia { avaliador: Avaliador { emissor: contexto.emissor.clone() }, contexto: contexto.clone() };
    // Primeiro, o que já estava aberto quando a avaliação começou.
    let politica = contexto.politica();
    let mut vistos: HashMap<u32, Option<PathBuf>> = HashMap::new();
    for pid in pids() {
        if let Some(mut p) = ler_processo(pid) {
            vigia.conferir(&mut p, &politica, true);
        }
        vistos.insert(pid, fs::read_link(format!("/proc/{pid}/exe")).ok());
    }
    match Conector::abrir() {
        Ok(conector) => {
            crate::estado::registrar("processos: avisos do kernel (proc connector)");
            let mut buffer = vec![0u8; 64 * 1024];
            while !contexto.parando() {
                match conector.proximos(&mut buffer) {
                    Ok(pids) => {
                        let politica = contexto.politica();
                        for pid in pids {
                            if let Some(mut p) = ler_processo(pid) {
                                vigia.conferir(&mut p, &politica, false);
                            }
                        }
                    }
                    Err(erro) => {
                        crate::estado::registrar(&format!("processos: avisos do kernel caíram ({erro}); volta a varredura"));
                        break;
                    }
                }
            }
            if contexto.parando() {
                return;
            }
        }
        Err(erro) => crate::estado::registrar(&format!("processos: sem avisos do kernel ({erro}); varredura do /proc")),
    }
    varrer(&vigia, &contexto, vistos);
}

/// Plano B: varre o `/proc` a cada meio segundo. Um processo troca de programa sem trocar de pid
/// (exec), então o executável é conferido a cada passada.
fn varrer(vigia: &Vigia, contexto: &Contexto, mut vistos: HashMap<u32, Option<PathBuf>>) {
    loop {
        if !contexto.dormir(Duration::from_millis(500)) {
            break;
        }
        let politica = contexto.politica();
        let mut atuais = HashMap::new();
        for pid in pids() {
            let exe = fs::read_link(format!("/proc/{pid}/exe")).ok();
            // Processo morrendo perde o executável: não é um programa novo.
            let morrendo = exe.is_none() && vistos.contains_key(&pid);
            if vistos.get(&pid) != Some(&exe) && !morrendo {
                if let Some(mut p) = ler_processo(pid) {
                    vigia.conferir(&mut p, &politica, false);
                }
            }
            atuais.insert(pid, exe);
        }
        vistos = atuais;
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn mensagem(what: u32, pid: u32) -> Vec<u8> {
        let mut m = Vec::new();
        m.extend_from_slice(&((CABECALHOS + 24) as u32).to_ne_bytes());
        m.extend_from_slice(&[0u8; 12]);
        m.extend_from_slice(&[0u8; 16]);
        m.extend_from_slice(&24u16.to_ne_bytes());
        m.extend_from_slice(&0u16.to_ne_bytes());
        m.extend_from_slice(&what.to_ne_bytes());
        m.extend_from_slice(&0u32.to_ne_bytes());
        m.extend_from_slice(&0u64.to_ne_bytes());
        m.extend_from_slice(&pid.to_ne_bytes());
        m.extend_from_slice(&pid.to_ne_bytes());
        m
    }

    /// Só como root: `sudo target/debug/deps/atalaia_agente-* --ignored kernel_avisa`.
    #[test]
    #[ignore]
    fn kernel_avisa_o_exec() {
        let conector = Conector::abrir().expect("rode como root");
        let filho = std::process::Command::new("/bin/sleep").arg("0.3").spawn().unwrap();
        let mut buffer = vec![0u8; 64 * 1024];
        let mut achou = false;
        for _ in 0..20 {
            if conector.proximos(&mut buffer).unwrap().contains(&filho.id()) {
                achou = true;
                break;
            }
        }
        assert!(achou, "o exec do sleep não chegou");
    }

    #[test]
    fn so_o_exec_interessa() {
        let mut dados = mensagem(PROC_EVENT_EXEC, 4242);
        dados.extend(mensagem(1, 77));                   // fork: o programa ainda é o do pai
        dados.extend(mensagem(PROC_EVENT_EXEC, 4343));
        assert_eq!(execs(&dados), vec![4242, 4343]);
    }
}
