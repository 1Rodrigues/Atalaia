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
                Some(c) => l.split(c).map(|x| x.trim().trim_matches('"').trim().to_string()).collect(),
                None => vec![l.trim().trim_matches('"').trim().to_string()],
            };
            campos.into_iter().filter(|c| !c.is_empty()).collect::<Vec<_>>()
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
    chaves.iter().find_map(|k| o.iter().find(|(c, _)| c.eq_ignore_ascii_case(k)).and_then(|(_, x)| x.as_str()).map(str::to_string))
}

/// Domínios de uma lista (ainda sem normalizar). Cabeçalhos como "site" ou "domínio" são pulados.
pub fn dominios(texto: &str) -> Vec<String> {
    if let Some(v) = lista_json(texto) {
        return v
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string).or_else(|| campo(x, &["dominio", "domínio", "site", "url", "domain"])))
            .collect();
    }
    linhas(texto).into_iter().flatten().filter(|c| c.contains('.')).collect()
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
        let id = t.rsplit("itemName=").next().unwrap_or(t).trim().to_lowercase();
        if id.contains(' ') || id.is_empty() {
            return None;
        }
        let nome = id.rsplit('.').next().unwrap_or(&id).replace(['-', '_'], " ");
        let nome = nome.split_whitespace().map(maiuscula).collect::<Vec<_>>().join(" ");
        return Some(RegraPrograma { categoria: CATEGORIA_EXTENSAO.into(), nome, executavel: id, ativo: true });
    }
    let arquivo = t.rsplit(['\\', '/']).next().unwrap_or(t).trim();
    let exe = if arquivo.contains('.') { arquivo.to_string() } else { format!("{arquivo}.exe") };
    let nome = exe.rsplit_once('.').map(|(a, _)| a).unwrap_or(&exe).to_string();
    Some(RegraPrograma { categoria: CATEGORIA_PROPRIA.into(), nome: maiuscula(&nome), executavel: exe, ativo: true })
}

fn maiuscula(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|p| p.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Sem dizer o tipo: "algo.exe" é programa; "editor.nome" sem espaço, extensão.
fn programa_auto(texto: &str) -> Option<RegraPrograma> {
    let t = texto.trim();
    let ext = !t.to_lowercase().ends_with(".exe") && !t.contains(' ') && t.matches('.').count() == 1 && !t.ends_with('.') || t.contains("itemName=");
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
                    &campo(x, &["executavel", "executável", "exe", "processo", "id", "extensao", "extensão", "extension"])?,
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
    ["nome", "name", "executavel", "executável", "matricula", "matrícula", "programa", "site", "dominio", "domínio"]
        .iter()
        .any(|p| campos.iter().any(|c| c.to_lowercase() == *p))
        && !t.chars().any(|c| c.is_ascii_digit())
}

/// Alunos de uma planilha (como a lista exportada do diário no SUAP) ou JSON, como linhas
/// "matrícula  nome" para a lista da turma criada à mão.
pub fn alunos(texto: &str) -> String {
    let pares: Vec<(String, String)> = if let Some(v) = lista_json(texto) {
        v.iter()
            .filter_map(|x| Some((campo(x, &["matricula", "matrícula", "registration", "id"])?, campo(x, &["nome", "name", "aluno"])?)))
            .collect()
    } else {
        linhas(texto)
            .into_iter()
            .filter(|c| !cabecalho(c))
            .filter_map(|c| {
                let m = c.iter().find(|x| x.len() >= 6 && x.chars().all(|d| d.is_ascii_digit()))?.clone();
                // O nome é o campo com mais letras (planilhas trazem também curso, situação...).
                let n = c.iter().filter(|x| **x != m).max_by_key(|x| x.chars().filter(|d| d.is_alphabetic()).count())?.clone();
                Some((m, n))
            })
            .collect()
    };
    pares.into_iter().map(|(m, n)| format!("{m}  {n}\n")).collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn sites_de_csv_e_json() {
        assert_eq!(dominios("site\nsuap.ifrn.edu.br\ndocs.python.org"), vec!["suap.ifrn.edu.br", "docs.python.org"]);
        assert_eq!(dominios(r#"{"sites": ["a.com", {"url": "b.org"}]}"#), vec!["a.com", "b.org"]);
    }

    #[test]
    fn programa_ou_extensao() {
        let p = programa("Notion", false).unwrap();
        assert_eq!((p.nome.as_str(), p.executavel.as_str()), ("Notion", "Notion.exe"));
        let e = programa("https://marketplace.visualstudio.com/items?itemName=Supermaven.supermaven", true).unwrap();
        assert_eq!((e.nome.as_str(), e.executavel.as_str()), ("Supermaven", "supermaven.supermaven"));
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
