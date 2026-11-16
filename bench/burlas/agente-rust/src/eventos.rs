// Versão "eficiente": em vez de varrer em laço, o agente dorme até o sistema avisar.
//
//   processo novo    conector de processos do kernel (netlink CN_PROC): avisa cada exec
//   pasta nova       inotify nas pastas de extensões
//   interface nova   netlink de rotas (RTMGRP_LINK)
//   pendrive         poll() em /proc/self/mounts (o kernel acorda quando a tabela muda)
//   outro processo   pidfd: o vigia dorme até o agente morrer (ou 1 s para o batimento)
//   rede             filtro BPF no próprio kernel: só chegam DNS, HTTP/3 e o início do HTTPS
//
// No Windows os equivalentes são: ETW de processos, ReadDirectoryChangesW,
// NotifyIpInterfaceChange, RegisterDeviceNotification e WaitForSingleObject.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::io::AsRawFd;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use crate::{ev, Evento};

pub fn esperar_fd(fd: i32, eventos: i16, timeout_ms: i32) -> i16 {
    let mut p = libc::pollfd { fd, events: eventos, revents: 0 };
    let r = unsafe { libc::poll(&mut p, 1, timeout_ms) };
    if r > 0 { p.revents } else { 0 }
}

// ------------------------------------------------------------ processos (CN_PROC)

pub fn abrir_conector() -> i32 {
    unsafe {
        let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 11 /* NETLINK_CONNECTOR */);
        if fd < 0 {
            return -1;
        }
        let tam: i32 = 1 << 20;
        libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_RCVBUFFORCE, &tam as *const _ as *const libc::c_void, 4);
        let mut sa: libc::sockaddr_nl = std::mem::zeroed();
        sa.nl_family = libc::AF_NETLINK as u16;
        sa.nl_groups = 1; // CN_IDX_PROC
        if libc::bind(fd, &sa as *const _ as *const libc::sockaddr, std::mem::size_of::<libc::sockaddr_nl>() as u32) < 0 {
            libc::close(fd);
            return -1;
        }
        // nlmsghdr (16) + cn_msg (20) + op (4): PROC_CN_MCAST_LISTEN
        let mut m = [0u8; 40];
        m[0..4].copy_from_slice(&40u32.to_ne_bytes());
        m[4..6].copy_from_slice(&3u16.to_ne_bytes()); // NLMSG_DONE
        m[16..20].copy_from_slice(&1u32.to_ne_bytes()); // idx = CN_IDX_PROC
        m[20..24].copy_from_slice(&1u32.to_ne_bytes()); // val = CN_VAL_PROC
        m[32..34].copy_from_slice(&4u16.to_ne_bytes()); // len
        m[36..40].copy_from_slice(&1u32.to_ne_bytes()); // PROC_CN_MCAST_LISTEN
        if libc::send(fd, m.as_ptr() as *const libc::c_void, 40, 0) < 0 {
            libc::close(fd);
            return -1;
        }
        fd
    }
}

/// Lê o que chegou do conector e devolve os PIDs (tgid) que trocaram de programa ou de nome.
pub fn ler_conector(fd: i32, buf: &mut [u8]) -> Vec<i32> {
    let n = unsafe { libc::recv(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len(), libc::MSG_DONTWAIT) };
    let mut out = Vec::new();
    if n <= 0 {
        return out;
    }
    let n = n as usize;
    let mut i = 0;
    while i + 16 <= n {
        let len = u32::from_ne_bytes(buf[i..i + 4].try_into().unwrap()) as usize;
        if len < 16 || i + len > n {
            break;
        }
        let ev_off = i + 16 + 20;
        if ev_off + 24 <= i + len {
            let what = u32::from_ne_bytes(buf[ev_off..ev_off + 4].try_into().unwrap());
            if what == 0x2 || what == 0x200 {
                // PROC_EVENT_EXEC ou PROC_EVENT_COMM: data começa em +16 (pid, tgid)
                let tgid = i32::from_ne_bytes(buf[ev_off + 20..ev_off + 24].try_into().unwrap());
                out.push(tgid);
            }
        }
        i += (len + 3) & !3;
    }
    out
}

// ------------------------------------------------------------ extensões (inotify)

/// fd do inotify das extensões: outra thread (a de processos) acrescenta a pasta de um editor
/// fora do padrão assim que o descobre, e o aviso chega na hora em que a extensão é instalada.
pub static INOTIFY: AtomicI32 = AtomicI32::new(-1);

pub fn vigiar_pasta_extra(d: &str) -> bool {
    let fd = INOTIFY.load(Ordering::Relaxed);
    if fd < 0 {
        return false;
    }
    let c = match std::ffi::CString::new(d) { Ok(c) => c, Err(_) => return false };
    unsafe { libc::inotify_add_watch(fd, c.as_ptr(), libc::IN_CREATE | libc::IN_MOVED_TO) >= 0 }
}

pub fn extensoes(dirs: Vec<String>, lista: HashSet<String>, tx: Sender<Evento>, id_extensao: fn(&str) -> String) {
    let ler = |d: &str| -> HashSet<String> {
        fs::read_dir(d).map(|r| r.flatten().filter_map(|e| e.file_name().to_str().map(String::from)).collect()).unwrap_or_default()
    };
    for d in &dirs {
        for n in ler(d) {
            let id = id_extensao(&n);
            if lista.contains(&id) {
                let _ = tx.send(ev("extensao_ia", &id, &format!("já instalada em {}", d)));
            }
        }
    }
    let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC) };
    if fd < 0 {
        return;
    }
    INOTIFY.store(fd, Ordering::Relaxed);
    let mut vigiadas: HashMap<i32, String> = HashMap::new();
    let mut faltando: Vec<String> = Vec::new();
    let vigiar = |d: &str, vig: &mut HashMap<i32, String>| -> bool {
        let c = std::ffi::CString::new(d).unwrap();
        let wd = unsafe { libc::inotify_add_watch(fd, c.as_ptr(), libc::IN_CREATE | libc::IN_MOVED_TO) };
        if wd >= 0 {
            vig.insert(wd, d.to_string());
            true
        } else {
            false
        }
    };
    for d in &dirs {
        if !vigiar(d, &mut vigiadas) {
            faltando.push(d.clone());
        }
    }
    let mut buf = vec![0u8; 16384];
    loop {
        let r = esperar_fd(fd, libc::POLLIN, if faltando.is_empty() { -1 } else { 5000 });
        if r & libc::POLLIN != 0 {
            let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len()) };
            let mut i = 0usize;
            while n > 0 && i + 16 <= n as usize {
                let wd = i32::from_ne_bytes(buf[i..i + 4].try_into().unwrap());
                let len = u32::from_ne_bytes(buf[i + 12..i + 16].try_into().unwrap()) as usize;
                let nome = String::from_utf8_lossy(&buf[i + 16..i + 16 + len]).trim_end_matches('\0').to_string();
                let id = id_extensao(&nome);
                if lista.contains(&id) {
                    let d = vigiadas.get(&wd).cloned().unwrap_or_else(|| "pasta fora do padrão de um editor".into());
                    let _ = tx.send(ev("extensao_ia", &id, &format!("instalada agora em {}", d)));
                }
                i += 16 + len;
            }
        }
        if !faltando.is_empty() {
            faltando.retain(|d| !vigiar(d, &mut vigiadas));
        }
    }
}

// ------------------------------------------------------------ interfaces (netlink de rotas)

pub fn interfaces(tx: Sender<Evento>, listar: fn() -> HashSet<String>, classificar: fn(&str) -> (&'static str, &'static str)) {
    let mut ifs = listar();
    let fd = unsafe {
        let fd = libc::socket(libc::AF_NETLINK, libc::SOCK_RAW | libc::SOCK_CLOEXEC, libc::NETLINK_ROUTE);
        let mut sa: libc::sockaddr_nl = std::mem::zeroed();
        sa.nl_family = libc::AF_NETLINK as u16;
        sa.nl_groups = 1; // RTMGRP_LINK
        libc::bind(fd, &sa as *const _ as *const libc::sockaddr, std::mem::size_of::<libc::sockaddr_nl>() as u32);
        fd
    };
    let mut buf = vec![0u8; 16384];
    loop {
        let n = unsafe { libc::recv(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len(), 0) };
        if n < 0 {
            std::thread::sleep(Duration::from_secs(1));
        }
        let agora = listar();
        for i in agora.difference(&ifs) {
            let (t, d) = classificar(i);
            let _ = tx.send(ev(t, i, d));
        }
        ifs = agora;
    }
}

// ------------------------------------------------------------ pendrive (poll em /proc/self/mounts)

pub fn montagens(tx: Sender<Evento>, listar: fn() -> HashSet<String>) {
    let mut f = match fs::File::open("/proc/self/mounts") {
        Ok(f) => f,
        Err(_) => return,
    };
    let mut lixo = String::new();
    let _ = f.read_to_string(&mut lixo);
    let mut mts = listar();
    loop {
        let r = esperar_fd(f.as_raw_fd(), libc::POLLPRI, -1);
        if r == 0 {
            continue;
        }
        let _ = f.seek(SeekFrom::Start(0));
        lixo.clear();
        let _ = f.read_to_string(&mut lixo);
        let agora = listar();
        for m in agora.difference(&mts) {
            let _ = tx.send(ev("usb", m, "disco removível montado"));
        }
        mts = agora;
    }
}

// ------------------------------------------------------------ esperar um processo morrer

pub fn pidfd(pid: i32) -> i32 {
    unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) as i32 }
}

pub struct Agenda {
    pub itens: Vec<(Instant, i32, u8)>,
}

impl Agenda {
    pub fn proximo_ms(&self) -> i32 {
        match self.itens.iter().map(|a| a.0).min() {
            Some(t) => t.saturating_duration_since(Instant::now()).as_millis().min(10_000) as i32,
            None => 10_000,
        }
    }
    pub fn vencidos(&mut self) -> Vec<(i32, u8)> {
        let agora = Instant::now();
        let (venc, resto): (Vec<_>, Vec<_>) = self.itens.drain(..).partition(|a| a.0 <= agora);
        self.itens = resto;
        venc.into_iter().map(|(_, p, k)| (p, k)).collect()
    }
}
