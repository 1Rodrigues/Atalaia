//! O agente de verdade no Linux como no laboratório: como root, com os avisos do kernel, a
//! captura de nomes de sites e o app do aluno de verdade numa tela X11.
//!
//! Precisa de root, do Xvfb e dos dois executáveis compilados:
//!
//!   cargo build --manifest-path agente/Cargo.toml && cargo build -p atalaia-aluno
//!   cargo test -p atalaia-central --test agente_ubuntu --no-run
//!   sudo target/debug/deps/agente_ubuntu-* --ignored --nocapture
//!
//! O app abre numa tela falsa (Xvfb), não na de quem roda o teste. A política dos navegadores
//! fica desligada: ela grava no `/etc` (o teste dela usa uma pasta temporária).

#![cfg(target_os = "linux")]

use atalaia_central::{Central, Configuracao, NovaSessao};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn esperar(segundos: u64, mut condicao: impl FnMut() -> bool) -> bool {
    let limite = Instant::now() + Duration::from_secs(segundos);
    while Instant::now() < limite {
        if condicao() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    false
}

struct Filho(Child);

impl Drop for Filho {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn executavel(caminho: &str) -> PathBuf {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let c = raiz.join(caminho);
    assert!(c.exists(), "compile antes: {}", c.display());
    c
}

/// Consulta DNS crua, como o resolvedor do glibc manda ao 127.0.0.53 no Ubuntu.
fn consultar(nome: &str) {
    let mut dns = vec![0x12, 0x34, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0];
    for rotulo in nome.split('.') {
        dns.push(rotulo.len() as u8);
        dns.extend_from_slice(rotulo.as_bytes());
    }
    dns.extend_from_slice(&[0, 0, 1, 0, 1]);
    let soquete = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let _ = soquete.send_to(&dns, "127.0.0.53:53");
    std::thread::sleep(Duration::from_millis(500));
}

#[test]
#[ignore]
fn avaliacao_no_ubuntu_como_no_laboratorio() {
    assert_eq!(unsafe { libc_geteuid() }, 0, "rode como root (sudo)");
    let pasta = std::env::temp_dir().join(format!("atalaia-ubuntu-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    std::fs::create_dir_all(pasta.join("instalado")).unwrap();
    // Como na instalação: o app ao lado do agente (o núcleo só aceita esse app no canal).
    let agente = pasta.join("instalado/atalaia-agente");
    let app = pasta.join("instalado/atalaia-aluno");
    // Com o agente em release compilado, mede o que vai para o laboratório.
    let release =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../agente/target/release/atalaia-agente");
    std::fs::copy(
        if release.exists() {
            release
        } else {
            executavel("agente/target/debug/atalaia-agente")
        },
        &agente,
    )
    .unwrap();
    std::fs::copy(executavel("target/debug/atalaia-aluno"), &app).unwrap();

    let central = Central::iniciar(Configuracao {
        pasta: pasta.join("painel"),
        porta_agentes: 0,
        porta_descoberta: None,
        laboratorio: None,
    })
    .expect("central");
    let canal = pasta.join("sessao.sock");
    let ambiente = |c: &mut Command| {
        c.env("ATALAIA_DADOS", pasta.join("dados"))
            .env("ATALAIA_CANAL_SESSAO", &canal)
            .env("ATALAIA_SEM_APP", "1")
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    };
    let mut configurar = Command::new(&agente);
    configurar.args([
        "configurar",
        "--codigo",
        &central.codigo_pareamento(),
        "--painel",
        &format!("127.0.0.1:{}", central.porta()),
    ]);
    ambiente(&mut configurar);
    assert!(configurar.status().unwrap().success());
    let mut nucleo = Command::new(&agente);
    nucleo.args(["nucleo", "--console"]);
    ambiente(&mut nucleo);
    let _nucleo = Filho(nucleo.spawn().unwrap());
    let pid_nucleo = _nucleo.0.id();
    assert!(
        esperar(15, || central.maquinas().iter().any(|m| m.conectada)),
        "agente não conectou"
    );
    let maquina = central.maquinas().remove(0);
    assert!(
        maquina.recursos.iter().any(|r| r == "captura"),
        "recursos: {:?}",
        maquina.recursos
    );

    let mut politica = atalaia_central::politica::padrao();
    politica["processos"]["ia"] = json!(["ollama-de-teste"]);
    politica["dominios"]["ia"] = json!(["atalaia-e2e.example"]);
    politica["politica_navegador"] = json!(false);
    let sessao = central
        .iniciar_sessao(NovaSessao {
            nome: "Prova no Ubuntu".into(),
            turma: "TADS 2".into(),
            professor: "Prof".into(),
            duracao_min: 30,
            politica,
            lista: [("20231234".to_string(), "Ana Lima".to_string())].into(),
        })
        .unwrap();
    assert!(
        esperar(10, || central.maquinas()[0].resumo["em_sessao"] == true),
        "agente não entrou na sessão"
    );
    let tem = |tipo: &str| {
        central
            .eventos(&sessao.id)
            .unwrap()
            .iter()
            .any(|e| e.tipo == tipo)
    };

    // Processo proibido: chega pelo aviso do kernel.
    let falso = pasta.join("ollama-de-teste");
    std::fs::copy("/bin/sleep", &falso).unwrap();
    let inicio = Instant::now();
    let _programa = Filho(Command::new(&falso).arg("20").spawn().unwrap());
    assert!(
        esperar(10, || tem("processo_bloqueado")),
        "o programa proibido não foi visto"
    );
    eprintln!(
        "programa proibido visto em {} ms",
        inicio.elapsed().as_millis()
    );

    // Site proibido: consulta de nome capturada pelo filtro BPF.
    consultar("chat.atalaia-e2e.example");
    assert!(
        esperar(10, || tem("site_bloqueado")),
        "a consulta ao site proibido não foi vista"
    );

    // App do aluno numa tela X11 falsa: conecta no canal e pede autorização para enviar a captura.
    let tela = ":97";
    let _xvfb = Filho(
        Command::new("Xvfb")
            .args([tela, "-screen", "0", "1280x800x24", "-nolisten", "tcp"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("Xvfb"),
    );
    std::thread::sleep(Duration::from_millis(800));
    let _app = Filho(
        Command::new(&app)
            .arg("--agente")
            .env("DISPLAY", tela)
            .env("ATALAIA_CANAL_SESSAO", &canal)
            .env("SLINT_BACKEND", "winit-software")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    assert!(
        esperar(15, || central.maquinas()[0].resumo["auxiliar"] == true),
        "o app do aluno não conectou"
    );
    // Ninguém autoriza na tela falsa: a prévia expira e nenhuma imagem chega à mesa.
    // O envio dos mesmos bytes da prévia é conferido nos testes de atalaia-sessao/captura.
    assert!(maquina.recursos.iter().any(|r| r == "captura_consentida"));
    assert!(central.capturar_tela(&maquina.id).is_err(), "enviou imagem sem consentimento");
    let janela = central.maquinas()[0].resumo["janela"].clone();
    eprintln!("janela em foco: {janela}");
    assert!(
        !tem("auxiliar_falso"),
        "o app instalado foi tratado como falso"
    );

    // Consumo do núcleo numa avaliação com tráfego de verdade (download e acessos HTTPS).
    // ATALAIA_MEDIR=1: com download e acessos HTTPS; ATALAIA_MEDIR=parado: a máquina parada na prova.
    let medir = std::env::var("ATALAIA_MEDIR").unwrap_or_default();
    if medir == "1" || medir == "parado" {
        let ticks = || -> u64 {
            let stat =
                std::fs::read_to_string(format!("/proc/{pid_nucleo}/stat")).unwrap_or_default();
            let campos: Vec<&str> = stat
                .rsplit(") ")
                .next()
                .unwrap_or("")
                .split_whitespace()
                .collect();
            campos
                .get(11)
                .and_then(|u| u.parse::<u64>().ok())
                .unwrap_or(0)
                + campos
                    .get(12)
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0)
        };
        // CPU de cada thread (os detectores têm nome), para achar quem pesa.
        let por_thread = || -> std::collections::BTreeMap<String, u64> {
            let mut m = std::collections::BTreeMap::new();
            for t in std::fs::read_dir(format!("/proc/{pid_nucleo}/task"))
                .into_iter()
                .flatten()
                .flatten()
            {
                let stat = std::fs::read_to_string(t.path().join("stat")).unwrap_or_default();
                let nome = stat
                    .split('(')
                    .nth(1)
                    .and_then(|r| r.split(')').next())
                    .unwrap_or("?")
                    .to_string();
                let c: Vec<&str> = stat
                    .rsplit(") ")
                    .next()
                    .unwrap_or("")
                    .split_whitespace()
                    .collect();
                let t = c.get(11).and_then(|u| u.parse::<u64>().ok()).unwrap_or(0)
                    + c.get(12).and_then(|u| u.parse::<u64>().ok()).unwrap_or(0);
                *m.entry(nome).or_insert(0) += t;
            }
            m
        };
        let threads_antes = por_thread();
        let (antes, inicio) = (ticks(), Instant::now());
        let script = if medir == "parado" {
            "sleep 30"
        } else {
            "curl -s -o /dev/null --max-time 25 https://speed.cloudflare.com/__down?bytes=200000000 & \
             for i in $(seq 1 20); do curl -s -o /dev/null --max-time 3 https://example.com/; sleep 1; done; wait"
        };
        let mut trafego = Command::new("sh")
            .args(["-c", script])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_secs(30));
        let _ = trafego.kill();
        let segundos = inicio.elapsed().as_secs_f64();
        for (nome, t) in por_thread() {
            let gasto = t.saturating_sub(*threads_antes.get(&nome).unwrap_or(&0));
            if gasto > 0 {
                eprintln!(
                    "  thread {nome}: {:.2} %",
                    gasto as f64 / 100.0 / segundos * 100.0
                );
            }
        }
        let cpu = (ticks() - antes) as f64 / 100.0 / segundos * 100.0;
        let status =
            std::fs::read_to_string(format!("/proc/{pid_nucleo}/status")).unwrap_or_default();
        let campo = |nome: &str| {
            status
                .lines()
                .find(|l| l.starts_with(nome))
                .map(|l| {
                    l.split_whitespace()
                        .nth(1)
                        .unwrap_or("0")
                        .parse::<u64>()
                        .unwrap_or(0)
                        / 1024
                })
                .unwrap_or(0)
        };
        eprintln!("núcleo em {segundos:.0} s de avaliação ({}): CPU {cpu:.2} %, memória residente {} MiB (privada {} MiB)",
                  if medir == "parado" { "máquina parada" } else { "download e acessos HTTPS" }, campo("VmRSS:"), campo("RssAnon:"));
    }

    central.encerrar_sessao().unwrap();
    assert!(
        esperar(10, || central.maquinas()[0].resumo["em_sessao"] != true),
        "agente não saiu da sessão"
    );
    central.parar();
    let _ = std::fs::remove_dir_all(&pasta);
}

extern "C" {
    #[link_name = "geteuid"]
    fn libc_geteuid() -> u32;
}
