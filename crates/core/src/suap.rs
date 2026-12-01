//! SUAP simulado: professor, turmas de hoje e alunos fictícios.

use crate::model::{Aluno, RegraPrograma, SiteBasico, Turma};

pub const PROFESSOR: &str = "Ricardo Andrade";
pub const LABORATORIO: &str = "Laboratório 03";

const NOMES: &[&str] = &[
    "Ana Beatriz Lima",
    "João Pedro Fernandes",
    "Maria Eduarda Souza",
    "Lucas Gabriel Oliveira",
    "Letícia Carvalho",
    "Gustavo Henrique Nunes",
    "Beatriz Alves",
    "Pedro Lucas Rocha",
    "Larissa Medeiros",
    "Matheus Queiroz",
    "Júlia Fontes",
    "Rafael Dantas",
    "Camila Bezerra",
    "Thiago Moura",
    "Isabela Pinheiro",
    "Vinícius Batista",
    "Yasmin Freitas",
    "Felipe Cavalcanti",
    "Gabriela Holanda",
    "Arthur Maia",
    "Sofia Diógenes",
    "Enzo Gabriel Costa",
    "Lívia Rêgo",
    "Davi Lucas Silveira",
    "Manuela Fernandes de Albuquerque Neta",
    "Caio Augusto",
    "Alícia Torres",
    "Bruno Sena",
    "Heloísa Paiva",
    "Samuel Araújo",
    "Clara Vasconcelos",
    "Kauã Ribeiro",
    "Lorena Gurgel",
    "Miguel Saldanha",
    "Valentina Brito",
    "Ícaro Nogueira",
    "Mariana Lopes",
    "Davi Rebouças",
    "Ester Fonseca",
    "Otávio Leite",
    "Rebeca Amaral",
    "Lu",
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
            lista_simulada: true,
            alunos_esperados: None,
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
            lista_simulada: true,
            alunos_esperados: None,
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
            lista_simulada: true,
            alunos_esperados: None,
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

/// Outros diários do professor no SUAP (outros dias, outras disciplinas), para quando a
/// avaliação não é de uma turma de hoje: reposição, segunda chamada, turma trocada de horário.
pub fn outras_turmas() -> Vec<Turma> {
    let t = |codigo: &str,
             disciplina: &str,
             sigla: &str,
             curso: &str,
             horario: &str,
             n: usize,
             ano: u32,
             semente: u32| Turma {
        codigo: codigo.into(),
        lista_simulada: true,
        alunos_esperados: None,
        disciplina: disciplina.into(),
        sigla: sigla.into(),
        curso: curso.into(),
        professor: PROFESSOR.into(),
        horario: horario.into(),
        laboratorio: LABORATORIO.into(),
        duracao_min: 90,
        alunos: alunos(
            if curso.starts_with("Técnico") {
                "Informática"
            } else {
                "TADS"
            },
            ano,
            n,
            semente,
        ),
    };
    vec![
        t(
            "20262.TADS.1M.LP",
            "Lógica de Programação",
            "LP",
            "Tecnologia em Análise e Desenvolvimento de Sistemas",
            "Segunda · 07:00 às 08:30",
            40,
            2026,
            3,
        ),
        t(
            "20262.INFO.2V.WEB",
            "Desenvolvimento Web",
            "WEB",
            "Técnico Integrado em Informática",
            "Terça · 13:00 às 14:30",
            36,
            2025,
            4,
        ),
        t(
            "20262.TADS.4N.ES",
            "Engenharia de Software",
            "ES",
            "Tecnologia em Análise e Desenvolvimento de Sistemas",
            "Quarta · 19:00 às 20:30",
            28,
            2024,
            5,
        ),
        t(
            "20262.INFO.3M.SO",
            "Sistemas Operacionais",
            "SO",
            "Técnico Integrado em Informática",
            "Sexta · 09:40 às 11:10",
            33,
            2024,
            6,
        ),
        t(
            "20261.TADS.2M.POO",
            "Programação Orientada a Objetos (2026.1)",
            "POO",
            "Tecnologia em Análise e Desenvolvimento de Sistemas",
            "Semestre passado · reposição",
            12,
            2025,
            7,
        ),
    ]
}

/// Turma criada à mão, sem o SUAP. `lista`: uma linha por aluno, com a matrícula (só
/// dígitos) e o nome em qualquer ordem; uma linha só com o nome também vale. Sem lista,
/// os alunos se identificam ao entrar; `esperados` é apenas uma estimativa de presença.
pub fn turma_manual(
    sigla: &str,
    disciplina: &str,
    curso: &str,
    lista: &str,
    esperados: usize,
) -> Turma {
    let v = ler_lista(lista, curso);
    let alunos_esperados = v.is_empty().then_some(esperados.clamp(1, 80));
    let sigla = sigla.trim();
    Turma {
        codigo: format!("MANUAL.{}", if sigla.is_empty() { "TURMA" } else { sigla }),
        lista_simulada: false,
        alunos_esperados,
        disciplina: if disciplina.trim().is_empty() {
            "Avaliação sem turma do SUAP".into()
        } else {
            disciplina.trim().into()
        },
        sigla: if sigla.is_empty() {
            "TURMA".into()
        } else {
            sigla.to_uppercase()
        },
        curso: if curso.trim().is_empty() {
            "Turma criada no Atalaia".into()
        } else {
            curso.trim().into()
        },
        professor: String::new(),
        horario: "Agora".into(),
        laboratorio: String::new(),
        duracao_min: 90,
        alunos: v,
    }
}

/// Alunos de uma lista colada: uma linha por aluno, matrícula (só dígitos) e nome em
/// qualquer ordem, separados por espaço, vírgula, ponto e vírgula ou tabulação.
pub fn ler_lista(lista: &str, curso: &str) -> Vec<Aluno> {
    lista
        .lines()
        .filter_map(|linha| {
            let partes: Vec<&str> = linha
                .split(|c: char| c.is_whitespace() || c == ';' || c == ',' || c == '\t')
                .filter(|p| !p.is_empty())
                .collect();
            if partes.is_empty() {
                return None;
            }
            let matricula = partes
                .iter()
                .find(|p| p.chars().all(|c| c.is_ascii_digit()))
                .map(|p| p.to_string())
                .unwrap_or_default();
            let nome: Vec<&str> = partes
                .iter()
                .copied()
                .filter(|p| !p.chars().all(|c| c.is_ascii_digit()))
                .collect();
            if nome.is_empty() {
                return None;
            }
            Some(Aluno {
                matricula,
                nome: nome.join(" "),
                curso: curso.to_string(),
                matiz: 0,
            })
        })
        .collect()
}

/// Procura um aluno pela matrícula (app do aluno). Para testes, qualquer matrícula no
/// formato do campus (`AAAA1094` + 6 dígitos) também vale e vira um aluno da primeira turma.
pub fn buscar_aluno(matricula: &str) -> Option<(Aluno, Turma)> {
    let turmas = turmas_de_hoje();
    let exata = turmas.iter().find_map(|t| {
        t.alunos
            .iter()
            .find(|a| a.matricula == matricula)
            .cloned()
            .map(|a| (a, t.clone()))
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
        let mut aluno = turma
            .alunos
            .get((semente % turma.alunos.len() as u64) as usize)?
            .clone();
        aluno.matricula = matricula.to_string();
        Some((aluno, turma))
    })
}

/// Ligado numa avaliação nova: o Google Classroom. As outras sugestões (`presets_de_sites`),
/// como a documentação do Django, começam desligadas.
pub fn sites_permitidos_padrao() -> Vec<String> {
    ["classroom.google.com"]
        .into_iter()
        .map(String::from)
        .collect()
}

/// Sites que o navegador e o login precisam para funcionar: ficam liberados à parte da lista
/// do professor (cada grupo pode ser desligado). Endereços exatos, não o domínio inteiro: liberar
/// "google.com" liberaria também "gemini.google.com". Sites de IA continuam bloqueados.
pub fn sites_basicos() -> Vec<SiteBasico> {
    let g = |nome: &str, dominios: &[&str]| SiteBasico {
        nome: nome.into(),
        dominios: dominios.iter().map(|d| d.to_string()).collect(),
        ligado: true,
    };
    vec![
        // Desligado por padrão: buscar a resposta é justamente o que a prova não deixa.
        SiteBasico {
            ligado: false,
            ..g(
                "Buscadores",
                &[
                    ".google.com",
                    ".google.com.br",
                    "www.google.com",
                    "www.google.com.br",
                    ".bing.com",
                    "www.bing.com",
                    "duckduckgo.com",
                ],
            )
        },
        g("Captcha", &["hcaptcha.com", "recaptcha.net"]),
        g(
            "Login",
            &[
                "accounts.google.com",
                "login.microsoftonline.com",
                "login.live.com",
                "aadcdn.msauth.net",
                "aadcdn.msftauth.net",
                "logincdn.msauth.net",
            ],
        ),
        g(
            "CDNs e fontes",
            &[
                "gstatic.com",
                "fonts.googleapis.com",
                "cdnjs.cloudflare.com",
                "cdn.jsdelivr.net",
                "code.jquery.com",
                "unpkg.com",
                "static.djangoproject.com",
            ],
        ),
        g(
            "Certificados de segurança",
            &[
                "ocsp.digicert.com",
                "crl3.digicert.com",
                "crl4.digicert.com",
                "ocsp.pki.goog",
                "crl.pki.goog",
                "ocsp.sectigo.com",
                "crl.sectigo.com",
                "ocsp.globalsign.com",
                "crl.globalsign.com",
                "ocsp.usertrust.com",
                "o.lencr.org",
                "c.lencr.org",
            ],
        ),
        g(
            "Conexão e hora do Windows",
            &["www.msftconnecttest.com", "time.windows.com"],
        ),
    ]
}

/// Páginas de busca bloqueadas quando o grupo "Buscadores" está desligado.
pub fn paginas_de_busca() -> Vec<&'static str> {
    vec![
        "www.google.com",
        "www.google.com.br",
        "www.bing.com",
        "duckduckgo.com",
        "search.yahoo.com",
        "search.brave.com",
    ]
}

/// Sugestões rápidas no modal de sites permitidos.
pub fn presets_de_sites() -> Vec<(String, String)> {
    [
        ("Django", "docs.djangoproject.com"),
        ("Classroom", "classroom.google.com"),
        ("SUAP", "suap.ifrn.edu.br"),
        ("AVA", "ava.ifrn.edu.br"),
        ("Java", "docs.oracle.com"),
        ("Python", "docs.python.org"),
        ("MDN", "developer.mozilla.org"),
        ("PostgreSQL", "postgresql.org"),
        ("C++", "cppreference.com"),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect()
}

pub fn programas_bloqueados_padrao() -> Vec<RegraPrograma> {
    crate::catalogo::regras_padrao()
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

#[cfg(test)]
mod testes_manual {
    use super::*;

    #[test]
    fn lista_manual_aceita_matricula_e_nome_em_qualquer_ordem() {
        let t = turma_manual(
            "bd",
            "",
            "",
            "20251094000001 Ana Lima\nBruno Sena; 20251094000002\n\nSó Nome\n123",
            0,
        );
        assert_eq!(t.sigla, "BD");
        assert!(!t.lista_simulada);
        assert_eq!(t.alunos.len(), 3);
        assert_eq!(t.alunos[1].nome, "Bruno Sena");
        assert_eq!(t.alunos[1].matricula, "20251094000002");
        assert_eq!(t.alunos[2].matricula, "");
    }

    #[test]
    fn sem_lista_preserva_estimativa_sem_inventar_alunos() {
        let turma = turma_manual("X", "Y", "Z", "", 25);
        assert!(turma.alunos.is_empty());
        assert_eq!(turma.alunos_esperados, Some(25));
        assert_eq!(turma.total_esperado(), 25);
        assert!(!turma.lista_simulada);
        assert!(
            turmas_de_hoje()
                .iter()
                .chain(outras_turmas().iter())
                .all(|t| t.lista_simulada)
        );
    }

    #[test]
    fn lista_invalida_nao_vira_alunos_ficticios() {
        let turma = turma_manual("X", "Y", "Z", "123\n ; \n", 0);
        assert!(turma.alunos.is_empty());
        assert_eq!(turma.alunos_esperados, Some(1));
        assert!(!turma.lista_simulada);
    }

    #[test]
    fn lista_nominal_nao_usa_estimativa_de_presenca() {
        let turma = turma_manual("X", "Y", "Z", "20251094000001 Ana Lima", 25);
        assert_eq!(turma.alunos_esperados, None);
        assert_eq!(turma.total_esperado(), 1);
    }

    #[test]
    fn rotulo_simulado_preserva_nome_e_avatar() {
        for (nome, curto, iniciais) in [("Ana Beatriz Lima", "Ana Lima", "AL"), ("Lu", "Lu", "L")] {
            let mut aluno = Aluno {
                nome: nome.into(),
                matricula: String::new(),
                curso: String::new(),
                matiz: 0,
            };
            assert_eq!(aluno.nome_curto(), curto);
            assert_eq!(aluno.iniciais(), iniciais);
            aluno.nome.push_str(" (simulado)");
            assert_eq!(aluno.nome_curto(), format!("{curto} (simulado)"));
            assert_eq!(aluno.iniciais(), iniciais);
        }
    }

    #[test]
    fn matricula_no_lugar_do_nome_nao_vira_inicial() {
        let aluno = |nome: &str| Aluno {
            nome: nome.into(),
            matricula: String::new(),
            curso: String::new(),
            matiz: 0,
        };
        assert_eq!(aluno("20241094040001").iniciais(), "?");
        assert_eq!(aluno("Ana 2 Lima").iniciais(), "AL");
    }
}
