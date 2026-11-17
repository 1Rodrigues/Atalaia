//! Prévia do relatório da avaliação (mock: nada é gravado em disco).

use crate::model::Severidade;
use crate::sala::Sala;

#[derive(Clone, Debug, PartialEq)]
pub struct LinhaResumo {
    pub assento: usize,
    pub titulo: String,
    pub subtitulo: String,
    pub ocorrencias: u32,
    pub criticos: u32,
    pub ultima: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agrupamento {
    PorAluno,
    PorMaquina,
}

pub fn resumo(sala: &Sala, agrupamento: Agrupamento) -> Vec<LinhaResumo> {
    let mut linhas: Vec<LinhaResumo> = (0..sala.maquinas.len())
        .filter_map(|i| {
            let aluno = sala.aluno_do_assento(i);
            if agrupamento == Agrupamento::PorAluno && aluno.is_none() {
                return None;
            }
            let eventos: Vec<_> = sala.eventos_do_assento(i).filter(|e| e.tipo.suspeito()).collect();
            let pc = sala.assentos[i].pc.clone();
            let (titulo, subtitulo) = match (agrupamento, aluno) {
                (Agrupamento::PorAluno, Some(a)) => (a.nome.clone(), format!("{} · {pc}", a.matricula)),
                (_, Some(a)) => (pc, a.nome_curto()),
                (_, None) => (pc, "Sem aluno".into()),
            };
            Some(LinhaResumo {
                assento: i,
                titulo,
                subtitulo,
                ocorrencias: eventos.len() as u32,
                criticos: eventos.iter().filter(|e| e.severidade == Severidade::Critico).count() as u32,
                ultima: eventos.first().map(|e| e.titulo.clone()).unwrap_or_else(|| "—".into()),
            })
        })
        .collect();
    linhas.sort_by(|a, b| b.ocorrencias.cmp(&a.ocorrencias).then(a.assento.cmp(&b.assento)));
    linhas
}

/// Conteúdo CSV que seria exportado (usado só para mostrar a prévia).
pub fn csv(sala: &Sala) -> String {
    let mut s = String::from("data;hora;maquina;matricula;aluno;severidade;tipo;descricao\n");
    for e in &sala.eventos {
        let (pc, mat, nome) = match e.assento {
            Some(a) => {
                let al = sala.aluno_do_assento(a);
                (
                    sala.assentos[a].pc.clone(),
                    al.map(|x| x.matricula.clone()).unwrap_or_default(),
                    al.map(|x| x.nome.clone()).unwrap_or_default(),
                )
            }
            None => ("—".into(), String::new(), String::new()),
        };
        s.push_str(&format!(
            "{};{};{pc};{mat};{nome};{};{};{}\n",
            e.hora.format("%d/%m/%Y"),
            e.hora.format("%H:%M:%S"),
            e.severidade.rotulo(),
            e.tipo.rotulo(),
            e.titulo
        ));
    }
    s
}
