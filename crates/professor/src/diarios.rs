//! Entrada com o SUAP: quem pode usar o painel e as turmas que vêm dos diários do professor.
//!
//! Só conta de servidor entra. As turmas são os diários que o SUAP devolveu: os que têm aula no
//! dia de hoje (ou cujo horário não deu para ler) ficam em "Turmas de hoje"; os outros, em
//! "Outra turma". Sem diário, a lista fica vazia e o professor cria a turma à mão. Nada é
//! inventado: o que o diário não traz (lista de alunos, curso) fica vazio.

use atalaia_core::{Aluno, Turma};
use atalaia_suap::{Coleta, Diario};
use chrono::Weekday;

/// O que fazer com quem acabou de entrar no SUAP.
#[derive(Debug)]
pub enum Entrada {
    /// Conta que não é de servidor (aluno, por exemplo): o painel é só para professores.
    Recusada,
    /// Professor: as turmas de hoje e os outros diários (reposição, segunda chamada).
    Professor { hoje: Vec<Turma>, outras: Vec<Turma> },
}

pub fn entrada(c: &Coleta, hoje: Weekday) -> Entrada {
    if !c.servidor() {
        return Entrada::Recusada;
    }
    let (mut de_hoje, mut outras) = (Vec::new(), Vec::new());
    for d in &c.diarios {
        let dias = dias_de_aula(d);
        let turma = turma_do_diario(d, &c.nome);
        if dias.is_empty() || dias.contains(&hoje) {
            de_hoje.push(turma);
        } else {
            outras.push(turma);
        }
    }
    Entrada::Professor { hoje: de_hoje, outras }
}

/// Os dias da semana em que o diário tem aula. Vazio quando o horário não traz o dia num formato
/// conhecido ("Seg 07:00 - 08:30", "Segunda", ou o código do SUAP "2M12").
pub fn dias_de_aula(d: &Diario) -> Vec<Weekday> {
    let mut dias: Vec<Weekday> = d.horarios.iter().filter_map(|h| dia(h)).collect();
    dias.dedup();
    dias
}

fn dia(texto: &str) -> Option<Weekday> {
    let t = texto.to_lowercase().replace('á', "a");
    for token in t.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()) {
        let nome = [
            ("seg", Weekday::Mon), ("ter", Weekday::Tue), ("qua", Weekday::Wed), ("qui", Weekday::Thu),
            ("sex", Weekday::Fri), ("sab", Weekday::Sat), ("dom", Weekday::Sun),
        ];
        if let Some((_, d)) = nome.iter().find(|(p, _)| token.starts_with(p)) {
            return Some(*d);
        }
        // Código do SUAP: dígito do dia (1 domingo, 2 segunda… 7 sábado) e o turno (M, T, N).
        let mut letras = token.chars();
        if let Some(n) = letras.next().and_then(|c| c.to_digit(10)) {
            let turno = letras.next();
            if (1..=7).contains(&n) && (turno.is_none() || matches!(turno, Some('m' | 't' | 'n'))) {
                return Some([Weekday::Sun, Weekday::Mon, Weekday::Tue, Weekday::Wed, Weekday::Thu, Weekday::Fri, Weekday::Sat][n as usize - 1]);
            }
        }
    }
    None
}

/// Turma do painel a partir de um diário: o componente vira código e disciplina, o primeiro local
/// vira o laboratório e os participantes com matrícula viram a lista da turma.
pub fn turma_do_diario(d: &Diario, professor: &str) -> Turma {
    let (codigo, disciplina) = match d.componente.split_once(" - ") {
        Some((codigo, nome)) if !nome.trim().is_empty() => (codigo.trim().to_string(), nome.trim().to_string()),
        _ => (String::new(), d.componente.trim().to_string()),
    };
    let disciplina = if disciplina.is_empty() { format!("Diário {}", d.id) } else { disciplina };
    let horarios: Vec<String> = d.horarios.iter().take(2).map(|h| h.replace(" - ", " às ")).collect();
    let alunos = d
        .alunos
        .iter()
        .map(|(matricula, nome)| Aluno {
            matricula: matricula.clone(),
            nome: nome.clone(),
            curso: String::new(),
            matiz: (matricula.bytes().fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) % 360) as u16,
        })
        .collect();
    Turma {
        codigo: if codigo.is_empty() { format!("SUAP.{}", d.id) } else { codigo },
        lista_simulada: false,
        alunos_esperados: None,
        sigla: sigla(&disciplina),
        disciplina,
        curso: if d.ano_letivo > 0 { format!("Diário {} · {}.{}", d.id, d.ano_letivo, d.periodo_letivo) } else { format!("Diário {}", d.id) },
        professor: professor.to_string(),
        horario: horarios.join(" · "),
        laboratorio: d.locais.first().cloned().unwrap_or_default(),
        duracao_min: d.horarios.first().and_then(|h| duracao(h)).unwrap_or(90),
        alunos,
    }
}

/// "Programação Orientada a Objetos" → "POO".
fn sigla(disciplina: &str) -> String {
    const MINUSCULAS: [&str; 12] = ["a", "o", "e", "de", "da", "do", "das", "dos", "em", "para", "com", "à"];
    let iniciais: String = disciplina
        .split_whitespace()
        .filter(|p| !MINUSCULAS.contains(&p.to_lowercase().as_str()))
        .filter_map(|p| p.chars().find(|c| c.is_alphanumeric()))
        .flat_map(char::to_uppercase)
        .take(6)
        .collect();
    if iniciais.chars().count() >= 2 {
        iniciais
    } else {
        disciplina.chars().filter(|c| c.is_alphanumeric()).take(4).flat_map(char::to_uppercase).collect()
    }
}

/// Minutos entre as duas horas de "Seg 07:00 - 08:30".
fn duracao(horario: &str) -> Option<u32> {
    let horas: Vec<u32> = horario
        .split(|c: char| !(c.is_ascii_digit() || c == ':'))
        .filter_map(|t| {
            let (h, m) = t.split_once(':')?;
            Some(h.parse::<u32>().ok()? * 60 + m.parse::<u32>().ok()?)
        })
        .collect();
    match horas.as_slice() {
        [inicio, fim, ..] if fim > inicio => Some((fim - inicio).clamp(15, 300)),
        _ => None,
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use atalaia_suap::Vinculo;

    fn coleta(servidor: bool, diarios: Vec<Diario>) -> Coleta {
        Coleta {
            nome: "Maria Souza".into(),
            tipo_usuario: if servidor { "Servidor".into() } else { "Aluno".into() },
            vinculos: vec![Vinculo { tipo: if servidor { "Servidor".into() } else { "Aluno".into() }, categoria: String::new(), cargo: String::new(), campus: "PF".into() }],
            diarios,
            chamadas: Vec::new(),
        }
    }

    fn diario(id: i64, horario: &str) -> Diario {
        Diario {
            id,
            ano_letivo: 2026,
            periodo_letivo: 2,
            componente: "TEC.0001 - Programação Orientada a Objetos".into(),
            locais: vec!["Laboratório 03".into()],
            horarios: vec![horario.into()],
            participantes: Some(1),
            alunos: vec![("20251094010001".into(), "Ana Lima".into())],
        }
    }

    #[test]
    fn conta_que_nao_e_de_servidor_e_recusada() {
        assert!(matches!(entrada(&coleta(false, vec![diario(1, "Seg 07:00 - 08:30")]), Weekday::Mon), Entrada::Recusada));
    }

    #[test]
    fn professor_sem_diario_fica_sem_turmas() {
        // Nada de turma de demonstração: a lista vazia leva a "Criar turma".
        match entrada(&coleta(true, Vec::new()), Weekday::Mon) {
            Entrada::Professor { hoje, outras } => assert!(hoje.is_empty() && outras.is_empty()),
            Entrada::Recusada => panic!("professor recusado"),
        }
    }

    #[test]
    fn diarios_do_dia_e_dos_outros_dias() {
        let c = coleta(true, vec![diario(1, "Seg 07:00 - 08:30"), diario(2, "4M12"), diario(3, "")]);
        let Entrada::Professor { hoje, outras } = entrada(&c, Weekday::Mon) else { panic!("professor recusado") };
        // O de segunda e o sem dia legível ficam em hoje; o de quarta, em outras.
        assert_eq!(hoje.len(), 2);
        assert_eq!(outras.len(), 1);
        let t = &hoje[0];
        assert_eq!((t.sigla.as_str(), t.disciplina.as_str(), t.codigo.as_str()), ("POO", "Programação Orientada a Objetos", "TEC.0001"));
        assert_eq!((t.horario.as_str(), t.laboratorio.as_str(), t.duracao_min), ("Seg 07:00 às 08:30", "Laboratório 03", 90));
        assert_eq!(t.professor, "Maria Souza");
        assert_eq!(t.alunos.len(), 1);
        assert_eq!(t.alunos[0].matricula, "20251094010001");
    }

    #[test]
    fn dia_em_varios_formatos() {
        assert_eq!(dia("Sáb 08:00"), Some(Weekday::Sat));
        assert_eq!(dia("Terça-feira"), Some(Weekday::Tue));
        assert_eq!(dia("2M34"), Some(Weekday::Mon));
        assert_eq!(dia("1N12"), Some(Weekday::Sun));
        assert_eq!(dia("07:00 - 08:30"), None);
    }
}
