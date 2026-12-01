//! Diários do SUAP → turmas do painel.
//!
//! O formato segue a resposta real de `/api/ensino/meus-diarios/` (tipos em `atalaia_suap`):
//! uma entrada de horário por aula de 45 minutos com o dia por extenso, a sala em
//! `locais_de_aula` e os alunos em `participantes`.

use atalaia_core::model::{Aluno, Turma};
use atalaia_suap::{self as suap, Diario};

/// Turmas montadas a partir dos diários: as que têm aula hoje e as demais (para "Outra turma").
pub struct DoSuap {
    pub hoje: Vec<Turma>,
    pub outras: Vec<Turma>,
}

/// `dia`: dia da semana de hoje, 0 = domingo. `lab_da_mesa`: o prefixo gravado na mesa
/// ("LAB03"); as turmas desse laboratório aparecem primeiro entre as que começam juntas.
/// `sala_da_mesa`: o nome desse laboratório, para os diários sem sala no SUAP (em Pau dos
/// Ferros, `locais_de_aula` costuma vir vazio).
pub fn turmas(
    diarios: &[Diario],
    professor: &str,
    dia: u32,
    lab_da_mesa: Option<&str>,
    sala_da_mesa: Option<&str>,
) -> DoSuap {
    let numero_da_mesa: Option<u32> = lab_da_mesa.and_then(|l| {
        l.chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .ok()
    });
    let mut hoje: Vec<(u32, bool, Turma)> = Vec::new();
    let mut outras: Vec<Turma> = Vec::new();
    for d in diarios {
        let blocos = suap::blocos(&d.horarios, dia);
        let no_lab = numero_da_mesa.is_some()
            && d.locais
                .iter()
                .any(|l| suap::numero_da_sala(l) == numero_da_mesa);
        match blocos.first() {
            Some(&(inicio, fim)) => {
                let horario = blocos
                    .iter()
                    .map(|&(a, b)| format!("{} às {}", suap::hora(a), suap::hora(b)))
                    .collect::<Vec<_>>()
                    .join(" e ");
                hoje.push((
                    inicio,
                    !no_lab,
                    turma(d, professor, horario, fim - inicio, sala_da_mesa),
                ));
            }
            None => outras.push(turma(
                d,
                professor,
                semana(d),
                duracao_tipica(d),
                sala_da_mesa,
            )),
        }
    }
    hoje.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    outras.sort_by(|a, b| a.disciplina.cmp(&b.disciplina));
    DoSuap {
        hoje: hoje.into_iter().map(|(_, _, t)| t).collect(),
        outras,
    }
}

fn turma(
    d: &Diario,
    professor: &str,
    horario: String,
    duracao_min: u32,
    sala_da_mesa: Option<&str>,
) -> Turma {
    let (codigo, disciplina, nivel) = suap::componente(&d.componente);
    let disciplina = if disciplina.is_empty() {
        format!("Diário {}", d.id)
    } else {
        disciplina
    };
    let curso = if nivel.is_empty() {
        "Diário do SUAP".to_string()
    } else {
        nivel
    };
    let alunos = d
        .participantes
        .iter()
        .flatten()
        .map(|p| Aluno {
            matricula: p.matricula.clone(),
            nome: p.nome.clone(),
            curso: curso.clone(),
            matiz: matiz(&p.matricula, &p.nome),
        })
        .collect::<Vec<_>>();
    Turma {
        // Sem a lista na resposta do SUAP, a turma não inventa alunos: a presença conta quem entrou.
        alunos_esperados: d.participantes.as_ref().map(Vec::len),
        lista_simulada: false,
        codigo: if codigo.is_empty() {
            format!("Diário {}", d.id)
        } else {
            format!("{codigo} · diário {}", d.id)
        },
        sigla: suap::sigla(&disciplina),
        disciplina,
        curso,
        professor: professor.to_string(),
        horario,
        laboratorio: d
            .locais
            .first()
            .map(|l| suap::sala(l))
            .filter(|s| !s.is_empty())
            .or_else(|| sala_da_mesa.map(str::to_string))
            .unwrap_or_else(|| "Sala não informada".into()),
        duracao_min: duracao_min.clamp(30, 300),
        alunos,
    }
}

/// Os dias e horários da semana: "Segunda 07:00 às 08:30 · Quarta 07:00 às 08:30".
fn semana(d: &Diario) -> String {
    let partes: Vec<String> = (0..7)
        .filter_map(|dia| {
            let b = suap::blocos(&d.horarios, dia);
            (!b.is_empty()).then(|| {
                let h = b
                    .iter()
                    .map(|&(a, f)| format!("{} às {}", suap::hora(a), suap::hora(f)))
                    .collect::<Vec<_>>()
                    .join(" e ");
                format!("{} {h}", suap::nome_do_dia(dia))
            })
        })
        .collect();
    if partes.is_empty() {
        "Sem horário no SUAP".into()
    } else {
        partes.join(" · ")
    }
}

/// Duração do primeiro bloco da semana, ou 90 minutos sem horário.
fn duracao_tipica(d: &Diario) -> u32 {
    (0..7)
        .find_map(|dia| suap::blocos(&d.horarios, dia).first().map(|&(a, b)| b - a))
        .unwrap_or(90)
}

/// Cor do avatar estável por aluno (a mesma em todas as avaliações).
fn matiz(matricula: &str, nome: &str) -> u16 {
    let chave = if matricula.is_empty() {
        nome
    } else {
        matricula
    };
    (chave
        .bytes()
        .fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32))
        % 360) as u16
}

#[cfg(test)]
mod testes {
    use super::*;
    use atalaia_suap::{Horario, Participante};

    fn diario(
        id: i64,
        componente: &str,
        local: &str,
        horarios: &[(&str, &str)],
        alunos: usize,
    ) -> Diario {
        Diario {
            id,
            ano_letivo: 73,
            periodo_letivo: 2,
            componente: componente.into(),
            locais: vec![local.into()],
            horarios: horarios
                .iter()
                .map(|(d, h)| Horario {
                    dia: (*d).into(),
                    horario: (*h).into(),
                })
                .collect(),
            participantes: Some(
                (0..alunos)
                    .map(|i| Participante {
                        nome: format!("Aluno {i}"),
                        matricula: format!("2025109401{i:04}"),
                    })
                    .collect(),
            ),
        }
    }

    #[test]
    fn diarios_viram_turmas_de_hoje_e_outras() {
        let ds = vec![
            diario(
                3,
                "TEC.0003 - Banco de Dados (Curso 405) - Técnico Integrado [60 h/80 Aulas]",
                "Laboratório 01 - DIAREN (PF)",
                &[("Sexta", "13:00 - 13:45"), ("Sexta", "13:45 - 14:30")],
                30,
            ),
            diario(
                1,
                "TEC.0001 - Programação Orientada a Objetos (Curso 405) - Graduação [60 h/80 Aulas]",
                "Laboratório 05 - DIATINF - Informática (CNAT)",
                &[
                    ("Sexta", "16:30 - 17:15"),
                    ("Sexta", "17:15 - 18:00"),
                    ("Terça", "07:00 - 07:45"),
                ],
                23,
            ),
            diario(
                2,
                "TEC.0002 - Estruturas de Dados",
                "Laboratório 03 - DIAREN (PF)",
                &[("Segunda", "07:00 - 07:45"), ("Segunda", "07:45 - 08:30")],
                12,
            ),
            diario(
                4,
                "TEC.0004 - Redes de Computadores",
                "Laboratório 03 - DIAREN (PF)",
                &[("Sexta", "13:00 - 13:45")],
                20,
            ),
        ];
        let t = turmas(
            &ds,
            "Ricardo Andrade",
            5,
            Some("LAB03"),
            Some("Laboratório 03"),
        );
        // Hoje (sexta): pela hora de início; às 13h, a do laboratório desta mesa (03) vem antes.
        assert_eq!(
            t.hoje.iter().map(|x| x.sigla.as_str()).collect::<Vec<_>>(),
            vec!["RC", "BD", "POO"]
        );
        let poo = &t.hoje[2];
        assert_eq!(poo.disciplina, "Programação Orientada a Objetos");
        assert_eq!(poo.curso, "Graduação");
        assert_eq!(poo.horario, "16:30 às 18:00");
        assert_eq!(poo.duracao_min, 90);
        assert_eq!(poo.laboratorio, "Laboratório 05");
        assert_eq!(poo.codigo, "TEC.0001 · diário 1");
        assert_eq!(poo.alunos.len(), 23);
        assert_eq!(poo.alunos[0].matricula, "20251094010000");
        assert_eq!(poo.professor, "Ricardo Andrade");
        // Outras: a de segunda, com o dia por extenso.
        assert_eq!(t.outras.len(), 1);
        assert_eq!(t.outras[0].horario, "Segunda 07:00 às 08:30");
        assert_eq!(t.outras[0].curso, "Diário do SUAP");
    }

    #[test]
    fn diario_sem_horario_nem_alunos_ainda_aparece() {
        let mut d = diario(9, "", "", &[], 0);
        d.participantes = None;
        d.locais.clear();
        let t = turmas(std::slice::from_ref(&d), "P", 1, None, None);
        assert!(t.hoje.is_empty());
        let o = &t.outras[0];
        assert_eq!(
            (
                o.disciplina.as_str(),
                o.horario.as_str(),
                o.laboratorio.as_str(),
                o.alunos.len()
            ),
            ("Diário 9", "Sem horário no SUAP", "Sala não informada", 0)
        );
        // Sem sala no SUAP (o normal em Pau dos Ferros): vale a sala da mesa.
        assert_eq!(
            turmas(&[d], "P", 1, Some("LAB02"), Some("Laboratório 02")).outras[0].laboratorio,
            "Laboratório 02"
        );
        assert_eq!(matiz("20251094010001", "A"), matiz("20251094010001", "B"));
    }
}
