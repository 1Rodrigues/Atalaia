//! Avaliações anteriores: a linha de cada avaliação encerrada na lista do painel.
//!
//! As de verdade vêm do banco da central (o painel monta o `Registro` a partir dele). Sem a
//! central, só a avaliação encerrada nesta execução entra ([`de_sala`]). As inventadas de
//! [`anteriores`] existem só na versão de demonstração.

use chrono::{DateTime, Local, NaiveDate};

use crate::model::Severidade;
use crate::sala::Sala;

#[derive(Clone, Debug, PartialEq)]
pub struct Ocorrencia {
    pub hora: DateTime<Local>,
    pub chave_aluno: String,
    pub aluno: String,
    pub matricula: String,
    pub maquina: String,
    pub tipo: &'static str,
    pub severidade: Severidade,
    pub titulo: String,
    pub detalhe: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Registro {
    pub id: u32,
    /// Id da avaliação no banco da central. `None`: só existe nesta execução (ou é da demonstração).
    pub sessao_id: Option<String>,
    pub data: NaiveDate,
    /// Nome dado à avaliação na preparação ("Avaliação prática").
    pub nome: String,
    pub sigla: String,
    pub disciplina: String,
    pub laboratorio: String,
    pub horario: String,
    pub duracao_seg: u64,
    pub presentes: usize,
    /// Tamanho da lista da turma; 0 quando a turma não tinha lista (os alunos entraram pela matrícula).
    pub matriculados: usize,
    /// Estimativa de uma avaliação sem lista nominal, separada dos alunos identificados.
    pub esperados: Option<usize>,
    pub entregas: usize,
    pub ocorrencias: usize,
    pub criticas: usize,
    /// Encerrada nesta execução do painel.
    pub desta_sessao: bool,
    /// Lacre gravado no encerramento: total de eventos e último hash da cadeia.
    pub lacre: Option<(usize, String)>,
    /// Ocorrências da sala encerrada sem central, disponíveis durante esta execução.
    pub eventos_locais: Vec<Ocorrencia>,
}

impl Registro {
    /// "12 de 25 esperados" (turma sem lista, com a estimativa), "12 de 30" ou só "12".
    pub fn presenca_texto(&self) -> String {
        match self.esperados {
            Some(n) => format!("{} de {} esperados", self.presentes, n),
            None if self.matriculados > 0 => format!("{} de {}", self.presentes, self.matriculados),
            None => self.presentes.to_string(),
        }
    }

    /// Para a linha da lista: "12/25" (com a estimativa, a tela põe "esperados" embaixo), "12/30"
    /// com a lista, ou só "12".
    pub fn presenca(&self) -> String {
        match self.esperados {
            Some(n) => format!("{}/{}", self.presentes, n),
            None if self.matriculados > 0 => format!("{}/{}", self.presentes, self.matriculados),
            None => self.presentes.to_string(),
        }
    }

    /// Nome da avaliação, laboratório e horário, o que houver.
    pub fn detalhe(&self) -> String {
        [&self.nome, &self.laboratorio, &self.horario]
            .iter()
            .filter(|t| !t.trim().is_empty())
            .map(|t| t.as_str())
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

/// Demonstração: uma avaliação inventada por semana de cada turma, nas últimas `semanas`, da
/// mais recente à mais antiga.
#[cfg(feature = "demonstracao")]
pub fn anteriores(turmas: &[crate::model::Turma], hoje: NaiveDate, semanas: u32) -> Vec<Registro> {
    use chrono::Duration;
    let mut v = Vec::new();
    for semana in 1..=semanas {
        for (k, t) in turmas.iter().enumerate() {
            // Uma pseudoaleatoriedade estável: o mesmo histórico em toda execução.
            let h = (semana * 7919 + k as u32 * 104_729) % 1000;
            let matriculados = t.alunos.len();
            let presentes = matriculados - (1 + h as usize % 4).min(matriculados);
            let ocorrencias = (h % 9) as usize;
            v.push(Registro {
                id: semana * 10 + k as u32,
                sessao_id: None,
                data: hoje - Duration::days(semana as i64 * 7 - k as i64),
                nome: String::new(),
                sigla: t.sigla.clone(),
                disciplina: t.disciplina.clone(),
                laboratorio: t.laboratorio.clone(),
                horario: t.horario.clone(),
                duracao_seg: (t.duracao_min as u64 - 4 + h as u64 % 9) * 60 + h as u64 % 60,
                presentes,
                matriculados,
                esperados: None,
                entregas: presentes - (h as usize % 3).min(presentes),
                ocorrencias,
                criticas: ocorrencias / 3,
                desta_sessao: false,
                lacre: None,
                eventos_locais: Vec::new(),
            });
        }
    }
    v.sort_by(|a, b| b.data.cmp(&a.data));
    v
}

/// Registro de uma avaliação encerrada agora.
pub fn de_sala(sala: &Sala, id: u32, hoje: DateTime<Local>) -> Registro {
    let suspeitas: Vec<_> = sala.eventos.iter().filter(|e| e.tipo.suspeito()).collect();
    Registro {
        id,
        sessao_id: None,
        data: hoje.date_naive(),
        nome: sala.titulo.clone(),
        sigla: sala.turma.sigla.clone(),
        disciplina: sala.turma.disciplina.clone(),
        laboratorio: sala.turma.laboratorio.clone(),
        horario: sala.turma.horario.clone(),
        duracao_seg: sala.decorrido_seg,
        presentes: sala.presenca().0,
        matriculados: sala.turma.alunos.len(),
        esperados: sala.turma.alunos_esperados,
        entregas: sala.entregas(),
        ocorrencias: suspeitas.len(),
        criticas: suspeitas
            .iter()
            .filter(|e| e.severidade == Severidade::Critico)
            .count(),
        desta_sessao: true,
        lacre: sala.lacre.as_ref().map(|l| (l.eventos, l.hash.clone())),
        eventos_locais: suspeitas
            .iter()
            .map(|e| {
                let aluno = e.assento.and_then(|a| sala.aluno_do_assento(a));
                let maquina = e
                    .assento
                    .and_then(|a| sala.assentos.get(a))
                    .map(|a| a.pc.clone())
                    .unwrap_or_default();
                let matricula = aluno.map(|a| a.matricula.clone()).unwrap_or_default();
                let chave_aluno = if matricula.is_empty() {
                    format!("maquina:{maquina}")
                } else {
                    format!("aluno:{matricula}")
                };
                Ocorrencia {
                    hora: e.hora,
                    chave_aluno,
                    aluno: aluno
                        .map(|a| a.nome.clone())
                        .unwrap_or_else(|| format!("Sem identificação · {maquina}")),
                    matricula,
                    maquina,
                    tipo: e.tipo.rotulo(),
                    severidade: e.severidade,
                    titulo: e.titulo.clone(),
                    detalhe: e.detalhe.clone(),
                }
            })
            .collect(),
    }
}

#[cfg(all(test, feature = "demonstracao"))]
mod testes {
    use super::*;
    use crate::suap;

    #[test]
    fn historico_estavel_e_ordenado() {
        let hoje = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        let a = anteriores(&suap::turmas_de_hoje(), hoje, 6);
        assert_eq!(a, anteriores(&suap::turmas_de_hoje(), hoje, 6));
        assert_eq!(a.len(), 18);
        assert!(a.windows(2).all(|w| w[0].data >= w[1].data));
        assert!(
            a.iter().all(|r| r.presentes <= r.matriculados
                && r.entregas <= r.presentes
                && r.data < hoje)
        );
    }
}
