//! Equipe do Atalaia: entra com a conta de verdade do SUAP (nome e matrícula reais) e trabalha
//! com turmas simuladas, porque nenhuma conta da equipe é de professor.
//!
//! As matrículas da equipe estão em [`EQUIPE`]. No modo de depuração, o arquivo `simulacao.json`
//! (na pasta "Atalaia depuração" da área de trabalho) acrescenta matrículas, troca as turmas
//! simuladas e pode guardar a matrícula e a senha para entrar sozinho:
//!
//! ```json
//! {
//!   "entrar": { "matricula": "20251094040011", "senha": "..." },
//!   "equipe": ["20251094040099"],
//!   "turmas": [
//!     { "sigla": "POO", "disciplina": "Programação Orientada a Objetos", "curso": "TADS",
//!       "horario": "07:00 às 08:30", "duracao_min": 90,
//!       "alunos": [ { "matricula": "20251094040004", "nome": "Fulano de Tal" } ] }
//!   ]
//! }
//! ```
//!
//! Sem `turmas`, valem as turmas de demonstração, com a equipe dentro (para testar o app do
//! aluno com a própria matrícula).

use atalaia_core::model::{Aluno, Turma};
use atalaia_core::{depuracao, suap};
use serde_json::{Value, json};
use std::path::PathBuf;

/// Matrículas da equipe que desenvolve o Atalaia.
pub const EQUIPE: [&str; 3] = ["20251094040011", "20251094040004", "20251094040030"];

pub const NOME_ARQUIVO: &str = "simulacao.json";

#[derive(Default, Debug)]
pub struct Simulacao {
    /// Matrícula e senha para entrar sozinho (só no modo de depuração).
    pub entrar: Option<(String, String)>,
    /// Matrículas da equipe além de [`EQUIPE`].
    pub equipe: Vec<String>,
    /// Turmas no lugar das de demonstração (vazio = as de demonstração).
    pub turmas: Vec<Turma>,
}

pub fn arquivo() -> PathBuf {
    depuracao::pasta().join(NOME_ARQUIVO)
}

/// Lê o `simulacao.json`. Fora do modo de depuração, não lê nada.
pub fn carregar() -> Simulacao {
    if !depuracao::ativo() {
        return Simulacao::default();
    }
    let caminho = arquivo();
    let Ok(texto) = std::fs::read_to_string(&caminho) else {
        criar_modelo(&caminho);
        return Simulacao::default();
    };
    match serde_json::from_str::<Value>(&texto) {
        Ok(v) => ler(&v),
        Err(e) => {
            depuracao::anotar(
                "painel",
                &format!("{}: JSON inválido ({e}); ignorado", caminho.display()),
            );
            Simulacao::default()
        }
    }
}

fn ler(v: &Value) -> Simulacao {
    let texto = |v: &Value| v.as_str().unwrap_or("").trim().to_string();
    let matricula = texto(&v["entrar"]["matricula"]);
    let senha = v["entrar"]["senha"].as_str().unwrap_or("").to_string();
    let equipe = v["equipe"]
        .as_array()
        .into_iter()
        .flatten()
        .map(texto)
        .filter(|m| !m.is_empty())
        .collect();
    let turmas = v["turmas"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(i, t)| {
            let sigla = texto(&t["sigla"]);
            let curso = texto(&t["curso"]);
            let alunos = t["alunos"]
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .filter_map(|(j, a)| {
                    let matricula = texto(&a["matricula"]);
                    (!matricula.is_empty()).then(|| Aluno {
                        nome: Some(texto(&a["nome"]))
                            .filter(|n| !n.is_empty())
                            .unwrap_or_else(|| format!("Aluno {matricula}")),
                        matricula,
                        curso: curso.clone(),
                        matiz: ((j * 47 + i * 31) % 360) as u16,
                    })
                })
                .collect();
            Turma {
                lista_simulada: true,
                alunos_esperados: None,
                codigo: format!(
                    "SIMULADA.{}",
                    if sigla.is_empty() {
                        format!("T{}", i + 1)
                    } else {
                        sigla.clone()
                    }
                ),
                disciplina: Some(texto(&t["disciplina"]))
                    .filter(|d| !d.is_empty())
                    .unwrap_or_else(|| "Turma simulada".into()),
                sigla: if sigla.is_empty() {
                    format!("T{}", i + 1)
                } else {
                    sigla.to_uppercase()
                },
                curso: if curso.is_empty() {
                    "Turma simulada".into()
                } else {
                    curso
                },
                professor: suap::PROFESSOR.into(),
                horario: Some(texto(&t["horario"]))
                    .filter(|h| !h.is_empty())
                    .unwrap_or_else(|| "Agora".into()),
                laboratorio: suap::LABORATORIO.into(),
                duracao_min: t["duracao_min"].as_u64().unwrap_or(90).clamp(5, 600) as u32,
                alunos,
            }
        })
        .collect();
    Simulacao {
        entrar: (!matricula.is_empty() && !senha.is_empty()).then_some((matricula, senha)),
        equipe,
        turmas,
    }
}

/// Primeira vez no modo de depuração: um `simulacao.json` vazio, com a explicação dentro.
fn criar_modelo(caminho: &std::path::Path) {
    let modelo = json!({
        "_leia": [
            "Arquivo da equipe do Atalaia (modo de depuração). Quem entra com uma matrícula da equipe usa o SUAP de verdade para o nome e as turmas simuladas abaixo.",
            "entrar: matrícula e senha do SUAP para o painel entrar sozinho ao abrir. Deixe vazio para digitar. A senha fica em texto puro neste arquivo: apague depois dos testes.",
            "equipe: outras matrículas que entram com turmas simuladas (além das três da equipe, que já valem).",
            "turmas: troca as turmas de demonstração. Cada turma: sigla, disciplina, curso, horario, duracao_min e alunos (matricula e nome). Vazio = turmas de demonstração, com a equipe dentro."
        ],
        "entrar": { "matricula": "", "senha": "" },
        "equipe": [],
        "turmas": []
    });
    let _ = std::fs::create_dir_all(caminho.parent().unwrap_or(caminho));
    let _ = std::fs::write(
        caminho,
        serde_json::to_string_pretty(&modelo).unwrap_or_default(),
    );
}

/// A matrícula é da equipe do Atalaia.
pub fn da_equipe(matricula: &str, sim: &Simulacao) -> bool {
    let m = matricula.trim();
    EQUIPE.contains(&m) || sim.equipe.iter().any(|e| e == m)
}

/// Turmas para quem é da equipe: as do arquivo, ou as de demonstração com a equipe dentro (quem
/// entrou aparece com o próprio nome; os outros, como "Equipe Atalaia").
pub fn turmas_da_equipe(sim: &Simulacao, quem: &str, nome: &str) -> Vec<Turma> {
    if !sim.turmas.is_empty() {
        return sim.turmas.clone();
    }
    let mut turmas = suap::turmas_de_hoje();
    for turma in &mut turmas {
        let equipe: Vec<String> = EQUIPE
            .iter()
            .map(|m| m.to_string())
            .chain(sim.equipe.iter().cloned())
            .collect();
        for (i, m) in equipe.iter().enumerate() {
            turma.alunos.retain(|a| &a.matricula != m);
            turma.alunos.insert(
                i,
                Aluno {
                    matricula: m.clone(),
                    nome: if m == quem && !nome.is_empty() {
                        nome.to_string()
                    } else {
                        format!("Equipe Atalaia ({})", &m[m.len().saturating_sub(4)..])
                    },
                    curso: turma.curso.clone(),
                    matiz: (i * 97 % 360) as u16,
                },
            );
        }
    }
    turmas
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn le_o_arquivo_da_equipe() {
        let v: Value = serde_json::from_str(r#"{
            "entrar": {"matricula": " 20251094040011 ", "senha": "x"},
            "equipe": ["123"],
            "turmas": [{"sigla": "poo", "alunos": [{"matricula": "20251094040004", "nome": "Fulano"}, {"nome": "sem matrícula"}]}]
        }"#).unwrap();
        let sim = ler(&v);
        assert_eq!(sim.entrar, Some(("20251094040011".into(), "x".into())));
        assert!(
            da_equipe("123", &sim)
                && da_equipe("20251094040030", &sim)
                && !da_equipe("20251094010001", &sim)
        );
        assert_eq!(sim.turmas[0].sigla, "POO");
        assert_eq!(sim.turmas[0].alunos.len(), 1);
    }

    #[test]
    fn turmas_de_demonstracao_levam_a_equipe() {
        let turmas = turmas_da_equipe(&Simulacao::default(), "20251094040004", "Maria Teste");
        let primeira = &turmas[0];
        assert!(
            primeira
                .alunos
                .iter()
                .any(|a| a.matricula == "20251094040004" && a.nome == "Maria Teste")
        );
        assert!(
            primeira
                .alunos
                .iter()
                .any(|a| a.matricula == "20251094040030")
        );
    }
}
