//! Importar listas de arquivos CSV, TXT ou JSON: sites, programas e alunos.
//!
//! Aceita o que as pessoas costumam ter à mão: uma coluna exportada de planilha, linhas
//! separadas por vírgula, ponto e vírgula ou tabulação, ou JSON (lista de textos ou de objetos).

use serde_json::Value;

use crate::model::RegraPrograma;

/// Categoria dos programas que o professor acrescenta (à mão ou por arquivo).
pub const CATEGORIA_PROPRIA: &str = "Adicionados por você";
pub const CATEGORIA_EXTENSAO: &str = "Extensões de IDE";

/// Linhas de um CSV/TXT, cada uma já dividida em campos e sem aspas. Ignora vazias.
fn linhas(texto: &str) -> Vec<Vec<String>> {
    texto
        .lines()
        .map(|l| {
            let sep = [';', '\t', ','].into_iter().find(|c| l.contains(*c));
            let campos: Vec<String> = match sep {
                Some(c) => l
                    .split(c)
                    .map(|x| x.trim().trim_matches('"').trim().to_string())
                    .collect(),
                None => vec![l.trim().trim_matches('"').trim().to_string()],
            };
            campos
                .into_iter()
                .filter(|c| !c.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|c| !c.is_empty())
        .collect()
}

/// O JSON como lista: `[...]` direto, ou a primeira lista dentro de um objeto (`{"sites": [...]}`).
fn lista_json(texto: &str) -> Option<Vec<Value>> {
    match serde_json::from_str::<Value>(texto.trim()).ok()? {
        Value::Array(v) => Some(v),
        Value::Object(o) => o.into_iter().find_map(|(_, v)| match v {
            Value::Array(a) => Some(a),
            _ => None,
        }),
        _ => None,
    }
}

/// Primeiro campo de texto do objeto entre as chaves dadas.
fn campo(v: &Value, chaves: &[&str]) -> Option<String> {
    let o = v.as_object()?;
    chaves.iter().find_map(|k| {
        o.iter()
            .find(|(c, _)| c.eq_ignore_ascii_case(k))
            .and_then(|(_, x)| x.as_str())
            .map(str::to_string)
    })
}

/// Domínios de uma lista (ainda sem normalizar). Cabeçalhos como "site" ou "domínio" são pulados.
pub fn dominios(texto: &str) -> Vec<String> {
    if let Some(v) = lista_json(texto) {
        return v
            .iter()
            .filter_map(|x| {
                x.as_str()
                    .map(str::to_string)
                    .or_else(|| campo(x, &["dominio", "domínio", "site", "url", "domain"]))
            })
            .collect();
    }
    linhas(texto)
        .into_iter()
        .flatten()
        .filter(|c| c.contains('.'))
        .collect()
}

/// Um site da lista de permitidos, já reduzido ao domínio.
#[derive(Debug, Clone, PartialEq)]
pub struct Site {
    /// O domínio que vai para a lista (minúsculo, sem `www.`, sem porta).
    pub dominio: String,
    /// Caminho, consulta ou âncora que vieram junto e foram tirados (ex.: `/docs`).
    /// O agente vê só o nome do site (DNS e SNI), nunca a página: um caminho não teria efeito.
    pub descartado: Option<String>,
}

/// Lê o que o professor digitou ou colou como site permitido.
///
/// Aceita domínio puro (`ifrn.edu.br`), link (`https://www.w3schools.com/python`), curinga
/// (`*.ifrn.edu.br`, igual a `ifrn.edu.br`: subdomínios já entram) e porta (`site.com:8080`).
/// Recusa, com uma explicação curta, o que não é nome de site: texto com espaço, sem ponto,
/// com acento, número IP, `localhost`.
pub fn site(texto: &str) -> Result<Site, &'static str> {
    let t = texto.trim().trim_matches(['"', '\'']).trim().to_lowercase();
    if t.is_empty() {
        return Err("Digite o endereço de um site, como exemplo.com.br.");
    }
    if t.chars().any(char::is_whitespace) {
        return Err("Um endereço de site não tem espaços. Exemplo: docs.python.org.");
    }
    // Esquema (https://, http://...) e usuário (usuario@) não fazem parte do nome.
    let t = t.split_once("://").map_or(t.as_str(), |(_, resto)| resto);
    let (hospedeiro, resto) = match t.find(['/', '?', '#']) {
        Some(i) => t.split_at(i),
        None => (t, ""),
    };
    let hospedeiro = hospedeiro.rsplit('@').next().unwrap_or(hospedeiro);
    let hospedeiro = match hospedeiro.rsplit_once(':') {
        Some((nome, porta)) if !porta.is_empty() && porta.chars().all(|c| c.is_ascii_digit()) => {
            nome
        }
        Some(_) => return Err("Isso não parece um endereço de site. Exemplo: docs.python.org."),
        None => hospedeiro,
    };
    let mut nome = hospedeiro.trim_end_matches('.');
    nome = nome.strip_prefix("*.").unwrap_or(nome);
    if let Some(sem_www) = nome.strip_prefix("www.") {
        if sem_www.contains('.') {
            nome = sem_www;
        }
    }
    if nome.is_empty() {
        return Err("Digite o endereço de um site, como exemplo.com.br.");
    }
    if !nome.is_ascii() {
        return Err("Use o endereço sem acentos. Domínios com acento precisam da forma xn--.");
    }
    if nome
        .split('.')
        .all(|parte| !parte.is_empty() && parte.chars().all(|c| c.is_ascii_digit()))
    {
        return Err("Use o nome do site, não o número IP: o agente confere o nome.");
    }
    if !nome.contains('.') {
        return Err("Falta o final do endereço, como .com, .org ou .edu.br.");
    }
    let partes: Vec<&str> = nome.split('.').collect();
    let parte_valida = |p: &&str| {
        !p.is_empty()
            && p.len() <= 63
            && !p.starts_with('-')
            && !p.ends_with('-')
            && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    };
    if nome.len() > 253 || !partes.iter().all(parte_valida) {
        return Err("Isso não parece um endereço de site. Use só letras, números, hífen e pontos.");
    }
    let final_ = partes[partes.len() - 1];
    if !(final_.starts_with("xn--")
        || (final_.len() >= 2 && final_.chars().all(|c| c.is_ascii_alphabetic())))
    {
        return Err("O final do endereço não existe. Confira o .com, .org ou .br.");
    }
    let descartado = Some(resto.trim_end_matches('/'))
        .filter(|r| !r.is_empty())
        .map(str::to_string);
    Ok(Site {
        dominio: nome.to_string(),
        descartado,
    })
}

/// O domínio da lista que já cobre `dominio` (ele mesmo ou um domínio acima dele).
pub fn ja_coberto<'a>(dominio: &str, lista: &'a [String]) -> Option<&'a str> {
    lista
        .iter()
        .find(|d| {
            dominio == d.as_str()
                || dominio
                    .strip_suffix(d.as_str())
                    .is_some_and(|antes| antes.ends_with('.'))
        })
        .map(String::as_str)
}

/// Uma regra a partir do que o professor digitou: um executável ("Notion" vira "Notion.exe")
/// ou o identificador de uma extensão do VS Code ("github.copilot", ou o link do Marketplace).
pub fn programa(texto: &str, extensao: bool) -> Option<RegraPrograma> {
    let t = texto.trim().trim_matches('"').trim();
    if t.is_empty() {
        return None;
    }
    if extensao {
        // Link do Marketplace: ...items?itemName=publisher.nome
        let id = match t.split_once("itemName=") {
            Some((url, resto)) if url.starts_with("https://marketplace.visualstudio.com/") => {
                resto.split(['&', '#']).next().unwrap_or_default()
            }
            Some(_) => return None,
            None => t,
        }
        .trim()
        .to_lowercase();
        if !id.split_once('.').is_some_and(|(publicador, extensao)| {
            [publicador, extensao].iter().all(|parte| {
                !parte.is_empty()
                    && parte
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            })
        }) {
            return None;
        }
        let nome = id
            .rsplit('.')
            .next()
            .unwrap_or(&id)
            .replace(['-', '_'], " ");
        let nome = nome
            .split_whitespace()
            .map(maiuscula)
            .collect::<Vec<_>>()
            .join(" ");
        return Some(RegraPrograma {
            categoria: CATEGORIA_EXTENSAO.into(),
            nome,
            executavel: id,
            ativo: true,
        });
    }
    let arquivo = t.rsplit(['\\', '/']).next().unwrap_or(t).trim();
    let exe = if arquivo.contains('.') {
        arquivo.to_string()
    } else {
        format!("{arquivo}.exe")
    };
    let nome = exe
        .rsplit_once('.')
        .map(|(a, _)| a)
        .unwrap_or(&exe)
        .to_string();
    Some(RegraPrograma {
        categoria: CATEGORIA_PROPRIA.into(),
        nome: maiuscula(&nome),
        executavel: exe,
        ativo: true,
    })
}

fn maiuscula(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|p| p.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// Sem dizer o tipo: "algo.exe" é programa; "editor.nome" sem espaço, extensão.
fn programa_auto(texto: &str) -> Option<RegraPrograma> {
    let t = texto.trim();
    let ext = !t.to_lowercase().ends_with(".exe")
        && !t.contains(' ')
        && t.matches('.').count() == 1
        && !t.ends_with('.')
        || t.contains("itemName=");
    programa(t, ext)
}

/// Programas e extensões de uma lista. CSV: `executável`, `nome;executável` ou
/// `nome;executável;categoria`. JSON: textos ou objetos com nome, executável e categoria.
pub fn programas(texto: &str) -> Vec<RegraPrograma> {
    let com_nome = |nome: Option<String>, exe: &str, categoria: Option<String>| {
        let mut r = programa_auto(exe)?;
        if let Some(n) = nome.filter(|n| !n.is_empty()) {
            r.nome = n;
        }
        if let Some(c) = categoria.filter(|c| !c.is_empty()) {
            r.categoria = c;
        }
        Some(r)
    };
    if let Some(v) = lista_json(texto) {
        return v
            .iter()
            .filter_map(|x| match x.as_str() {
                Some(s) => programa_auto(s),
                None => com_nome(
                    campo(x, &["nome", "name"]),
                    &campo(
                        x,
                        &[
                            "executavel",
                            "executável",
                            "exe",
                            "processo",
                            "id",
                            "extensao",
                            "extensão",
                            "extension",
                        ],
                    )?,
                    campo(x, &["categoria", "category", "grupo"]),
                ),
            })
            .collect();
    }
    linhas(texto)
        .into_iter()
        .filter(|c| !cabecalho(c))
        .filter_map(|c| match c.len() {
            1 => programa_auto(&c[0]),
            2 => com_nome(Some(c[0].clone()), &c[1], None),
            _ => com_nome(Some(c[0].clone()), &c[1], Some(c[2].clone())),
        })
        .collect()
}

/// Linha de títulos de planilha ("nome;executável", "matrícula,nome").
fn cabecalho(campos: &[String]) -> bool {
    let t = campos.join(" ").to_lowercase();
    [
        "nome",
        "name",
        "executavel",
        "executável",
        "matricula",
        "matrícula",
        "programa",
        "site",
        "dominio",
        "domínio",
    ]
    .iter()
    .any(|p| campos.iter().any(|c| c.to_lowercase() == *p))
        && !t.chars().any(|c| c.is_ascii_digit())
}

/// Alunos de uma planilha (como a lista exportada do diário no SUAP) ou JSON, como linhas
/// "matrícula  nome" para a lista da turma criada à mão.
pub fn alunos(texto: &str) -> String {
    let pares: Vec<(String, String)> = if let Some(v) = lista_json(texto) {
        v.iter()
            .filter_map(|x| {
                Some((
                    campo(x, &["matricula", "matrícula", "registration", "id"])?,
                    campo(x, &["nome", "name", "aluno"])?,
                ))
            })
            .collect()
    } else {
        linhas(texto)
            .into_iter()
            .filter(|c| !cabecalho(c))
            .filter_map(|c| {
                let m = c
                    .iter()
                    .find(|x| x.len() >= 6 && x.chars().all(|d| d.is_ascii_digit()))?
                    .clone();
                // O nome é o campo com mais letras (planilhas trazem também curso, situação...).
                let n = c
                    .iter()
                    .filter(|x| **x != m)
                    .max_by_key(|x| x.chars().filter(|d| d.is_alphabetic()).count())?
                    .clone();
                Some((m, n))
            })
            .collect()
    };
    pares
        .into_iter()
        .map(|(m, n)| format!("{m}  {n}\n"))
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sites_de_csv_e_json() {
        assert_eq!(
            dominios("site\nsuap.ifrn.edu.br\ndocs.python.org"),
            vec!["suap.ifrn.edu.br", "docs.python.org"]
        );
        assert_eq!(
            dominios(r#"{"sites": ["a.com", {"url": "b.org"}]}"#),
            vec!["a.com", "b.org"]
        );
    }

    fn so_dominio(texto: &str) -> String {
        site(texto).unwrap().dominio
    }

    #[test]
    fn site_reduzido_ao_dominio() {
        assert_eq!(so_dominio("suap.ifrn.edu.br"), "suap.ifrn.edu.br");
        assert_eq!(so_dominio("  Docs.Python.org  "), "docs.python.org");
        assert_eq!(
            so_dominio("https://www.w3schools.com/python"),
            "w3schools.com"
        );
        assert_eq!(
            so_dominio("http://usuario@site.com.br:8080/a?b=1#c"),
            "site.com.br"
        );
        assert_eq!(so_dominio("*.ifrn.edu.br"), "ifrn.edu.br");
        assert_eq!(so_dominio("ifrn.edu.br."), "ifrn.edu.br");
        assert_eq!(so_dominio("www.com"), "www.com");
        assert_eq!(so_dominio("xn--maana-pta.com"), "xn--maana-pta.com");
    }

    #[test]
    fn caminho_tirado_fica_registrado() {
        let s = site("postgresql.org/docs/").unwrap();
        assert_eq!(
            (s.dominio.as_str(), s.descartado.as_deref()),
            ("postgresql.org", Some("/docs"))
        );
        assert_eq!(site("https://docs.python.org/").unwrap().descartado, None);
        assert_eq!(site("docs.python.org").unwrap().descartado, None);
    }

    #[test]
    fn o_que_nao_e_site_e_recusado() {
        for texto in [
            "",
            "   ",
            "nao e dominio",
            "localhost",
            "chatgpt",
            "192.168.0.10",
            "10.0.0.1:80",
            "manhã.com",
            "-site.com",
            "site-.com",
            "site..com",
            "site.c",
            "site.123",
            "site.com:abc",
            "https://",
            "a_b.com",
            "*.",
        ] {
            assert!(site(texto).is_err(), "deveria recusar {texto:?}");
        }
    }

    #[test]
    fn subdominio_de_site_da_lista_ja_esta_coberto() {
        let lista = vec!["ifrn.edu.br".to_string(), "python.org".to_string()];
        assert_eq!(ja_coberto("suap.ifrn.edu.br", &lista), Some("ifrn.edu.br"));
        assert_eq!(ja_coberto("python.org", &lista), Some("python.org"));
        assert_eq!(ja_coberto("cpython.org", &lista), None);
        assert_eq!(ja_coberto("edu.br", &lista), None);
    }

    #[test]
    fn programa_ou_extensao() {
        let p = programa("Notion", false).unwrap();
        assert_eq!(
            (p.nome.as_str(), p.executavel.as_str()),
            ("Notion", "Notion.exe")
        );
        let e = programa(
            "https://marketplace.visualstudio.com/items?itemName=Supermaven.supermaven",
            true,
        )
        .unwrap();
        assert_eq!(
            (e.nome.as_str(), e.executavel.as_str()),
            ("Supermaven", "supermaven.supermaven")
        );
        let v = programas("nome;executável\nSpotify;Spotify.exe\ngithub.copilot-chat");
        assert_eq!(v.len(), 2);
        assert_eq!(v[1].categoria, CATEGORIA_EXTENSAO);
        let j = programas(r#"[{"nome": "Brave", "exe": "brave.exe", "categoria": "Navegadores"}]"#);
        assert_eq!(j[0].categoria, "Navegadores");
    }

    #[test]
    fn alunos_de_planilha() {
        let t = alunos("Matrícula;Nome;Curso\n20251094000123;Ana Lima;TADS\n");
        assert_eq!(t, "20251094000123  Ana Lima\n");
    }
}
