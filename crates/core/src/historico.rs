//! Avaliações anteriores (mock): geradas de forma determinística a partir das turmas,
//! mais as que forem encerradas nesta execução. Nada é lido nem gravado em disco.

use chrono::{DateTime, Duration, Local, NaiveDate};

use crate::model::{Severidade, Turma};
use crate::sala::Sala;

#[derive(Clone, Debug, PartialEq)]
pub struct Registro {
    pub id: u32,
    pub data: NaiveDate,
    pub sigla: String,
    pub disciplina: String,
    pub laboratorio: String,
    pub horario: String,
    pub duracao_seg: u64,
    pub presentes: usize,
    pub matriculados: usize,
    /// Estimativa de uma avaliação sem lista nominal, separada dos alunos identificados.
    pub esperados: Option<usize>,
    pub entregas: usize,
    pub ocorrencias: usize,
    pub criticas: usize,
    /// Encerrada nesta execução do painel.
    pub desta_sessao: bool,
}

impl Registro {
    pub fn presenca_texto(&self) -> String {
        match self.esperados {
            Some(n) => format!("{} de {} esperados", self.presentes, n),
            None => format!("{} de {}", self.presentes, self.matriculados),
        }
    }
}

/// Uma avaliação por semana de cada turma, nas últimas `semanas`, da mais recente à mais antiga.
pub fn anteriores(turmas: &[Turma], hoje: NaiveDate, semanas: u32) -> Vec<Registro> {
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
                data: hoje - Duration::days(semana as i64 * 7 - k as i64),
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
        data: hoje.date_naive(),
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
        criticas: suspeitas.iter().filter(|e| e.severidade == Severidade::Critico).count(),
        desta_sessao: true,
    }
}

#[cfg(test)]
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
        assert!(a.iter().all(|r| r.presentes <= r.matriculados && r.entregas <= r.presentes && r.data < hoje));
    }
}
