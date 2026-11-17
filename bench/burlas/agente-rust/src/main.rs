// Agente de teste do Atalaia em Rust: o suficiente para testar as burlas da triagem.
//
//   atalaia-rs agente --painel 10.77.0.1:7777 --lista lista.txt --maquina PC-01 \
//                     --extensoes DIR[,DIR] --estado DIR
//
// O agente sobe o vigia sozinho; um reinicia o outro se ele cair.
// Vigia, em threads:
//   processos   nome e hash do executável, só de processo novo (lê /proc);
//   rede        endereço dos sites, pela consulta DNS e pelo nome no início do HTTPS (SNI);
//   extensoes   pastas novas de extensões do VS Code;
//   dispositivos interfaces de rede novas (VPN, celular por USB) e pendrive montado.
// Tudo vai ao painel por TCP em linhas JSON, com sinal de vida a cada segundo.
// Sem conexão, os eventos esperam numa fila e saem com a hora original quando a rede volta.
//
// Só Linux. No Windows as mesmas ideias usam outras APIs (ver bench/burlas/LEIAME.md).

mod eventos;
mod quic;

use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::os::unix::fs::MetadataExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{fs, thread};

const INTERPRETADORES: &[&str] = &["python", "python3", "node", "java", "bash", "sh"];

#[derive(Clone)]
struct Config {
    papel: String,
    painel: String,
    lista: String,
    maquina: String,
    extensoes: Vec<String>,
    estado: String,
    intervalo_ms: u64,
}

impl Config {
    fn args_para(&self, papel: &str) -> Vec<String> {
        vec![
            papel.into(),
            "--painel".into(), self.painel.clone(),
            "--lista".into(), self.lista.clone(),
            "--maquina".into(), self.maquina.clone(),
            "--extensoes".into(), self.extensoes.join(","),
            "--estado".into(), self.estado.clone(),
            "--intervalo-ms".into(), self.intervalo_ms.to_string(),
        ]
    }
}

#[derive(Default)]
struct Lista {
    nomes: HashSet<String>,
    hashes: HashSet<String>,
    dominios: Vec<String>,
    extensoes: HashSet<String>,
    portas: HashSet<u32>,
    doh: Vec<String>,
    permitidos: Vec<String>,
}

fn carregar_lista(caminho: &str) -> Lista {
    let mut l = Lista::default();
    for linha in fs::read_to_string(caminho).unwrap_or_default().lines() {
        let linha = linha.trim();
        if let Some((tipo, valor)) = linha.split_once(':') {
            let v = valor.trim().to_lowercase();
            match tipo {
                "nome" => { l.nomes.insert(v); }
                "hash" => { l.hashes.insert(v); }
                "dominio" => l.dominios.push(v),
                "extensao" => { l.extensoes.insert(v); }
                "porta" => { if let Ok(p) = v.parse() { l.portas.insert(p); } }
                "doh" => l.doh.push(v),
                "permitido" => l.permitidos.push(v),
                _ => {}
            }
        }
    }
    l
}

struct Evento {
    ts_ns: u128,
    tipo: String,
    valor: String,
    detalhe: String,
}

fn ev(tipo: &str, valor: &str, detalhe: &str) -> Evento {
    Evento { ts_ns: agora_ns(), tipo: tipo.into(), valor: valor.into(), detalhe: detalhe.into() }
}

fn agora_ns() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

// ---------------------------------------------------------------- envio ao painel

// O painel confirma cada linha ("ok <seq>"). Eventos ficam guardados até serem confirmados:
// se a conexão morrer (cabo, firewall), eles são reenviados pela próxima conexão.
// Sem confirmação por 2,5 s, a conexão é dada como morta e o agente abre outra.
fn emissor(cfg: Config, rx: Receiver<Evento>) {
    let mut seq: u64 = 0;
    let mut fila: VecDeque<(u64, String)> = VecDeque::new();
    let mut pendentes: VecDeque<(u64, String)> = VecDeque::new();
    let mut conexao: Option<TcpStream> = None;
    let mut ultima_tentativa = Instant::now() - Duration::from_secs(10);
    let mut ultimo_pulso = Instant::now() - Duration::from_secs(10);
    let mut ultima_conf = Instant::now();
    let mut resto = String::new();
    let mut buf = [0u8; 4096];
    let com_seq = |l: String, seq: &mut u64| -> (u64, String) {
        *seq += 1;
        (*seq, format!("{{\"seq\":{},{}", seq, &l[1..]))
    };
    loop {
        let espera = if conexao.is_some() {
            Duration::from_secs(1).saturating_sub(ultimo_pulso.elapsed()).max(Duration::from_millis(20))
        } else {
            Duration::from_millis(500)
        };
        match rx.recv_timeout(espera) {
            Ok(e) => fila.push_back(com_seq(linha_evento(&cfg, &e), &mut seq)),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        while let Ok(e) = rx.try_recv() {
            fila.push_back(com_seq(linha_evento(&cfg, &e), &mut seq));
        }
        if conexao.is_none() && ultima_tentativa.elapsed() > Duration::from_millis(500) {
            ultima_tentativa = Instant::now();
            if let Some(end) = cfg.painel.to_socket_addrs().ok().and_then(|mut a| a.next()) {
                if let Ok(mut c) = TcpStream::connect_timeout(&end, Duration::from_millis(800)) {
                    let _ = c.set_nodelay(true);
                    let _ = c.set_write_timeout(Some(Duration::from_secs(1)));
                    let ola = format!(
                        "{{\"t\":\"ola\",\"maquina\":\"{}\",\"papel\":\"{}\",\"pid\":{},\"ts_ns\":{}}}\n",
                        esc(&cfg.maquina), cfg.papel, std::process::id(), agora_ns()
                    );
                    if c.write_all(ola.as_bytes()).is_ok() {
                        // o que não foi confirmado volta para a frente da fila
                        while let Some(x) = pendentes.pop_back() {
                            fila.push_front(x);
                        }
                        conexao = Some(c);
                        ultima_conf = Instant::now();
                        resto.clear();
                    }
                }
            }
        }
        if let Some(c) = conexao.as_mut() {
            // lê confirmações sem bloquear
            loop {
                let n = unsafe { libc::recv(c.as_raw_fd(), buf.as_mut_ptr() as *mut libc::c_void, buf.len(), libc::MSG_DONTWAIT) };
                if n <= 0 {
                    break;
                }
                resto.push_str(&String::from_utf8_lossy(&buf[..n as usize]));
                while let Some(i) = resto.find('\n') {
                    let linha: String = resto.drain(..=i).collect();
                    if let Some(n) = linha.trim().strip_prefix("ok ").and_then(|v| v.parse::<u64>().ok()) {
                        ultima_conf = Instant::now();
                        while pendentes.front().map_or(false, |(s, _)| *s <= n) {
                            pendentes.pop_front();
                        }
                    }
                }
            }
            let mut ok = ultima_conf.elapsed() < Duration::from_millis(2500);
            if ok && ultimo_pulso.elapsed() >= Duration::from_secs(1) {
                ultimo_pulso = Instant::now();
                seq += 1;
                let p = format!(
                    "{{\"seq\":{},\"t\":\"pulso\",\"maquina\":\"{}\",\"papel\":\"{}\",\"ts_ns\":{},\"fila\":{}}}\n",
                    seq, esc(&cfg.maquina), cfg.papel, agora_ns(), fila.len() + pendentes.len()
                );
                ok = c.write_all(p.as_bytes()).is_ok();
            }
            while ok {
                match fila.pop_front() {
                    Some(l) => {
                        if c.write_all(l.1.as_bytes()).is_ok() {
                            pendentes.push_back(l);
                        } else {
                            fila.push_front(l);
                            ok = false;
                        }
                    }
                    None => break,
                }
            }
            if !ok {
                conexao = None;
            }
        }
    }
}

fn linha_evento(cfg: &Config, e: &Evento) -> String {
    format!(
        "{{\"t\":\"evento\",\"maquina\":\"{}\",\"papel\":\"{}\",\"ts_ns\":{},\"tipo\":\"{}\",\"valor\":\"{}\",\"detalhe\":\"{}\"}}\n",
        esc(&cfg.maquina), cfg.papel, e.ts_ns, esc(&e.tipo), esc(&e.valor), esc(&e.detalhe)
    )
}

// ---------------------------------------------------------------- processos

fn base(s: &str) -> String {
    let s = s.trim_end_matches(" (deleted)");
    s.rsplit('/').next().unwrap_or(s).to_lowercase()
}

fn hash_arquivo(caminho: &str, cache: &mut HashMap<(u64, u64, u64, i64), String>) -> Option<String> {
    let m = fs::metadata(caminho).ok()?;
    let k = (m.dev(), m.ino(), m.size(), m.mtime());
    if let Some(h) = cache.get(&k) {
        return Some(h.clone());
    }
    let mut f = fs::File::open(caminho).ok()?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let v: String = h.finalize().iter().map(|b| format!("{:02x}", b)).collect();
    cache.insert(k, v.clone());
    Some(v)
}

const MODELOS: &[&str] = &[".gguf", ".ggml", ".safetensors"];

fn modelo_mapeado(pid: i32) -> Option<String> {
    let maps = fs::read_to_string(format!("/proc/{}/maps", pid)).ok()?;
    maps.lines()
        .filter_map(|l| l.split_whitespace().nth(5))
        .find(|f| { let f = f.to_lowercase(); MODELOS.iter().any(|m| f.ends_with(m)) })
        .map(|f| f.rsplit('/').next().unwrap_or(f).to_string())
}

fn avaliar(pid: i32, lista: &Lista, cache: &mut HashMap<(u64, u64, u64, i64), String>, tx: &Sender<Evento>) {
    let pasta = format!("/proc/{}", pid);
    let comm = match fs::read(format!("{}/comm", pasta)) {
        Ok(b) => String::from_utf8_lossy(&b).trim().to_lowercase(),
        Err(_) => return,
    };
    let exe = fs::read_link(format!("{}/exe", pasta)).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let mut cand: Vec<String> = vec![comm.clone()];
    if !exe.is_empty() {
        cand.push(base(&exe));
    }
    if let Ok(cmd) = fs::read(format!("{}/cmdline", pasta)) {
        let cmd = String::from_utf8_lossy(&cmd);
        let argv: Vec<&str> = cmd.split('\0').collect();
        if !argv.is_empty() && !argv[0].is_empty() {
            let a0 = base(argv[0]);
            if argv.len() > 1 && !argv[1].is_empty() && (INTERPRETADORES.contains(&a0.as_str()) || INTERPRETADORES.contains(&comm.as_str())) {
                cand.push(base(argv[1]));
            }
            cand.push(a0);
        }
    }
    if let Some(nome) = cand.iter().find(|c| lista.nomes.contains(*c)) {
        let _ = tx.send(ev("processo", nome, &format!("pid {}", pid)));
    } else if !exe.is_empty() && !lista.hashes.is_empty() {
        if let Some(h) = hash_arquivo(&format!("{}/exe", pasta), cache) {
            if lista.hashes.contains(&h) {
                let _ = tx.send(ev("processo_hash", &comm, &format!("pid {} · sha256 {}", pid, &h[..12])));
            }
        }
    }
}

fn pids() -> Vec<i32> {
    fs::read_dir("/proc").map(|r| r.flatten().filter_map(|e| e.file_name().to_str().and_then(|n| n.parse().ok())).collect()).unwrap_or_default()
}

fn conferir_portas(portas: &HashSet<u32>, abertas: &mut HashSet<u32>, tx: &Sender<Evento>) {
    if portas.is_empty() {
        return;
    }
    let agora: HashSet<u32> = portas_em_escuta().intersection(portas).copied().collect();
    for p in agora.difference(abertas) {
        let _ = tx.send(ev("porta_ia", &p.to_string(), "porta de IA local em escuta"));
    }
    *abertas = agora;
}

const PORTA: u8 = 100;
const EDITOR: u8 = 101;

/// Pasta de extensões que um editor (VS Code, Cursor, VSCodium...) está usando, se não for a padrão:
/// a passada com --extensions-dir, ou a "data/extensions" de uma instalação portátil.
fn pastas_do_editor(pid: i32) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(cmd) = fs::read(format!("/proc/{}/cmdline", pid)) {
        let cmd = String::from_utf8_lossy(&cmd).into_owned();
        let argv: Vec<&str> = cmd.split('\0').collect();
        for (i, a) in argv.iter().enumerate() {
            if *a == "--extensions-dir" {
                if let Some(d) = argv.get(i + 1) { out.push(d.to_string()); }
            } else if let Some(d) = a.strip_prefix("--extensions-dir=") {
                out.push(d.to_string());
            }
        }
    }
    if let Ok(exe) = fs::read_link(format!("/proc/{}/exe", pid)) {
        if let Some(dir) = exe.parent() {
            let portatil = dir.join("data").join("extensions");
            if portatil.is_dir() { out.push(portatil.to_string_lossy().into_owned()); }
        }
    }
    let cwd = fs::read_link(format!("/proc/{}/cwd", pid)).unwrap_or_default();
    out.into_iter()
        .filter(|d| !d.is_empty())
        .map(|d| if d.starts_with('/') { d } else { cwd.join(&d).to_string_lossy().into_owned() })
        .collect()
}

fn processos(lista: Lista, intervalo: Duration, tx: Sender<Evento>) {
    let mut cache = HashMap::new();
    for pid in pids() {
        avaliar(pid, &lista, &mut cache, &tx);
    }
    let mut abertas = HashSet::new();
    conferir_portas(&lista.portas, &mut abertas, &tx);
    let fd = eventos::abrir_conector();
    if fd < 0 {
        // sem o conector do kernel: varre só PIDs novos a cada intervalo
        let mut vistos: HashSet<i32> = pids().into_iter().collect();
        loop {
            thread::sleep(intervalo);
            let atuais: HashSet<i32> = pids().into_iter().collect();
            for pid in atuais.difference(&vistos) {
                avaliar(*pid, &lista, &mut cache, &tx);
            }
            vistos = atuais;
            conferir_portas(&lista.portas, &mut abertas, &tx);
        }
    }
    // agenda: modelo de IA aos 2, 8 e 20 s de vida (passos 0..2); portas 1 e 4 s depois de um exec
    let mut agenda = eventos::Agenda { itens: Vec::new() };
    let mut buf = vec![0u8; 1 << 16];
    let mut ultima_porta = Instant::now();
    let mut pastas_extra: Vec<String> = Vec::new();
    let mut ja_avisadas: HashSet<(String, String)> = HashSet::new();
    let seguir_editor = |pid: i32, agenda: &mut eventos::Agenda, pastas_extra: &mut Vec<String>| {
        for d in pastas_do_editor(pid) {
            let idx = match pastas_extra.iter().position(|x| *x == d) {
                Some(i) => i,
                None => { pastas_extra.push(d); pastas_extra.len() - 1 }
            };
            let agora = Instant::now();
            for s in [0u64, 1, 2, 3, 5, 8, 15, 45, 120] {
                agenda.itens.push((agora + Duration::from_secs(s), idx as i32, EDITOR));
            }
        }
    };
    for pid in pids() {
        seguir_editor(pid, &mut agenda, &mut pastas_extra);
    }
    loop {
        let r = eventos::esperar_fd(fd, libc::POLLIN, agenda.proximo_ms());
        if r & libc::POLLIN != 0 {
            loop {
                let novos = eventos::ler_conector(fd, &mut buf);
                if novos.is_empty() {
                    break;
                }
                let agora = Instant::now();
                for pid in novos {
                    avaliar(pid, &lista, &mut cache, &tx);
                    seguir_editor(pid, &mut agenda, &mut pastas_extra);
                    agenda.itens.push((agora + Duration::from_secs(2), pid, 0));
                    if !lista.portas.is_empty() && !agenda.itens.iter().any(|a| a.2 == PORTA) {
                        agenda.itens.push((agora + Duration::from_secs(1), 0, PORTA));
                        agenda.itens.push((agora + Duration::from_secs(4), 0, PORTA));
                    }
                }
            }
        }
        let mut portas_ja = false;
        for (pid, passo) in agenda.vencidos() {
            if passo == EDITOR {
                if let Some(d) = pastas_extra.get(pid as usize) {
                    eventos::vigiar_pasta_extra(d); // daqui em diante o inotify avisa na hora
                    if let Ok(r) = fs::read_dir(d) {
                        for e in r.flatten() {
                            let id = id_extensao(&e.file_name().to_string_lossy());
                            if lista.extensoes.contains(&id) && ja_avisadas.insert((d.clone(), id.clone())) {
                                let _ = tx.send(ev("extensao_ia", &id, &format!("em pasta fora do padrão: {}", d)));
                            }
                        }
                    }
                }
                continue;
            }
            if passo == PORTA {
                if !portas_ja {
                    conferir_portas(&lista.portas, &mut abertas, &tx);
                    ultima_porta = Instant::now();
                    portas_ja = true;
                }
                continue;
            }
            if let Some(arq) = modelo_mapeado(pid) {
                let comm = fs::read_to_string(format!("/proc/{}/comm", pid)).unwrap_or_default();
                let _ = tx.send(ev("modelo_ia", &arq, &format!("pid {} ({}) carregou um modelo de IA", pid, comm.trim())));
            } else if passo < 2 && fs::metadata(format!("/proc/{}", pid)).is_ok() {
                let espera = if passo == 0 { 6 } else { 12 };
                agenda.itens.push((Instant::now() + Duration::from_secs(espera), pid, passo + 1));
            }
        }
        if ultima_porta.elapsed() > Duration::from_secs(10) {
            conferir_portas(&lista.portas, &mut abertas, &tx);
            ultima_porta = Instant::now();
        }
    }
}

// ---------------------------------------------------------------- rede (DNS e SNI)

fn u16be(b: &[u8], i: usize) -> Option<usize> {
    Some(((*b.get(i)? as usize) << 8) | *b.get(i + 1)? as usize)
}

fn dns_nome(d: &[u8]) -> Option<String> {
    if d.len() < 13 || u16be(d, 4)? == 0 || d[2] & 0x80 != 0 {
        return None; // sem pergunta, ou é uma resposta
    }
    let mut i = 12;
    let mut partes = Vec::new();
    loop {
        let n = *d.get(i)? as usize;
        if n == 0 {
            break;
        }
        if n & 0xC0 != 0 || partes.len() > 40 {
            return None;
        }
        partes.push(String::from_utf8_lossy(d.get(i + 1..i + 1 + n)?).to_lowercase());
        i += 1 + n;
    }
    if partes.is_empty() { None } else { Some(partes.join(".")) }
}

fn sni(p: &[u8]) -> Option<String> {
    if *p.first()? != 0x16 || *p.get(5)? != 0x01 {
        return None; // não é ClientHello
    }
    let mut i = 5 + 4 + 2 + 32;
    i += 1 + *p.get(i)? as usize; // session id
    i += 2 + u16be(p, i)?; // cipher suites
    i += 1 + *p.get(i)? as usize; // compressão
    let fim = (i + 2 + u16be(p, i)?).min(p.len());
    i += 2;
    while i + 4 <= fim {
        let tipo = u16be(p, i)?;
        let tam = u16be(p, i + 2)?;
        if tipo == 0 {
            let j = i + 4 + 2; // lista
            if *p.get(j)? == 0 {
                let n = u16be(p, j + 1)?;
                return Some(String::from_utf8_lossy(p.get(j + 3..j + 3 + n)?).to_lowercase());
            }
        }
        i += 4 + tam;
    }
    None
}

fn casa(nome: &str, lista: &[String]) -> Option<String> {
    lista.iter().find(|d| nome == d.as_str() || nome.ends_with(&format!(".{}", d))).cloned()
}

fn rede(dominios: Vec<String>, doh: Vec<String>, permitidos: Vec<String>, tx: Sender<Evento>) {
    let fd = unsafe { libc::socket(libc::AF_PACKET, libc::SOCK_DGRAM, (libc::ETH_P_ALL as u16).to_be() as i32) };
    if fd < 0 {
        let _ = tx.send(ev("erro", "rede", "sem permissão para ler a rede (rode como administrador)"));
        return;
    }
    // filtro no kernel (tcpdump -y RAW -dd): só DNS, UDP 443 e o primeiro registro TLS para a porta 443
    const F: [(u16, u8, u8, u32); 36] = [(0x30, 0, 0, 0x00000000),(0x54, 0, 0, 0x000000f0),(0x15, 0, 7, 0x00000060),(0x30, 0, 0, 0x00000006),(0x15, 0, 2, 0x00000011),(0x28, 0, 0, 0x0000002a),(0x15, 27, 13, 0x00000035),(0x15, 0, 27, 0x00000006),(0x28, 0, 0, 0x0000002a),(0x15, 24, 25, 0x000001bb),(0x30, 0, 0, 0x00000000),(0x54, 0, 0, 0x000000f0),(0x15, 0, 22, 0x00000040),(0x30, 0, 0, 0x00000009),(0x15, 0, 6, 0x00000011),(0x28, 0, 0, 0x00000006),(0x45, 18, 0, 0x00001fff),(0xb1, 0, 0, 0x00000000),(0x48, 0, 0, 0x00000002),(0x15, 14, 0, 0x00000035),(0x15, 13, 14, 0x000001bb),(0x15, 0, 13, 0x00000006),(0x28, 0, 0, 0x00000006),(0x45, 11, 0, 0x00001fff),(0xb1, 0, 0, 0x00000000),(0x48, 0, 0, 0x00000002),(0x15, 0, 8, 0x000001bb),(0x50, 0, 0, 0x0000000c),(0x54, 0, 0, 0x000000f0),(0x74, 0, 0, 0x00000002),(0xc, 0, 0, 0x00000000),(0x7, 0, 0, 0x00000000),(0x50, 0, 0, 0x00000000),(0x15, 0, 1, 0x00000016),(0x6, 0, 0, 0x00040000),(0x6, 0, 0, 0x00000000)];
    let filtro: Vec<libc::sock_filter> = F.iter().map(|&(code, jt, jf, k)| libc::sock_filter { code, jt, jf, k }).collect();
    let prog = libc::sock_fprog { len: filtro.len() as u16, filter: filtro.as_ptr() as *mut libc::sock_filter };
    unsafe {
        libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_ATTACH_FILTER, &prog as *const _ as *const libc::c_void,
                         std::mem::size_of::<libc::sock_fprog>() as u32);
    }
    let mut buf = vec![0u8; 65536];
    let mut recentes: HashMap<String, Instant> = HashMap::new();
    let mut quic = quic::LeitorQuic::default();
    loop {
        let n = unsafe { libc::recv(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len(), 0) };
        if n <= 0 {
            continue;
        }
        let pkt = &buf[..n as usize];
        let (proto, dados) = match pkt.first().map(|b| b >> 4) {
            Some(4) => {
                let ihl = ((pkt[0] & 0x0f) as usize) * 4;
                let total = u16be(pkt, 2).unwrap_or(pkt.len()).min(pkt.len());
                if ihl >= total { continue; }
                (pkt.get(9).copied().unwrap_or(0), &pkt[ihl..total])
            }
            Some(6) if pkt.len() > 40 => (pkt[6], &pkt[40..]),
            _ => continue,
        };
        let achado = match proto {
            17 if dados.len() > 8 && u16be(dados, 2) == Some(53) => dns_nome(&dados[8..]).map(|d| (d, "consulta DNS")),
            17 if dados.len() > 1200 && u16be(dados, 2) == Some(443) => quic.ver(&dados[8..]).map(|d| (d, "início do HTTP/3 (QUIC)")),
            6 if dados.len() > 20 && u16be(dados, 2) == Some(443) => {
                let off = ((dados[12] >> 4) as usize) * 4;
                dados.get(off..).and_then(sni).map(|d| (d, "início do HTTPS (SNI)"))
            }
            _ => None,
        };
        if let Some((nome, como)) = achado {
            let (tipo, valor, espera) = if let Some(d) = casa(&nome, &dominios) {
                ("site_ia", d, 3)
            } else if let Some(d) = casa(&nome, &doh) {
                ("dns_cifrado", d, 30)
            } else if nome == "cloudflare-ech.com" || nome.starts_with("public.") && como.contains("SNI") {
                ("ech", nome.clone(), 30)
            } else if !permitidos.is_empty() && casa(&nome, &permitidos).is_none() {
                ("site_fora", nome.clone(), 1_000_000)
            } else {
                continue;
            };
            let chave = format!("{}|{}|{}", tipo, valor, como);
            if recentes.get(&chave).map_or(true, |t| t.elapsed() > Duration::from_secs(espera)) {
                recentes.insert(chave, Instant::now());
                let _ = tx.send(ev(tipo, &valor, &format!("{}: {}", como, nome)));
            }
        }
    }
}

// ---------------------------------------------------------------- extensões

fn id_extensao(pasta: &str) -> String {
    // "github.copilot-1.250.0" → "github.copilot"
    // "continue.continue-2.0.0-linux-x64" → "continue.continue"
    let p = pasta.to_lowercase();
    let b = p.as_bytes();
    for i in 0..b.len().saturating_sub(1) {
        if b[i] == b'-' && b[i + 1].is_ascii_digit() {
            return p[..i].to_string();
        }
    }
    p
}

// (extensões: ver eventos::extensoes, por inotify)

// ---------------------------------------------------------------- dispositivos

fn interfaces() -> HashSet<String> {
    fs::read_dir("/sys/class/net").map(|r| r.flatten().filter_map(|e| e.file_name().to_str().map(String::from)).collect()).unwrap_or_default()
}

fn montagens() -> HashSet<String> {
    fs::read_to_string("/proc/mounts")
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_whitespace().nth(1).map(String::from))
        .filter(|m| m.starts_with("/media/") || m.starts_with("/run/media/") || m.starts_with("/mnt/"))
        .collect()
}

fn portas_em_escuta() -> HashSet<u32> {
    let mut out = HashSet::new();
    for caminho in ["/proc/net/tcp", "/proc/net/tcp6"] {
        for l in fs::read_to_string(caminho).unwrap_or_default().lines().skip(1) {
            let c: Vec<&str> = l.split_whitespace().collect();
            if c.len() > 3 && c[3] == "0A" {
                if let Some((_, p)) = c[1].rsplit_once(':') {
                    if let Ok(p) = u32::from_str_radix(p, 16) { out.insert(p); }
                }
            }
        }
    }
    out
}

fn classificar(i: &str) -> (&'static str, &'static str) {
    let tipo = fs::read_to_string(format!("/sys/class/net/{}/type", i)).unwrap_or_default();
    let tun = fs::metadata(format!("/sys/class/net/{}/tun_flags", i)).is_ok() || tipo.trim() == "65534";
    if tun {
        ("vpn", "interface de túnel (VPN)")
    } else if ["usb", "enx", "rndis", "wwan"].iter().any(|p| i.starts_with(p)) {
        ("celular_usb", "rede pelo USB (celular ou modem)")
    } else {
        ("rede_nova", "interface de rede nova")
    }
}

// ---------------------------------------------------------------- agente e vigia

fn pid_de(cfg: &Config, papel: &str) -> Option<i32> {
    fs::read_to_string(format!("{}/{}.pid", cfg.estado, papel)).ok()?.trim().parse().ok()
}

fn vivo(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 }
}

fn subir(cfg: &Config, papel: &str) {
    let exe = std::env::current_exe().expect("exe");
    let mut c = Command::new(exe);
    c.args(cfg.args_para(papel)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let _ = c.spawn();
}

fn batimento_velho(cfg: &Config, papel: &str) -> bool {
    fs::metadata(format!("{}/{}.vivo", cfg.estado, papel))
        .and_then(|m| m.modified())
        .map(|t| t.elapsed().unwrap_or_default() > Duration::from_millis(3000))
        .unwrap_or(false)
}

fn cuidar_do_outro(cfg: &Config, outro: &str, tx: &Sender<Evento>) {
    let meu = format!("{}/{}.vivo", cfg.estado, cfg.papel);
    let mut avisar = false; // na primeira subida não é ataque
    let mut atual: Option<(i32, i32)> = None; // (pid, pidfd)
    let mut ultimo_bate = Instant::now() - Duration::from_secs(10);
    loop {
        if ultimo_bate.elapsed() >= Duration::from_secs(1) {
            let _ = fs::write(&meu, b"");
            ultimo_bate = Instant::now();
        }
        let pid = pid_de(cfg, outro).filter(|p| vivo(*p));
        if let (Some(p), Some((ap, afd))) = (pid, atual) {
            if p != ap {
                unsafe { libc::close(afd); }
                atual = None;
            }
        }
        if atual.is_none() {
            if let Some(p) = pid {
                let fd = eventos::pidfd(p);
                if fd >= 0 {
                    atual = Some((p, fd));
                }
            }
        }
        let mut morto = pid.is_none();
        if let Some((p, fd)) = atual {
            // dorme até o outro morrer, ou 1 s para conferir o batimento
            let r = eventos::esperar_fd(fd, libc::POLLIN, 1000);
            if r & libc::POLLIN != 0 {
                morto = true;
            } else if avisar && batimento_velho(cfg, outro) {
                let _ = tx.send(ev(&format!("{}_travado", outro), outro, "está pausado ou travado; encerrando e reiniciando"));
                unsafe { libc::kill(p, libc::SIGKILL); }
                let _ = eventos::esperar_fd(fd, libc::POLLIN, 1000);
                let _ = fs::remove_file(format!("{}/{}.vivo", cfg.estado, outro));
                morto = true;
            }
            if morto {
                unsafe { libc::close(fd); }
                atual = None;
            }
        } else if !morto {
            thread::sleep(Duration::from_millis(250));
        }
        if morto {
            if avisar {
                let _ = tx.send(ev(&format!("{}_encerrado", outro), outro, "foi fechado; reiniciando"));
            }
            subir(cfg, outro);
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(3) && !pid_de(cfg, outro).map_or(false, vivo) {
                thread::sleep(Duration::from_millis(50));
            }
            let _ = fs::write(format!("{}/{}.vivo", cfg.estado, outro), b"");
            if avisar {
                let _ = tx.send(ev(&format!("{}_reiniciado", outro), outro, "voltou"));
            }
        }
        avisar = true;
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut cfg = Config {
        papel: a.get(1).cloned().unwrap_or_else(|| "agente".into()),
        painel: "127.0.0.1:7777".into(),
        lista: "lista.txt".into(),
        maquina: "PC-01".into(),
        extensoes: vec![],
        estado: "/tmp/atalaia-rs".into(),
        intervalo_ms: 1000,
    };
    let mut i = 2;
    while i + 1 < a.len() {
        let v = a[i + 1].clone();
        match a[i].as_str() {
            "--painel" => cfg.painel = v,
            "--lista" => cfg.lista = v,
            "--maquina" => cfg.maquina = v,
            "--extensoes" => cfg.extensoes = v.split(',').filter(|s| !s.is_empty()).map(String::from).collect(),
            "--estado" => cfg.estado = v,
            "--intervalo-ms" => cfg.intervalo_ms = v.parse().unwrap_or(1000),
            _ => {}
        }
        i += 2;
    }
    unsafe { libc::signal(libc::SIGCHLD, libc::SIG_IGN); } // filhos recolhidos sozinhos: nada de zumbi
    let _ = fs::create_dir_all(&cfg.estado);
    let _ = fs::write(format!("{}/{}.pid", cfg.estado, cfg.papel), std::process::id().to_string());

    if cfg.papel == "rede-teste" {
        // só o leitor de rede, imprimindo no terminal (para testar à mão)
        let l = carregar_lista(&cfg.lista);
        let (t, r) = channel::<Evento>();
        thread::spawn(move || rede(l.dominios, l.doh, l.permitidos, t));
        for e in r {
            println!("{} {} {}", e.tipo, e.valor, e.detalhe);
        }
        return;
    }
    let (tx, rx) = channel::<Evento>();
    let c2 = cfg.clone();
    thread::spawn(move || emissor(c2, rx));

    if cfg.papel == "vigia" {
        cuidar_do_outro(&cfg, "agente", &tx);
        return;
    }

    let lista = carregar_lista(&cfg.lista);
    let dominios = lista.dominios.clone();
    let doh = lista.doh.clone();
    let permitidos = lista.permitidos.clone();
    let portas = lista.portas.clone();
    let exts = lista.extensoes.clone();
    let intervalo = Duration::from_millis(cfg.intervalo_ms);
    let t1 = tx.clone();
    thread::spawn(move || processos(lista, intervalo, t1));
    let t2 = tx.clone();
    thread::spawn(move || rede(dominios, doh, permitidos, t2));
    let t3 = tx.clone();
    let dirs = cfg.extensoes.clone();
    thread::spawn(move || eventos::extensoes(dirs, exts, t3, id_extensao));
    let t4 = tx.clone();
    thread::spawn(move || eventos::interfaces(t4, interfaces, classificar));
    let t5 = tx.clone();
    thread::spawn(move || eventos::montagens(t5, montagens));
    let _ = portas;
    cuidar_do_outro(&cfg, "vigia", &tx);
}
