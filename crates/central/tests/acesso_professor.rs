//! A matrícula autenticada controla o histórico, independentemente da conta Windows da instalação.
use atalaia_central::{Central, Configuracao, NovaSessao};
use serde_json::json;

#[test]
fn historico_e_comandos_pertencem_a_matricula_autenticada() {
    let pasta = std::env::temp_dir().join(format!("atalaia-acesso-professor-{}", std::process::id()));
    std::fs::create_dir_all(&pasta).unwrap();
    let cfg = Configuracao { pasta: pasta.clone(), porta_agentes: 0, porta_descoberta: None, laboratorio: None };
    let central = Central::iniciar(cfg).unwrap();
    let nova = || NovaSessao { nome: "Prova".into(), turma: "Turma".into(), professor: "Mesmo nome".into(),
        duracao_min: 60, politica: json!({}), lista: Default::default() };
    central.bloquear_acesso();
    assert!(central.iniciar_sessao(nova()).is_err());
    for matricula in ["20251094040004", "123456", "12345678", "123456a"] {
        assert!(central.autorizar_professor(matricula).is_err());
        assert!(central.iniciar_sessao(nova()).is_err());
    }
    central.autorizar_professor("1234567").unwrap();
    let sessao = central.iniciar_sessao(nova()).unwrap();
    assert!(central.eventos(&sessao.id).is_ok());
    central.bloquear_acesso();
    assert!(central.sessoes().unwrap().is_empty());
    assert!(central.eventos(&sessao.id).is_err());
    central.autorizar_professor("7654321").unwrap();
    assert!(central.sessao().is_none());
    assert!(central.encerrar_sessao().is_err());
    assert!(central.pausar().is_err());
    assert!(!central.cancelar_prova("pc1", "Aluno"));
    assert!(central.eventos(&sessao.id).is_err());
    assert!(central.verificar_integridade(&sessao.id).is_err());
    assert!(central.apagar_sessao(&sessao.id).is_err());
    central.autorizar_professor("1234567").unwrap();
    central.encerrar_sessao().unwrap();
    assert_eq!(central.sessoes().unwrap().len(), 1);
    central.autorizar_entrada_local();
    assert!(central.sessoes().unwrap().is_empty());
    assert!(central.eventos(&sessao.id).is_err());
    let local = central.iniciar_sessao(nova()).unwrap();
    central.encerrar_sessao().unwrap();
    assert!(central.eventos(&local.id).is_ok());
    central.autorizar_professor("1234567").unwrap();
    assert!(central.eventos(&local.id).is_err());
    assert_eq!(central.sessoes().unwrap().len(), 1);
    central.parar();
    drop(central);
    // O vigia acorda a cada segundo e pode ainda segurar o SQLite no Windows.
    let limite = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        match std::fs::remove_dir_all(&pasta) {
            Ok(()) => break,
            Err(erro) if erro.kind() == std::io::ErrorKind::NotFound => break,
            Err(_) if std::time::Instant::now() < limite => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(erro) => panic!("não foi possível limpar o banco temporário: {erro}"),
        }
    }
}
