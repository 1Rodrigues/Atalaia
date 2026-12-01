//! O agente de verdade (`agente/`, Rust) conversando com a central em Rust.
//!
//! Precisa do executável do agente: `cargo build --manifest-path agente/Cargo.toml`. Sem ele o
//! teste avisa e passa sem rodar. No Linux o agente usa a camada de desenvolvimento (processos
//! pelo `/proc`): o que se confere aqui é o que é igual nos dois sistemas — pareamento, TLS com
//! certificado fixado, sessão, eventos, comandos, pausa e queda.

use atalaia_central::{Central, Configuracao, NovaSessao, Situacao};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn agente() -> Option<PathBuf> {
    if let Some(caminho) = std::env::var_os("ATALAIA_AGENTE_TESTE") {
        return Some(caminho.into());
    }
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../agente/target");
    let nome = if cfg!(windows) {
        "atalaia-agente.exe"
    } else {
        "atalaia-agente"
    };
    ["release", "debug"]
        .iter()
        .map(|perfil| raiz.join(perfil).join(nome))
        .find(|c| c.exists())
}

fn pasta_temporaria(nome: &str) -> PathBuf {
    let pasta = std::env::temp_dir().join(format!("atalaia-teste-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    std::fs::create_dir_all(&pasta).unwrap();
    pasta
}

fn esperar(segundos: u64, mut condicao: impl FnMut() -> bool) -> bool {
    let limite = Instant::now() + Duration::from_secs(segundos);
    while Instant::now() < limite {
        if condicao() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

struct Agente(Child);

impl Drop for Agente {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

// No Windows o agente em console precisa de ETW e da sessão do usuário: fica para a banca.
#[test]
#[cfg_attr(not(unix), ignore)]
fn avaliacao_completa_com_o_agente_de_verdade() {
    let Some(executavel) = agente() else {
        eprintln!(
            "agente não compilado: teste pulado (cargo build --manifest-path agente/Cargo.toml)"
        );
        return;
    };
    let pasta = pasta_temporaria("central");
    let central = Central::iniciar(Configuracao {
        pasta: pasta.join("painel"),
        porta_agentes: 0,
        porta_descoberta: None,
        laboratorio: None,
    })
    .expect("central");

    // Instalação: o agente recebe o código mostrado pelo painel.
    let dados = pasta.join("agente");
    let ambiente = |c: &mut Command| {
        c.env("ATALAIA_DADOS", &dados)
            .env("HOME", pasta.join("casa"))
            .stdout(Stdio::null())
            .stderr(Stdio::null());
    };
    let mut configurar = Command::new(&executavel);
    configurar.args([
        "configurar",
        "--codigo",
        &central.codigo_pareamento(),
        "--painel",
        &format!("127.0.0.1:{}", central.porta()),
        "--laboratorio",
        "LAB3",
        "--pc",
        "12",
    ]);
    ambiente(&mut configurar);
    assert!(
        configurar.status().unwrap().success(),
        "configurar o agente"
    );
    let mut nucleo = Command::new(&executavel);
    nucleo.args(["nucleo", "--console"]);
    ambiente(&mut nucleo);
    let processo = Agente(nucleo.spawn().unwrap());

    assert!(
        esperar(15, || central.maquinas().iter().any(|m| m.conectada)),
        "agente não conectou"
    );
    let maquina = central.maquinas().remove(0);
    assert_eq!(maquina.situacao, Situacao::Normal);
    assert!(
        maquina.resumo["usuario"].is_null(),
        "conexão sem avaliação expôs o usuário"
    );
    // Mais de um ciclo de sinal: também precisa continuar sem identidade fora da sessão.
    std::thread::sleep(Duration::from_millis(2300));
    let ociosa = central.maquinas().remove(0);
    assert!(ociosa.resumo["usuario"].is_null());
    assert!(ociosa.resumo["janela"].is_null());
    assert_eq!(
        maquina.local,
        Some(("LAB3".to_string(), 12)),
        "lugar da instalação"
    );
    assert!(
        maquina.versao.starts_with("0."),
        "versão {}",
        maquina.versao
    );

    // Avaliação com um "assistente de IA" na lista.
    let mut politica = atalaia_central::politica::padrao();
    politica["processos"]["ia"] = json!(["ollama-de-teste"]);
    let sessao = central
        .iniciar_sessao(NovaSessao {
            nome: "Prova de POO".into(),
            turma: "TADS 2".into(),
            professor: "Prof".into(),
            duracao_min: 60,
            politica,
            lista: [("20231234".to_string(), "Ana Lima".to_string())].into(),
        })
        .unwrap();
    let em_sessao = |central: &Central| central.maquinas()[0].resumo["em_sessao"] == true;
    assert!(
        esperar(10, || em_sessao(&central)),
        "agente não entrou na sessão"
    );

    // Programa proibido aberto: alerta e máquina em alerta.
    let falso = pasta.join("ollama-de-teste");
    std::fs::copy("/bin/sleep", &falso).unwrap();
    let mut programa = Command::new(&falso).arg("20").spawn().unwrap();
    let alertou = esperar(15, || {
        central
            .eventos(&sessao.id)
            .unwrap()
            .iter()
            .any(|e| e.tipo == "processo_bloqueado" && e.gravidade == "alerta")
    });
    let _ = programa.kill();
    let _ = programa.wait();
    assert!(alertou, "o programa proibido não gerou alerta");
    assert_eq!(central.maquinas()[0].situacao, Situacao::Alerta);
    central.marcar_vistos(&maquina.id).unwrap();
    assert_eq!(central.maquinas()[0].situacao, Situacao::Normal);

    // O agente informa a conta logada. Conta que não é matrícula (a do teste, ou a genérica do
    // laboratório) não vira estudante: o app do aluno pede a matrícula.
    let usuario = std::env::var("USER").unwrap_or_default();
    assert!(
        esperar(10, || central.maquinas()[0].resumo["usuario"]
            == usuario.as_str()),
        "conta logada não chegou"
    );
    if !atalaia_central::parece_matricula(&usuario) {
        assert!(
            !central
                .eventos(&sessao.id)
                .unwrap()
                .iter()
                .any(|e| e.tipo == "identificacao"),
            "conta genérica identificada como estudante"
        );
    }

    // Comando com resposta.
    let processos = central.listar_processos(&maquina.id);
    assert_eq!(processos["ok"], true, "{processos}");
    // Comando que precisa do app do aluno, que não está aberto neste teste: recusado com o motivo.
    assert_eq!(central.abas(&maquina.id)["ok"], false);

    // O professor encerra um programa do aluno; o pid 1 (do sistema) é recusado.
    let recursos = central.maquinas()[0].recursos.clone();
    assert!(
        recursos.iter().any(|r| r == "encerrar"),
        "recursos: {recursos:?}"
    );
    let qualquer = pasta.join("programa-qualquer");
    std::fs::copy("/bin/sleep", &qualquer).unwrap();
    let mut alvo = Command::new(&qualquer).arg("30").spawn().unwrap();
    let resposta = central.encerrar_processo(&maquina.id, alvo.id());
    assert_eq!(resposta["ok"], true, "{resposta}");
    assert!(
        esperar(5, || alvo.try_wait().ok().flatten().is_some()),
        "o programa não foi encerrado"
    );
    assert_eq!(
        central.encerrar_processo(&maquina.id, 1)["ok"],
        false,
        "encerrou o pid 1"
    );
    assert!(
        esperar(10, || central.eventos(&sessao.id).unwrap().iter().any(
            |e| e.tipo == "processo_encerrado" && e.detalhes["motivo"] == "professor"
        )),
        "sem evento de encerramento"
    );

    // Pausa: não encerra a sessão no agente.
    central.pausar().unwrap();
    std::thread::sleep(Duration::from_secs(3));
    assert!(em_sessao(&central), "a pausa encerrou a sessão no agente");
    central.retomar().unwrap();
    central.mais_tempo(10).unwrap();
    assert!(central.sessao().unwrap().duracao_min == 70);

    // Fim da avaliação.
    central.encerrar_sessao().unwrap();
    assert!(
        esperar(10, || !em_sessao(&central)),
        "agente não saiu da sessão"
    );
    assert!(
        central.maquinas()[0].resumo["usuario"].is_null(),
        "identidade ainda enviada depois do fim"
    );
    assert!(central.maquinas()[0].resumo["janela"].is_null());
    let integridade = central.verificar_integridade(&sessao.id).unwrap();
    assert!(
        integridade.integro && integridade.total >= 5,
        "{integridade:?}"
    );

    // Agente derrubado: a máquina fica desconectada.
    drop(processo);
    assert!(
        esperar(12, || central.maquinas()[0].situacao
            == Situacao::Desconectada),
        "queda não percebida"
    );

    central.parar();
    let _ = std::fs::remove_dir_all(&pasta);
}

#[test]
#[cfg_attr(not(unix), ignore)]
fn codigo_de_outro_laboratorio_e_recusado() {
    let Some(executavel) = agente() else { return };
    let pasta = pasta_temporaria("recusa");
    let central = Central::iniciar(Configuracao {
        pasta: pasta.join("painel"),
        porta_agentes: 0,
        porta_descoberta: None,
        laboratorio: None,
    })
    .unwrap();
    // Outra central (outro segredo e outro certificado), mas o agente aponta para a primeira.
    let outra = Central::iniciar(Configuracao {
        pasta: pasta.join("outra"),
        porta_agentes: 0,
        porta_descoberta: None,
        laboratorio: None,
    })
    .unwrap();
    let dados = pasta.join("agente");
    let status = Command::new(&executavel)
        .args([
            "configurar",
            "--codigo",
            &outra.codigo_pareamento(),
            "--painel",
            &format!("127.0.0.1:{}", central.porta()),
        ])
        .env("ATALAIA_DADOS", &dados)
        .env("HOME", pasta.join("casa"))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
    let _agente = Agente(
        Command::new(&executavel)
            .args(["nucleo", "--console"])
            .env("ATALAIA_DADOS", &dados)
            .env("HOME", pasta.join("casa"))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    std::thread::sleep(Duration::from_secs(5));
    assert!(
        central.maquinas().is_empty(),
        "agente de outro laboratório entrou"
    );
    let _ = std::fs::remove_dir_all(&pasta);
}

/// Mesa de um laboratório: um PC instalado em outro laboratório não entra, mesmo com o código
/// desta mesa; um do mesmo laboratório entra.
#[test]
#[cfg_attr(not(unix), ignore)]
fn mesa_do_laboratorio_so_aceita_os_pcs_dele() {
    let Some(executavel) = agente() else {
        eprintln!(
            "agente não compilado: teste pulado (cargo build --manifest-path agente/Cargo.toml)"
        );
        return;
    };
    let pasta = pasta_temporaria("mesa-do-lab");
    let central = Central::iniciar(Configuracao {
        pasta: pasta.join("painel"),
        porta_agentes: 0,
        porta_descoberta: None,
        laboratorio: Some("lab03".into()),
    })
    .expect("central");
    let rodar = |nome: &str, laboratorio: &str| -> Agente {
        let dados = pasta.join(nome);
        let ambiente = |c: &mut Command| {
            c.env("ATALAIA_DADOS", &dados)
                .env("HOME", pasta.join("casa"))
                .env("HOSTNAME", nome)
                .stdout(Stdio::null())
                .stderr(Stdio::null());
        };
        let mut configurar = Command::new(&executavel);
        configurar.args([
            "configurar",
            "--codigo",
            &central.codigo_pareamento(),
            "--painel",
            &format!("127.0.0.1:{}", central.porta()),
            "--laboratorio",
            laboratorio,
            "--pc",
            "4",
        ]);
        ambiente(&mut configurar);
        assert!(
            configurar.status().unwrap().success(),
            "configurar o agente"
        );
        let mut nucleo = Command::new(&executavel);
        nucleo.args(["nucleo", "--console"]);
        ambiente(&mut nucleo);
        Agente(nucleo.spawn().unwrap())
    };
    let _de_fora = rodar("pc-lab01", "LAB01");
    let _de_dentro = rodar("pc-lab03", "LAB03");
    assert!(
        esperar(15, || central.maquinas().iter().any(|m| m.conectada)),
        "o PC do LAB03 não conectou"
    );
    std::thread::sleep(Duration::from_secs(3));
    let maquinas = central.maquinas();
    assert_eq!(
        maquinas.len(),
        1,
        "só o PC do LAB03 entra: {:?}",
        maquinas.iter().map(|m| m.local.clone()).collect::<Vec<_>>()
    );
    assert_eq!(maquinas[0].local, Some(("LAB03".to_string(), 4)));
}
