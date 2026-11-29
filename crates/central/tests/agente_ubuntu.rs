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
    std::fs::copy(executavel("agente/target/debug/atalaia-agente"), &agente).unwrap();
    std::fs::copy(executavel("target/debug/atalaia-aluno"), &app).unwrap();

    let central = Central::iniciar(Configuracao { pasta: pasta.join("painel"), porta_agentes: 0, porta_descoberta: None, laboratorio: None })
        .expect("central");
    let canal = pasta.join("sessao.sock");
    let ambiente = |c: &mut Command| {
        c.env("ATALAIA_DADOS", pasta.join("dados")).env("ATALAIA_CANAL_SESSAO", &canal).env("ATALAIA_SEM_APP", "1")
            .stdout(Stdio::null()).stderr(Stdio::null());
    };
    let mut configurar = Command::new(&agente);
    configurar.args(["configurar", "--codigo", &central.codigo_pareamento(), "--painel", &format!("127.0.0.1:{}", central.porta())]);
    ambiente(&mut configurar);
    assert!(configurar.status().unwrap().success());
    let mut nucleo = Command::new(&agente);
    nucleo.args(["nucleo", "--console"]);
    ambiente(&mut nucleo);
    let _nucleo = Filho(nucleo.spawn().unwrap());
    assert!(esperar(15, || central.maquinas().iter().any(|m| m.conectada)), "agente não conectou");
    let maquina = central.maquinas().remove(0);
    assert!(maquina.recursos.iter().any(|r| r == "captura"), "recursos: {:?}", maquina.recursos);

    let mut politica = atalaia_central::politica::padrao();
    politica["processos"]["ia"] = json!(["ollama-de-teste"]);
    politica["dominios"]["ia"] = json!(["atalaia-e2e.example"]);
    politica["politica_navegador"] = json!(false);
    let sessao = central.iniciar_sessao(NovaSessao {
        nome: "Prova no Ubuntu".into(), turma: "TADS 2".into(), professor: "Prof".into(), duracao_min: 30, politica,
        lista: [("20231234".to_string(), "Ana Lima".to_string())].into(),
    }).unwrap();
    assert!(esperar(10, || central.maquinas()[0].resumo["em_sessao"] == true), "agente não entrou na sessão");
    let tem = |tipo: &str| central.eventos(&sessao.id).unwrap().iter().any(|e| e.tipo == tipo);

    // Processo proibido: chega pelo aviso do kernel.
    let falso = pasta.join("ollama-de-teste");
    std::fs::copy("/bin/sleep", &falso).unwrap();
    let inicio = Instant::now();
    let _programa = Filho(Command::new(&falso).arg("20").spawn().unwrap());
    assert!(esperar(10, || tem("processo_bloqueado")), "o programa proibido não foi visto");
    eprintln!("programa proibido visto em {} ms", inicio.elapsed().as_millis());

    // Site proibido: consulta de nome capturada pelo filtro BPF.
    consultar("chat.atalaia-e2e.example");
    assert!(esperar(10, || tem("site_bloqueado")), "a consulta ao site proibido não foi vista");

    // App do aluno numa tela X11 falsa: conecta no canal e atende a captura.
    let tela = ":97";
    let _xvfb = Filho(Command::new("Xvfb").args([tela, "-screen", "0", "1280x800x24", "-nolisten", "tcp"])
        .stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("Xvfb"));
    std::thread::sleep(Duration::from_millis(800));
    let _app = Filho(Command::new(&app).arg("--agente").env("DISPLAY", tela).env("ATALAIA_CANAL_SESSAO", &canal)
        .env("SLINT_BACKEND", "winit-software").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap());
    assert!(esperar(15, || central.maquinas()[0].resumo["auxiliar"] == true), "o app do aluno não conectou");
    let arquivo = central.capturar_tela(&maquina.id).expect("captura de tela");
    let imagem = std::fs::read(&arquivo).unwrap();
    assert!(imagem.starts_with(&[0xff, 0xd8, 0xff]) && imagem.len() > 1000, "captura sem JPEG");
    eprintln!("captura: {} bytes", imagem.len());
    let janela = central.maquinas()[0].resumo["janela"].clone();
    eprintln!("janela em foco: {janela}");
    assert!(!tem("auxiliar_falso"), "o app instalado foi tratado como falso");

    central.encerrar_sessao().unwrap();
    assert!(esperar(10, || central.maquinas()[0].resumo["em_sessao"] != true), "agente não saiu da sessão");
    central.parar();
    let _ = std::fs::remove_dir_all(&pasta);
}

extern "C" {
    #[link_name = "geteuid"]
    fn libc_geteuid() -> u32;
}
