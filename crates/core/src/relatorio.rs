//! Relatório da avaliação: o resumo por aluno ou máquina e o CSV exportado.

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

/// "Pedro Rocha tentou acessar x" → "Tentou acessar x": a linha já diz quem é.
pub fn sem_nome(titulo: &str, nome: Option<String>) -> String {
    let resto = nome
        .and_then(|n| titulo.strip_prefix(&format!("{n} ")).map(str::to_string))
        .unwrap_or_else(|| titulo.to_string());
    let mut c = resto.chars();
    c.next()
        .map(|p| p.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

pub fn resumo(sala: &Sala, agrupamento: Agrupamento) -> Vec<LinhaResumo> {
    let mut linhas: Vec<LinhaResumo> = (0..sala.maquinas.len())
        .filter_map(|i| {
            let aluno = sala.aluno_do_assento(i);
            if agrupamento == Agrupamento::PorAluno && aluno.is_none() {
                return None;
            }
            let eventos: Vec<_> = sala
                .eventos_do_assento(i)
                .filter(|e| e.tipo.suspeito())
                .collect();
            let pc = sala.assentos[i].pc.clone();
            let (titulo, subtitulo) = match (agrupamento, aluno) {
                (Agrupamento::PorAluno, Some(a)) => {
                    (a.nome.clone(), format!("{} · {pc}", a.matricula))
                }
                (_, Some(a)) => (pc, a.nome_curto()),
                (_, None) => (pc, "Sem aluno".into()),
            };
            Some(LinhaResumo {
                assento: i,
                titulo,
                subtitulo,
                ocorrencias: eventos.len() as u32,
                criticos: eventos
                    .iter()
                    .filter(|e| e.severidade == Severidade::Critico)
                    .count() as u32,
                ultima: eventos
                    .first()
                    .map(|e| sem_nome(&e.titulo, aluno.map(|a| a.nome_curto())))
                    .unwrap_or_default(),
            })
        })
        .collect();
    linhas.sort_by(|a, b| {
        b.ocorrencias
            .cmp(&a.ocorrencias)
            .then(a.assento.cmp(&b.assento))
    });
    linhas
}

pub fn chave_grupo(sala: &Sala, assento: Option<usize>, agrupamento: Agrupamento) -> String {
    let Some(a) = assento else {
        return "Avaliação".into();
    };
    let pc = sala
        .assentos
        .get(a)
        .map(|a| a.pc.as_str())
        .unwrap_or("Máquina desconhecida");
    let aluno = sala
        .aluno_do_assento(a)
        .map(|al| format!("{} · {}", al.nome, al.matricula));
    match (agrupamento, aluno) {
        (Agrupamento::PorAluno, Some(aluno)) => format!("{aluno} · {pc}"),
        (_, Some(aluno)) => format!("{pc} · {aluno}"),
        (_, None) => pc.to_string(),
    }
}

/// Planilha com todos os eventos (separador ponto e vírgula, como o Excel em português espera).
/// Texto seguro para uma célula de planilha separada por `;`.
///
/// Nome, matrícula e descrição podem vir da máquina do aluno (título de janela, usuário do
/// Windows): um "=HYPERLINK(...)" viraria fórmula no Excel. O apóstrofo na frente faz a
/// planilha mostrar como texto. Células com `;`, aspas ou quebra de linha vão entre aspas.
pub fn celula(texto: &str) -> String {
    let texto = if texto.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{texto}")
    } else {
        texto.to_string()
    };
    if texto.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", texto.replace('"', "\"\""))
    } else {
        texto
    }
}

pub fn csv(sala: &Sala) -> String {
    csv_filtrado(sala, Agrupamento::PorAluno, None)
}

/// A seleção usa o assento estável, não a posição da linha ordenada na interface.
pub fn csv_filtrado(sala: &Sala, agrupamento: Agrupamento, assento: Option<usize>) -> String {
    let mut s = String::from("data;hora;maquina;matricula;aluno;severidade;tipo;descricao\n");
    let mut eventos: Vec<_> = sala
        .eventos
        .iter()
        .filter(|e| assento.is_none_or(|a| e.assento == Some(a)))
        .collect();
    eventos.sort_by_key(|e| (chave_grupo(sala, e.assento, agrupamento), e.hora));
    for e in eventos {
        let (pc, mat, nome) = match e.assento {
            Some(a) => {
                let al = sala.aluno_do_assento(a);
                (
                    sala.assentos[a].pc.clone(),
                    al.map(|x| x.matricula.clone()).unwrap_or_default(),
                    al.map(|x| x.nome.clone()).unwrap_or_default(),
                )
            }
            None => (String::new(), String::new(), String::new()),
        };
        s.push_str(&format!(
            "{};{};{};{};{};{};{};{}\n",
            e.hora.format("%d/%m/%Y"),
            e.hora.format("%H:%M:%S"),
            celula(&pc),
            celula(&mat),
            celula(&nome),
            e.severidade.rotulo(),
            celula(e.tipo.rotulo()),
            celula(&e.titulo)
        ));
    }
    if let Some(lacre) = &sala.lacre {
        let situacao = if lacre.integro {
            "conferido"
        } else {
            "NÃO CONFERE"
        };
        s.push_str(&format!(
            ";;;;;;Registro da avaliação completa;{} eventos, {situacao}, último hash {}\n",
            lacre.eventos, lacre.hash
        ));
    }
    s
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{Severidade, TipoEvento};

    #[test]
    fn celula_neutraliza_formula_e_separador() {
        assert_eq!(celula("=1+1"), "'=1+1");
        assert_eq!(celula("\t=1+1"), "'\t=1+1");
        assert_eq!(celula("-aluno"), "'-aluno");
        assert_eq!(celula("a;b"), "\"a;b\"");
        assert_eq!(celula("disse \"oi\""), "\"disse \"\"oi\"\"\"");
        assert_eq!(celula("título comum"), "título comum");
    }

    #[test]
    fn csv_neutraliza_o_que_vem_da_maquina_do_aluno() {
        let mut sala = Sala::nova(crate::suap::turmas_de_hoje().remove(0));
        sala.ligar_ao_vivo();
        sala.iniciar();
        let aluno = sala.aluno_por_matricula("+5511", "@SOMA(A1)");
        sala.maquinas[0].aluno = Some(aluno);
        for titulo in [
            "=HYPERLINK(\"http://mal.example\";\"ver\")",
            "\t=1+1",
            "título comum",
        ] {
            sala.registrar_externo(
                Some(0),
                TipoEvento::Outro("janela_ia".into()),
                Severidade::Critico,
                titulo,
                "",
                chrono::Local::now(),
            );
        }
        let texto = csv(&sala);
        for linha in texto.lines().skip(1) {
            // Sem aspas no meio, cada `;` separa uma coluna.
            let colunas: Vec<&str> = if linha.contains('"') {
                vec![]
            } else {
                linha.split(';').collect()
            };
            for c in colunas {
                assert!(
                    !c.starts_with(['=', '+', '-', '@', '\t']),
                    "{c:?} em {linha:?}"
                );
            }
        }
        assert!(texto.contains("\"'=HYPERLINK(\"\"http://mal.example\"\";\"\"ver\"\")\""));
        assert!(texto.contains("'+5511;'@SOMA(A1)"));
        assert!(texto.contains("título comum"));
    }
}
