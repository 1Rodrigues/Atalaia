//! SUAP simulado: professor, turmas de hoje e alunos fictícios.

use crate::model::{Aluno, RegraPrograma, Turma};

pub const PROFESSOR: &str = "Ricardo Andrade";
pub const LABORATORIO: &str = "Laboratório 03";

const NOMES: &[&str] = &[
    "Ana Beatriz Lima", "João Pedro Fernandes", "Maria Eduarda Souza", "Lucas Gabriel Oliveira",
    "Letícia Carvalho", "Gustavo Henrique Nunes", "Beatriz Alves", "Pedro Lucas Rocha",
    "Larissa Medeiros", "Matheus Queiroz", "Júlia Fontes", "Rafael Dantas",
    "Camila Bezerra", "Thiago Moura", "Isabela Pinheiro", "Vinícius Batista",
    "Yasmin Freitas", "Felipe Cavalcanti", "Gabriela Holanda", "Arthur Maia",
    "Sofia Diógenes", "Enzo Gabriel Costa", "Lívia Rêgo", "Davi Lucas Silveira",
    "Manuela Fernandes de Albuquerque Neta", "Caio Augusto", "Alícia Torres", "Bruno Sena",
    "Heloísa Paiva", "Samuel Araújo", "Clara Vasconcelos", "Kauã Ribeiro",
    "Lorena Gurgel", "Miguel Saldanha", "Valentina Brito", "Ícaro Nogueira",
    "Mariana Lopes", "Davi Rebouças", "Ester Fonseca", "Otávio Leite",
    "Rebeca Amaral", "Lu",
];

fn alunos(curso: &str, ano: u32, quantidade: usize, semente: u32) -> Vec<Aluno> {
    (0..quantidade)
        .map(|i| {
            let nome = NOMES[(i + semente as usize * 7) % NOMES.len()];
            let seq = 10_000 + (i as u32 * 37 + semente * 113) % 89_999;
            Aluno {
                matricula: format!("{ano}1094{seq:06}"),
                nome: nome.to_string(),
                curso: curso.to_string(),
                matiz: ((i as u32 * 47 + semente * 31) % 360) as u16,
            }
        })
        .collect()
}

/// Turmas do professor no dia (simulado).
pub fn turmas_de_hoje() -> Vec<Turma> {
    vec![
        Turma {
            codigo: "20262.TADS.2M.POO".into(),
            disciplina: "Programação Orientada a Objetos".into(),
            sigla: "POO".into(),
            curso: "Tecnologia em Análise e Desenvolvimento de Sistemas".into(),
            professor: PROFESSOR.into(),
            horario: "07:00 às 08:30".into(),
            laboratorio: LABORATORIO.into(),
            duracao_min: 90,
            alunos: alunos("TADS", 2025, 38, 0),
        },
        Turma {
            codigo: "20262.INFO.3V.BD".into(),
            disciplina: "Banco de Dados".into(),
            sigla: "BD".into(),
            curso: "Técnico Integrado em Informática".into(),
            professor: PROFESSOR.into(),
            horario: "10:20 às 11:50".into(),
            laboratorio: LABORATORIO.into(),
            duracao_min: 90,
            alunos: alunos("Informática", 2024, 42, 1),
        },
        Turma {
            codigo: "20262.TADS.3N.ED".into(),
            disciplina: "Estruturas de Dados".into(),
            sigla: "ED".into(),
            curso: "Tecnologia em Análise e Desenvolvimento de Sistemas".into(),
            professor: PROFESSOR.into(),
            horario: "19:00 às 20:30".into(),
            laboratorio: LABORATORIO.into(),
            duracao_min: 90,
            alunos: alunos("TADS", 2025, 31, 2),
        },
    ]
}

/// Procura um aluno pela matrícula (app do aluno). Para testes, qualquer matrícula no
/// formato do campus (`AAAA1094` + 6 dígitos) também vale e vira um aluno da primeira turma.
pub fn buscar_aluno(matricula: &str) -> Option<(Aluno, Turma)> {
    let turmas = turmas_de_hoje();
    let exata = turmas.iter().find_map(|t| {
        t.alunos.iter().find(|a| a.matricula == matricula).cloned().map(|a| (a, t.clone()))
    });
    exata.or_else(|| {
        let formato = matricula.len() == 14
            && matricula.chars().all(|c| c.is_ascii_digit())
            && matricula[4..8] == *"1094"
            && matches!(matricula[..4].parse::<u32>(), Ok(2015..=2026));
        if !formato {
            return None;
        }
        let turma = turmas.first()?.clone();
        let semente: u64 = matricula.parse().ok()?;
        let mut aluno = turma.alunos.get((semente % turma.alunos.len() as u64) as usize)?.clone();
        aluno.matricula = matricula.to_string();
        Some((aluno, turma))
    })
}

pub fn sites_permitidos_padrao() -> Vec<String> {
    ["suap.ifrn.edu.br", "ava.ifrn.edu.br", "docs.oracle.com", "docs.python.org", "developer.mozilla.org"]
        .into_iter()
        .map(String::from)
        .collect()
}

/// Sugestões rápidas no modal de sites permitidos.
pub fn presets_de_sites() -> Vec<(String, String)> {
    [
        ("SUAP", "suap.ifrn.edu.br"),
        ("AVA", "ava.ifrn.edu.br"),
        ("Java", "docs.oracle.com"),
        ("Python", "docs.python.org"),
        ("MDN", "developer.mozilla.org"),
        ("PostgreSQL", "postgresql.org/docs"),
        ("C++", "cppreference.com"),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect()
}

pub fn programas_bloqueados_padrao() -> Vec<RegraPrograma> {
    let r = |categoria: &str, nome: &str, executavel: &str| RegraPrograma {
        categoria: categoria.into(),
        nome: nome.into(),
        executavel: executavel.into(),
        ativo: true,
    };
    vec![
        r("Inteligência artificial", "ChatGPT", "ChatGPT.exe"),
        r("Inteligência artificial", "Claude", "Claude.exe"),
        r("Inteligência artificial", "Microsoft Copilot", "Copilot.exe"),
        r("Extensões de IDE", "GitHub Copilot", "github.copilot"),
        r("Extensões de IDE", "Codeium / Windsurf", "codeium.codeium"),
        r("Extensões de IDE", "Tabnine", "tabnine.tabnine-vscode"),
        r("Extensões de IDE", "Continue", "continue.continue"),
        r("Editores com IA", "Cursor", "Cursor.exe"),
        r("Mensagens", "WhatsApp", "WhatsApp.exe"),
        r("Mensagens", "Telegram", "Telegram.exe"),
        r("Mensagens", "Discord", "Discord.exe"),
        r("Acesso remoto", "AnyDesk", "AnyDesk.exe"),
        r("Acesso remoto", "TeamViewer", "TeamViewer.exe"),
        r("Máquinas virtuais", "VirtualBox", "VirtualBox.exe"),
    ]
}

#[cfg(test)]
mod testes {
    use super::buscar_aluno;

    #[test]
    fn aceita_matricula_no_formato_do_campus() {
        let (a, _) = buscar_aluno("20251094040004").expect("formato do campus");
        assert_eq!(a.matricula, "20251094040004");
        assert!(buscar_aluno("20251094").is_none());
        assert!(buscar_aluno("20259999040004").is_none());
        assert!(buscar_aluno("19991094040004").is_none());
    }
}
