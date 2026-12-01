use std::collections::BTreeMap;

use atalaia_core::{
    Severidade,
    historico::{Ocorrencia, Registro},
};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::{
    App, OcorrenciaData, OcorrenciasAlunoData, Sessao,
    visao::{cod_severidade, normalizar},
};

#[derive(Default)]
pub struct RelatorioAnterior {
    pub registro: Option<Registro>,
    eventos: Vec<Ocorrencia>,
    /// (chave, rótulo com a matrícula, só o nome) de cada aluno, em ordem.
    alunos: Vec<(String, String, String)>,
    /// O aluno escolhido na lista (a chave); `None` mostra todos.
    escolhido: Option<String>,
}

impl RelatorioAnterior {
    pub fn novo(registro: Registro, eventos: Vec<Ocorrencia>) -> Self {
        let alunos: BTreeMap<_, _> = eventos
            .iter()
            .map(|e| {
                let rotulo = if e.matricula.is_empty() || e.aluno == e.matricula {
                    e.aluno.clone()
                } else {
                    format!("{} · {}", e.aluno, e.matricula)
                };
                (e.chave_aluno.clone(), (rotulo, e.aluno.clone()))
            })
            .collect();
        let mut alunos: Vec<_> = alunos
            .into_iter()
            .map(|(chave, (rotulo, nome))| (chave, rotulo, nome))
            .collect();
        alunos.sort_by(|a, b| a.1.cmp(&b.1));
        Self {
            registro: Some(registro),
            eventos,
            alunos,
            escolhido: None,
        }
    }

    pub fn iniciar(&mut self, ui: &App) {
        self.escolhido = None;
        let s = ui.global::<Sessao>();
        s.set_relatorio_aluno("".into());
        s.set_relatorio_tipo("".into());
        s.set_relatorio_gravidade(0);
        self.atualizar(ui);
    }

    /// Escolhe o aluno pela posição na lista atual (-1 = todos).
    pub fn escolher(&mut self, ui: &App, i: i32) {
        let s = ui.global::<Sessao>();
        self.escolhido = usize::try_from(i)
            .ok()
            .and_then(|i| self.chaves_visiveis(&s).into_iter().nth(i));
        self.atualizar(ui);
    }

    fn chaves_visiveis(&self, s: &Sessao<'_>) -> Vec<String> {
        let filtro = self.filtro(s);
        self.alunos
            .iter()
            .filter(|(chave, ..)| {
                self.eventos
                    .iter()
                    .any(|e| &e.chave_aluno == chave && filtro(e))
            })
            .map(|(chave, ..)| chave.clone())
            .collect()
    }

    fn filtro(&self, s: &Sessao<'_>) -> impl Fn(&Ocorrencia) -> bool {
        let aluno = normalizar(s.get_relatorio_aluno().trim());
        let tipo = normalizar(s.get_relatorio_tipo().trim());
        let gravidade = match s.get_relatorio_gravidade() {
            1 => Some(Severidade::Critico),
            2 => Some(Severidade::Alerta),
            3 => Some(Severidade::Info),
            _ => None,
        };
        move |e: &Ocorrencia| {
            (aluno.is_empty()
                || normalizar(&e.aluno).contains(&aluno)
                || e.matricula.contains(&aluno))
                && (tipo.is_empty() || normalizar(e.tipo).contains(&tipo))
                && gravidade.is_none_or(|g| g == e.severidade)
        }
    }

    pub fn exportacao(&self, ui: &App) -> (Vec<Ocorrencia>, String) {
        let s = ui.global::<Sessao>();
        let filtro = self.filtro(&s);
        let eventos = self.eventos.iter().filter(|e| filtro(e)
            && self.escolhido.as_ref().is_none_or(|chave| &e.chave_aluno == chave)).cloned().collect();
        let aluno = self.escolhido.as_ref().and_then(|chave| self.alunos.iter().find(|a| &a.0 == chave))
            .map(|a| a.1.as_str()).unwrap_or("Todos os alunos e máquinas");
        (eventos, format!("{aluno} · filtros da tela aplicados"))
    }

    pub fn atualizar(&self, ui: &App) {
        let s = ui.global::<Sessao>();
        let filtro = self.filtro(&s);
        let mut por_aluno = BTreeMap::<&str, Vec<OcorrenciaData>>::new();
        for e in self.eventos.iter().rev() {
            if !filtro(e) {
                continue;
            }
            let severidade = cod_severidade(e.severidade);
            por_aluno
                .entry(&e.chave_aluno)
                .or_default()
                .push(OcorrenciaData {
                    hora: e.hora.format("%H:%M:%S").to_string().into(),
                    maquina: e.maquina.as_str().into(),
                    tipo: e.tipo.into(),
                    severidade,
                    titulo: e.titulo.as_str().into(),
                    detalhe: e.detalhe.as_str().into(),
                });
        }
        let mut selecionado = -1;
        let mut grupos = Vec::new();
        let mut visiveis = Vec::new();
        let (mut total, mut visiveis_total) = (0, 0);
        for (chave, rotulo, nome) in &self.alunos {
            let Some(ocorrencias) = por_aluno.remove(chave.as_str()) else {
                continue;
            };
            let criticos = ocorrencias
                .iter()
                .filter(|o| o.severidade == cod_severidade(Severidade::Critico))
                .count() as i32;
            let n = ocorrencias.len() as i32;
            let grupo = OcorrenciasAlunoData {
                aluno: rotulo.as_str().into(),
                nome: nome.as_str().into(),
                criticos,
                ocorrencias: ModelRc::new(VecModel::from(ocorrencias)),
            };
            total += n;
            let escolhido = self.escolhido.as_ref() == Some(chave);
            if escolhido {
                selecionado = grupos.len() as i32;
            }
            if self.escolhido.is_none() || escolhido {
                visiveis_total += n;
                visiveis.push(grupo.clone());
            }
            grupos.push(grupo);
        }
        s.set_relatorio_grupos(ModelRc::new(VecModel::from(grupos)));
        s.set_relatorio_visiveis(ModelRc::new(VecModel::from(visiveis)));
        s.set_relatorio_selecionado(selecionado);
        s.set_relatorio_anterior_total(total);
        s.set_relatorio_visiveis_total(visiveis_total);
    }
}
