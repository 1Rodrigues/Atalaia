use std::collections::BTreeMap;

use atalaia_core::{Severidade, historico::{Ocorrencia, Registro}};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::{App, OcorrenciaData, OcorrenciasAlunoData, Sessao, visao::{cod_severidade, normalizar}};

#[derive(Default)]
pub struct RelatorioAnterior {
    pub registro: Option<Registro>,
    eventos: Vec<Ocorrencia>,
    alunos: Vec<(String, String)>,
}

impl RelatorioAnterior {
    pub fn novo(registro: Registro, eventos: Vec<Ocorrencia>) -> Self {
        let alunos: BTreeMap<_, _> = eventos.iter().map(|e| {
            let rotulo = if e.matricula.is_empty() || e.aluno == e.matricula {
                e.aluno.clone()
            } else {
                format!("{} · {}", e.aluno, e.matricula)
            };
            (e.chave_aluno.clone(), rotulo)
        }).collect();
        let mut alunos: Vec<_> = alunos.into_iter().collect();
        alunos.sort_by(|a, b| a.1.cmp(&b.1));
        Self { registro: Some(registro), eventos, alunos }
    }

    pub fn iniciar(&self, ui: &App) {
        let s = ui.global::<Sessao>();
        s.set_relatorio_aluno("".into());
        s.set_relatorio_tipo("".into());
        s.set_relatorio_gravidade(0);
        self.atualizar(ui);
    }

    pub fn atualizar(&self, ui: &App) {
        let s = ui.global::<Sessao>();
        let aluno = normalizar(s.get_relatorio_aluno().trim());
        let tipo = normalizar(s.get_relatorio_tipo().trim());
        let gravidade = match s.get_relatorio_gravidade() {
            1 => Some(Severidade::Critico),
            2 => Some(Severidade::Alerta),
            3 => Some(Severidade::Info),
            _ => None,
        };
        let mut por_aluno = BTreeMap::<&str, Vec<OcorrenciaData>>::new();
        for e in self.eventos.iter().rev() {
            let severidade = cod_severidade(e.severidade);
            if (!aluno.is_empty() && !normalizar(&e.aluno).contains(&aluno) && !e.matricula.contains(&aluno))
                || (!tipo.is_empty() && !normalizar(e.tipo).contains(&tipo))
                || gravidade.is_some_and(|g| g != e.severidade)
            {
                continue;
            }
            por_aluno.entry(&e.chave_aluno).or_default().push(OcorrenciaData {
                hora: e.hora.format("%H:%M:%S").to_string().into(),
                maquina: e.maquina.as_str().into(),
                tipo: e.tipo.into(),
                severidade,
                titulo: e.titulo.as_str().into(),
                detalhe: e.detalhe.as_str().into(),
            });
        }
        let grupos: Vec<_> = self.alunos.iter().filter_map(|(chave, rotulo)| {
            let ocorrencias = por_aluno.remove(chave.as_str())?;
            Some(OcorrenciasAlunoData {
                aluno: rotulo.as_str().into(),
                ocorrencias: ModelRc::new(VecModel::from(ocorrencias)),
            })
        }).collect();
        s.set_relatorio_grupos(ModelRc::new(VecModel::from(grupos)));
    }
}
