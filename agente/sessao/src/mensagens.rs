//! Formato das mensagens no canal nomeado entre o núcleo e o app do aluno: um objeto JSON por
//! linha, com o tipo em `"t"`. Os dois lados usam estas funções, para o formato nunca divergir.
//!
//! | Direção | `t` | Campos |
//! |---|---|---|
//! | núcleo → aluno | `sessao` | `estado, disciplina, turma, professor, inicio, limite, permitidos` |
//! | núcleo → aluno | `aluno` | `matricula, nome`; recusada: `recusado: true, motivo`; à espera do professor: também `aguardando: true` |
//! | núcleo → aluno | `mensagem` | `texto, de` |
//! | núcleo → aluno | `bloquear_tela` | `bloquear, texto` |
//! | núcleo → aluno | `chamado_atendido`, `encerrar` | — |
//! | núcleo → aluno | `site_bloqueado` | `dominio` |
//! | aluno → núcleo | `ciente`, `chamar`, `cancelar_chamado`, `terminei`, `nao_sou_eu` | — |
//! | aluno → núcleo | `identificar` | `matricula` |

use crate::{DoAluno, ParaTela};
use serde_json::{Value, json};

/// Motivo mostrado quando a central recusa a matrícula sem dizer por quê.
const MOTIVO_RECUSA: &str = "Esta matrícula já está em uso em outro computador. Chame o professor.";
/// Motivo mostrado na espera pelo professor quando a central não diz qual é.
const MOTIVO_ESPERA: &str = "Sua avaliação já tinha começado.";

/// Sites que o aluno vê: até 200, cada um com até 253 caracteres (o maior nome de domínio).
/// A lista vai para a tela e para o endereço da página de bloqueio: tamanho limitado.
pub fn sites_permitidos(valor: &Value) -> Vec<String> {
    valor
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str())
        .map(|s| s.trim().chars().take(253).collect::<String>())
        .filter(|s| !s.is_empty())
        .take(200)
        .collect()
}

impl ParaTela {
    pub fn para_json(&self) -> Value {
        match self {
            ParaTela::Sessao {
                estado,
                disciplina,
                turma,
                professor,
                inicio,
                limite,
                permitidos,
            } => json!({
                "t": "sessao", "estado": estado, "disciplina": disciplina, "turma": turma,
                "professor": professor, "inicio": inicio, "limite": limite, "permitidos": permitidos,
            }),
            ParaTela::Aluno { matricula, nome } => {
                json!({"t": "aluno", "matricula": matricula, "nome": nome})
            }
            ParaTela::AlunoRecusado { motivo } => {
                json!({"t": "aluno", "matricula": "", "nome": "", "recusado": true, "motivo": motivo})
            }
            // `recusado` também: o app anterior mostra o motivo e pede a matrícula.
            ParaTela::AlunoAguardando { motivo } => {
                json!({"t": "aluno", "matricula": "", "nome": "", "recusado": true,
                                                          "aguardando": true, "motivo": motivo})
            }
            ParaTela::Mensagem { texto, de } => json!({"t": "mensagem", "texto": texto, "de": de}),
            ParaTela::BloquearTela { bloquear, texto } => {
                json!({"t": "bloquear_tela", "bloquear": bloquear, "texto": texto})
            }
            ParaTela::ChamadoAtendido => json!({"t": "chamado_atendido"}),
            ParaTela::SiteBloqueado { dominio } => {
                json!({"t": "site_bloqueado", "dominio": dominio})
            }
            ParaTela::Monitorado => json!({"t": "monitorado"}),
            ParaTela::PedirCaptura { id, imagem } => {
                json!({"t": "pedir_captura", "id": id, "imagem": imagem.as_slice()})
            }
            ParaTela::CancelarCaptura { id } => json!({"t": "cancelar_captura", "id": id}),
            ParaTela::Encerrar => json!({"t": "encerrar"}),
        }
    }

    /// `None` para tipo desconhecido ou campo obrigatório faltando: o app ignora a linha.
    pub fn de_json(valor: &Value) -> Option<ParaTela> {
        let texto = |campo: &str| valor[campo].as_str().unwrap_or_default().to_string();
        Some(match valor["t"].as_str()? {
            "sessao" => ParaTela::Sessao {
                estado: valor["estado"].as_str()?.to_string(),
                disciplina: texto("disciplina"),
                turma: texto("turma"),
                professor: texto("professor"),
                inicio: valor["inicio"].as_f64().unwrap_or_default(),
                limite: valor["limite"].as_f64(),
                permitidos: sites_permitidos(&valor["permitidos"]),
            },
            // A central é confiável, mas o texto vai para a tela: tamanho limitado.
            "aluno" if valor["aguardando"] == true => ParaTela::AlunoAguardando {
                motivo: Some(texto("motivo"))
                    .filter(|m| !m.trim().is_empty())
                    .unwrap_or_else(|| MOTIVO_ESPERA.into())
                    .chars()
                    .take(200)
                    .collect(),
            },
            "aluno" if valor["recusado"] == true => ParaTela::AlunoRecusado {
                motivo: Some(texto("motivo"))
                    .filter(|m| !m.trim().is_empty())
                    .unwrap_or_else(|| MOTIVO_RECUSA.into())
                    .chars()
                    .take(200)
                    .collect(),
            },
            "aluno" => ParaTela::Aluno {
                matricula: valor["matricula"].as_str()?.to_string(),
                nome: texto("nome"),
            },
            "mensagem" => ParaTela::Mensagem {
                texto: valor["texto"].as_str()?.to_string(),
                de: texto("de"),
            },
            "bloquear_tela" => ParaTela::BloquearTela {
                bloquear: valor["bloquear"].as_bool()?,
                texto: texto("texto"),
            },
            "chamado_atendido" => ParaTela::ChamadoAtendido,
            "site_bloqueado" => ParaTela::SiteBloqueado {
                dominio: texto("dominio"),
            },
            "monitorado" => ParaTela::Monitorado,
            "pedir_captura" => ParaTela::PedirCaptura {
                id: valor["id"].as_str()?.into(),
                imagem: std::sync::Arc::new(
                    valor["imagem"]
                        .as_array()?
                        .iter()
                        .map(|b| u8::try_from(b.as_u64()?).ok())
                        .collect::<Option<Vec<_>>>()?,
                ),
            },
            "cancelar_captura" => ParaTela::CancelarCaptura {
                id: valor["id"].as_str()?.into(),
            },
            "encerrar" => ParaTela::Encerrar,
            _ => return None,
        })
    }
}

impl DoAluno {
    pub fn codigo(&self) -> &'static str {
        match self {
            DoAluno::Ciente => "ciente",
            DoAluno::AutorizarCaptura { .. } => "autorizar_captura",
            DoAluno::Chamar => "chamar",
            DoAluno::CancelarChamado => "cancelar_chamado",
            DoAluno::Terminei => "terminei",
            DoAluno::NaoSouEu => "nao_sou_eu",
            DoAluno::Identificar { .. } => "identificar",
            DoAluno::InformarNome { .. } => "informar_nome",
        }
    }

    pub fn para_json(&self) -> Value {
        match self {
            DoAluno::AutorizarCaptura { id, permitir } => {
                json!({"t": self.codigo(), "id": id, "permitir": permitir})
            }
            DoAluno::Identificar { matricula } => {
                json!({"t": self.codigo(), "matricula": matricula})
            }
            DoAluno::InformarNome { nome } => json!({"t": self.codigo(), "nome": nome}),
            _ => json!({"t": self.codigo()}),
        }
    }

    pub fn de_json(valor: &Value) -> Option<DoAluno> {
        Some(match valor["t"].as_str()? {
            "informar_nome" => {
                let nome = valor["nome"]
                    .as_str()?
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                if nome.chars().count() > 80
                    || nome.chars().filter(|c| c.is_alphabetic()).count() < 2
                    || !nome
                        .chars()
                        .all(|c| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '.' | '’'))
                {
                    return None;
                }
                DoAluno::InformarNome { nome }
            }
            "autorizar_captura" => DoAluno::AutorizarCaptura {
                id: valor["id"].as_str()?.into(),
                permitir: valor["permitir"].as_bool()?,
            },
            "ciente" => DoAluno::Ciente,
            "chamar" => DoAluno::Chamar,
            "cancelar_chamado" => DoAluno::CancelarChamado,
            "terminei" => DoAluno::Terminei,
            "nao_sou_eu" => DoAluno::NaoSouEu,
            "identificar" => {
                // Só dígitos, como a matrícula do SUAP: nada mais passa do app para o núcleo.
                let matricula = valor["matricula"].as_str()?.trim();
                if !(4..=20).contains(&matricula.len())
                    || !matricula.bytes().all(|b| b.is_ascii_digit())
                {
                    return None;
                }
                DoAluno::Identificar {
                    matricula: matricula.to_string(),
                }
            }
            _ => return None,
        })
    }

    /// Evento que o núcleo grava quando o aluno faz isto: (tipo, gravidade, descrição).
    pub fn evento(&self) -> (&'static str, &'static str, &'static str) {
        match self {
            DoAluno::AutorizarCaptura { permitir, .. } => {
                if *permitir {
                    (
                        "captura_autorizada",
                        "info",
                        "Estudante autorizou o envio da captura",
                    )
                } else {
                    (
                        "captura_recusada",
                        "info",
                        "Estudante recusou o envio da captura",
                    )
                }
            }
            DoAluno::Ciente => (
                "aviso_aceito",
                "info",
                "Estudante leu o aviso de monitoramento",
            ),
            DoAluno::Chamar => ("chamado", "info", "Estudante chamou o professor"),
            DoAluno::CancelarChamado => {
                ("chamado_cancelado", "info", "Estudante cancelou o chamado")
            }
            DoAluno::Terminei => (
                "entrega",
                "info",
                "Estudante avisou que terminou a avaliação",
            ),
            DoAluno::NaoSouEu => (
                "nao_sou_eu",
                "aviso",
                "Estudante disse que o nome mostrado não é o dele",
            ),
            DoAluno::InformarNome { .. } => {
                ("nome_informado", "info", "Estudante informou o nome no app")
            }
            DoAluno::Identificar { .. } => (
                "matricula_informada",
                "info",
                "Estudante informou a matrícula no app",
            ),
        }
    }

    /// Detalhes do evento: só a matrícula digitada, quando houver.
    pub fn detalhes(&self) -> Value {
        match self {
            DoAluno::Identificar { matricula } => json!({"matricula": matricula}),
            DoAluno::InformarNome { nome } => json!({"nome": nome}),
            _ => json!({}),
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ida_e_volta() {
        let todas = [
            ParaTela::Sessao {
                estado: "pausada".into(),
                disciplina: "POO".into(),
                turma: "TADS 2".into(),
                professor: "Prof".into(),
                inicio: 1.5,
                limite: Some(9.0),
                permitidos: vec!["classroom.google.com".into(), "docs.python.org".into()],
            },
            ParaTela::Aluno {
                matricula: "20231094040001".into(),
                nome: "Ana Lima".into(),
            },
            ParaTela::AlunoRecusado {
                motivo: "Esta matrícula já está em uso no LAB03-PC01. Chame o professor.".into(),
            },
            ParaTela::AlunoRecusado {
                motivo: "Você já entregou esta avaliação.".into(),
            },
            ParaTela::AlunoAguardando {
                motivo: "Sua avaliação começou no LAB03-PC01.".into(),
            },
            ParaTela::Mensagem {
                texto: "Faltam 10 min".into(),
                de: "Prof".into(),
            },
            ParaTela::BloquearTela {
                bloquear: true,
                texto: "Avaliação pausada".into(),
            },
            ParaTela::ChamadoAtendido,
            ParaTela::SiteBloqueado {
                dominio: "chatgpt.com".into(),
            },
            ParaTela::Monitorado,
            ParaTela::PedirCaptura {
                id: "captura-1".into(),
                imagem: std::sync::Arc::new(vec![1, 2, 3]),
            },
            ParaTela::CancelarCaptura {
                id: "captura-1".into(),
            },
            ParaTela::Encerrar,
        ];
        for p in todas {
            assert_eq!(ParaTela::de_json(&p.para_json()), Some(p));
        }
        for a in [
            DoAluno::AutorizarCaptura {
                id: "captura-1".into(),
                permitir: true,
            },
            DoAluno::AutorizarCaptura {
                id: "captura-1".into(),
                permitir: false,
            },
            DoAluno::Ciente,
            DoAluno::Chamar,
            DoAluno::CancelarChamado,
            DoAluno::Terminei,
            DoAluno::NaoSouEu,
            DoAluno::Identificar {
                matricula: "20251094010000".into(),
            },
            DoAluno::InformarNome {
                nome: "Ana D’Ávila".into(),
            },
        ] {
            assert_eq!(DoAluno::de_json(&a.para_json()), Some(a));
        }
    }

    #[test]
    fn linha_estranha_e_ignorada() {
        assert_eq!(ParaTela::de_json(&json!({"t": "outra"})), None);
        assert_eq!(ParaTela::de_json(&json!({"t": "aluno"})), None);
        // Recusa sem motivo ganha o texto padrão.
        assert!(
            matches!(ParaTela::de_json(&json!({"t": "aluno", "matricula": "", "recusado": true})),
                         Some(ParaTela::AlunoRecusado { motivo }) if motivo.contains("em uso"))
        );
        // Espera do professor sem motivo também ganha um texto; nunca vira aluno aceito.
        let espera = json!({"t": "aluno", "matricula": "", "nome": "", "recusado": true, "aguardando": true,
                            "matricula_pedida": "20231234"});
        assert!(
            matches!(ParaTela::de_json(&espera), Some(ParaTela::AlunoAguardando { motivo }) if !motivo.is_empty())
        );
        assert_eq!(ParaTela::de_json(&json!("texto")), None);
        assert_eq!(DoAluno::de_json(&json!({"t": "apagar_tudo"})), None);
        assert_eq!(
            DoAluno::de_json(&json!({"t": "identificar", "matricula": "1; drop"})),
            None
        );
        assert_eq!(DoAluno::de_json(&json!({"t": "identificar"})), None);
    }
}
