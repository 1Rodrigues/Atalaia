//! Sessão de exemplo (`ATALAIA_SESSAO_SIMULADA=1`): solta uma sequência de novidades com
//! intervalos, para desenvolver e demonstrar o app do aluno sem o agente. O que o aluno faz é
//! escrito no stderr e algumas ações têm resposta (chamar → atendido depois de 4 s).

use crate::{DoAluno, ParaTela, Sessao};
use std::sync::mpsc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn conectar() -> Sessao {
    let (para_tela, recebe_tela) = mpsc::channel();
    let (do_aluno, recebe_aluno) = mpsc::channel::<DoAluno>();
    let agora = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or_default();
    let sessao = |estado: &str| ParaTela::Sessao {
        estado: estado.into(),
        disciplina: "Programação Orientada a Objetos".into(),
        turma: "TADS 2º período".into(),
        professor: "Prof. Demonstração".into(),
        inicio: agora,
        limite: Some(agora + 90.0 * 60.0),
        permitidos: vec![
            "classroom.google.com".into(),
            "docs.python.org".into(),
            "developer.mozilla.org".into(),
        ],
    };
    let roteiro: Vec<(u64, ParaTela)> = vec![
        (0, sessao("iniciada")),
        (
            0,
            ParaTela::Aluno {
                matricula: "20231094040001".into(),
                nome: "Ana Lima".into(),
            },
        ),
        (
            20,
            ParaTela::Mensagem {
                texto: "Faltam 30 minutos.".into(),
                de: "Prof. Demonstração".into(),
            },
        ),
        (
            35,
            ParaTela::SiteBloqueado {
                dominio: "chatgpt.com".into(),
            },
        ),
        (50, sessao("pausada")),
        (
            50,
            ParaTela::BloquearTela {
                bloquear: true,
                texto: "Avaliação pausada".into(),
            },
        ),
        (58, sessao("iniciada")),
        (
            58,
            ParaTela::BloquearTela {
                bloquear: false,
                texto: String::new(),
            },
        ),
    ];

    // Roteiro: cada novidade no seu segundo.
    let tela = para_tela.clone();
    std::thread::spawn(move || {
        let mut decorrido = 0;
        for (segundo, novidade) in roteiro {
            if segundo > decorrido {
                std::thread::sleep(Duration::from_secs(segundo - decorrido));
                decorrido = segundo;
            }
            if tela.send(novidade).is_err() {
                return;
            }
        }
    });

    // Respostas ao que o aluno faz.
    std::thread::spawn(move || {
        for acao in recebe_aluno {
            eprintln!("[sessão simulada] aluno: {}", acao.codigo());
            if let DoAluno::Identificar { matricula } = &acao {
                let _ = para_tela.send(ParaTela::Aluno {
                    matricula: matricula.clone(),
                    nome: String::new(),
                });
            }
            if acao == DoAluno::Chamar {
                let tela = para_tela.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(4));
                    let _ = tela.send(ParaTela::ChamadoAtendido);
                });
            }
        }
    });

    Sessao::nova(recebe_tela, do_aluno)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn comeca_pela_sessao_e_pelo_aluno() {
        let s = conectar();
        std::thread::sleep(Duration::from_millis(100));
        assert!(
            matches!(s.proxima(), Some(ParaTela::Sessao { estado, .. }) if estado == "iniciada")
        );
        assert!(matches!(s.proxima(), Some(ParaTela::Aluno { .. })));
        assert_eq!(s.proxima(), None);
        s.enviar(DoAluno::Ciente);
    }
}
