// Detector de referência em Rust (biblioteca padrão + sha2).
// Mesma especificação das versões em Python e Go: ver ../python/detector.py.
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const INTERPRETADORES: &[&str] = &["python", "python3", "node", "java", "bash", "sh"];

fn base(s: &str) -> String {
    let s = s.trim_end_matches(" (deleted)");
    s.rsplit('/').next().unwrap_or(s).to_lowercase()
}

fn agora_ns() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
}

struct Detector {
    nomes: HashSet<String>,
    hashes: HashSet<String>,
    portas: HashSet<u32>,
    vistos: HashMap<i32, (String, String)>,
    cache: HashMap<(u64, u64, u64, i64, i64), String>,
    abertas: HashSet<u32>,
    so_novos: bool,
}

impl Detector {
    fn carregar(caminho: &str) -> Detector {
        let mut d = Detector {
            nomes: HashSet::new(),
            hashes: HashSet::new(),
            portas: HashSet::new(),
            vistos: HashMap::new(),
            cache: HashMap::new(),
            abertas: HashSet::new(),
            so_novos: false,
        };
        let arquivo = fs::File::open(caminho).expect("lista");
        for linha in io::BufReader::new(arquivo).lines().map_while(Result::ok) {
            let linha = linha.trim();
            if linha.is_empty() || linha.starts_with('#') {
                continue;
            }
            if let Some((tipo, valor)) = linha.split_once(':') {
                match tipo {
                    "nome" => {
                        d.nomes.insert(valor.to_lowercase());
                    }
                    "hash" => {
                        d.hashes.insert(valor.to_lowercase());
                    }
                    "porta" => {
                        if let Ok(p) = valor.parse() {
                            d.portas.insert(p);
                        }
                    }
                    _ => {}
                }
            }
        }
        d
    }

    fn hash_exe(&mut self, pid: i32) -> Option<String> {
        let caminho = format!("/proc/{}/exe", pid);
        let m = fs::metadata(&caminho).ok()?;
        let k = (m.dev(), m.ino(), m.size(), m.mtime(), m.mtime_nsec());
        if let Some(h) = self.cache.get(&k) {
            return Some(h.clone());
        }
        let mut f = fs::File::open(&caminho).ok()?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = f.read(&mut buf).ok()?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        let valor: String = h.finalize().iter().map(|b| format!("{:02x}", b)).collect();
        self.cache.insert(k, valor.clone());
        Some(valor)
    }

    fn varrer(&mut self) -> Vec<(&'static str, String, i32)> {
        let mut achados = Vec::new();
        let mut atuais = HashSet::new();
        if let Ok(entradas) = fs::read_dir("/proc") {
            for e in entradas.flatten() {
                let nome = e.file_name();
                let nome = match nome.to_str() {
                    Some(n) => n,
                    None => continue,
                };
                let pid: i32 = match nome.parse() {
                    Ok(p) => p,
                    Err(_) => continue,
                };
                if self.so_novos && self.vistos.contains_key(&pid) {
                    atuais.insert(pid);
                    continue;
                }
                let pasta = format!("/proc/{}", nome);
                let exe = fs::read_link(format!("{}/exe", pasta))
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let comm = match fs::read(format!("{}/comm", pasta)) {
                    Ok(b) => String::from_utf8_lossy(&b).trim().to_string(),
                    Err(_) => continue,
                };
                atuais.insert(pid);
                let chave = (comm.clone(), exe.clone());
                if self.vistos.get(&pid) == Some(&chave) {
                    continue;
                }
                self.vistos.insert(pid, chave);
                let comm_min = comm.to_lowercase();
                let mut candidatos: HashSet<String> = HashSet::new();
                candidatos.insert(comm_min.clone());
                if !exe.is_empty() {
                    candidatos.insert(base(&exe));
                }
                if let Ok(cmd) = fs::read(format!("{}/cmdline", pasta)) {
                    let cmd = String::from_utf8_lossy(&cmd);
                    let argv: Vec<&str> = cmd.split('\0').collect();
                    if !argv.is_empty() && !argv[0].is_empty() {
                        let a0 = base(argv[0]);
                        let interp = INTERPRETADORES.contains(&a0.as_str())
                            || INTERPRETADORES.contains(&comm_min.as_str());
                        candidatos.insert(a0);
                        if argv.len() > 1 && !argv[1].is_empty() && interp {
                            candidatos.insert(base(argv[1]));
                        }
                    }
                }
                let acerto = candidatos.iter().filter(|c| self.nomes.contains(*c)).min().cloned();
                if let Some(a) = acerto {
                    achados.push(("processo", a, pid));
                } else if !exe.is_empty() && !self.hashes.is_empty() {
                    if let Some(h) = self.hash_exe(pid) {
                        if self.hashes.contains(&h) {
                            achados.push(("hash", h[..12].to_string(), pid));
                        }
                    }
                }
            }
        }
        self.vistos.retain(|pid, _| atuais.contains(pid));

        let mut abertas = HashSet::new();
        for caminho in ["/proc/net/tcp", "/proc/net/tcp6"] {
            if let Ok(texto) = fs::read_to_string(caminho) {
                for l in texto.lines().skip(1) {
                    let campos: Vec<&str> = l.split_whitespace().collect();
                    if campos.len() < 4 || campos[3] != "0A" {
                        continue;
                    }
                    if let Some((_, p)) = campos[1].rsplit_once(':') {
                        if let Ok(p) = u32::from_str_radix(p, 16) {
                            if self.portas.contains(&p) {
                                abertas.insert(p);
                            }
                        }
                    }
                }
            }
        }
        for p in &abertas {
            if !self.abertas.contains(p) {
                achados.push(("porta", p.to_string(), 0));
            }
        }
        self.abertas = abertas;
        achados
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut lista = String::new();
    let mut intervalo_ms: u64 = 1000;
    let mut bench: usize = 0;
    let mut so_novos = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--lista" => {
                lista = args[i + 1].clone();
                i += 1;
            }
            "--intervalo-ms" => {
                intervalo_ms = args[i + 1].parse().unwrap();
                i += 1;
            }
            "--so-novos" => {
                so_novos = true;
            }
            "--bench" => {
                bench = args[i + 1].parse().unwrap();
                i += 1;
            }
            _ => {}
        }
        i += 1;
    }
    let mut d = Detector::carregar(&lista);
    d.so_novos = so_novos;

    let inicio = Instant::now();
    let iniciais = d.varrer();
    let frio = inicio.elapsed().as_secs_f64() * 1000.0;

    let saida = io::stdout();
    let mut saida = saida.lock();
    if bench > 0 {
        let mut tempos = Vec::with_capacity(bench);
        for _ in 0..bench {
            let t = Instant::now();
            d.varrer();
            tempos.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        let media = tempos.iter().sum::<f64>() / tempos.len() as f64;
        tempos.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let n = tempos.len();
        let mediana = if n % 2 == 0 { (tempos[n / 2 - 1] + tempos[n / 2]) / 2.0 } else { tempos[n / 2] };
        let p95 = tempos[(n as f64 * 0.95) as usize - 1];
        writeln!(
            saida,
            "{{\"frio_ms\": {}, \"mediana_ms\": {}, \"p95_ms\": {}, \"media_ms\": {}, \"n\": {}}}",
            frio, mediana, p95, media, n
        )
        .unwrap();
        return;
    }

    writeln!(saida, "{{\"pronto\": true, \"ts_ns\": {}, \"frio_ms\": {}}}", agora_ns(), frio).unwrap();
    saida.flush().unwrap();
    let emitir = |s: &mut io::StdoutLock, a: &(&str, String, i32)| {
        writeln!(
            s,
            "{{\"ts_ns\": {}, \"tipo\": \"{}\", \"valor\": \"{}\", \"pid\": {}}}",
            agora_ns(),
            a.0,
            a.1,
            a.2
        )
        .unwrap();
        s.flush().unwrap();
    };
    for a in &iniciais {
        emitir(&mut saida, a);
    }
    loop {
        std::thread::sleep(Duration::from_millis(intervalo_ms));
        for a in d.varrer() {
            emitir(&mut saida, &a);
        }
    }
}
