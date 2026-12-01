//! Regras sem dependência do sistema, usadas pelo lado Windows e testadas em qualquer lugar:
//! palavras nos títulos, domínio da barra de endereço, base64 e o endereço da página de bloqueio.

/// Fim do título da página de bloqueio (`bloqueado.html`): "chatgpt.com · Bloqueado pelo Atalaia".
pub const TITULO_DA_PAGINA_DE_BLOQUEIO: &str = "Bloqueado pelo Atalaia";

/// Primeira palavra da lista que aparece no título como palavra inteira ("ChatGPT" casa com
/// "ChatGPT - Google Chrome", mas "ia" não casa com "Mariana"). Mesma regra do núcleo.
pub fn palavra_em(titulo: &str, palavras: &[String]) -> Option<String> {
    // A página que o próprio Atalaia abriu no lugar do site não é o site.
    if titulo.contains(TITULO_DA_PAGINA_DE_BLOQUEIO) {
        return None;
    }
    let titulo = titulo.to_lowercase();
    palavras
        .iter()
        .find(|p| !p.is_empty() && contem_palavra(&titulo, &p.to_lowercase()))
        .cloned()
}

fn contem_palavra(texto: &str, palavra: &str) -> bool {
    let mut inicio = 0;
    while let Some(pos) = texto[inicio..].find(palavra) {
        let a = inicio + pos;
        let b = a + palavra.len();
        let antes = texto[..a]
            .chars()
            .next_back()
            .map_or(true, |c| !c.is_alphanumeric());
        let depois = texto[b..]
            .chars()
            .next()
            .map_or(true, |c| !c.is_alphanumeric());
        if antes && depois {
            return true;
        }
        inicio = b;
        if inicio >= texto.len() {
            break;
        }
    }
    false
}

/// Editores: o título traz nomes de arquivo ("gemini.py"), que não indicam uso de IA.
pub fn eh_editor(programa: &str) -> bool {
    let base = nome_base(programa);
    [
        "code",
        "code - insiders",
        "codium",
        "vscodium",
        "cursor",
        "windsurf",
        "idea64",
        "idea",
        "pycharm64",
        "pycharm",
        "eclipse",
        "netbeans64",
        "netbeans",
        "devenv",
        "notepad++",
        "sublime_text",
        "zed",
        "bluej",
        "codeblocks",
        "geany",
    ]
    .iter()
    .any(|e| base == *e)
}

/// Navegadores cujas abas o agente sabe ler (Chromium e Firefox).
pub fn eh_navegador(programa: &str) -> bool {
    let base = nome_base(programa);
    [
        "chrome",
        "msedge",
        "firefox",
        "brave",
        "vivaldi",
        "opera",
        "chromium",
        "librewolf",
        "waterfox",
    ]
    .iter()
    .any(|n| base == *n)
}

/// Nome do executável em minúsculas, sem pasta e sem ".exe".
pub fn nome_base(programa: &str) -> String {
    let base = programa
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_lowercase();
    base.strip_suffix(".exe")
        .map(str::to_string)
        .unwrap_or(base)
}

/// Domínio do que está na barra de endereço ("chatgpt.com/c/1", "https://a.b:8080/x").
/// Texto de busca ou qualquer coisa que não seja endereço dá `None`.
pub fn dominio_de_endereco(valor: &str) -> Option<String> {
    let valor = valor.trim();
    if valor.is_empty() || valor.contains(char::is_whitespace) {
        return None;
    }
    let sem_esquema = match valor.find("://") {
        Some(pos) => {
            let esquema = valor[..pos].to_lowercase();
            if esquema != "http" && esquema != "https" {
                return None; // file://, chrome://, about:...
            }
            &valor[pos + 3..]
        }
        None if valor.contains(':')
            && !valor
                .split(':')
                .nth(1)
                .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())) =>
        {
            return None
        }
        None => valor,
    };
    let host = sem_esquema.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?;
    let host = host.split(':').next()?.trim_end_matches('.').to_lowercase();
    let valido = host.contains('.')
        && !host.starts_with('.')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    valido.then_some(host)
}

/// O site da aba é o domínio consultado (ou um subdomínio dele, ou o contrário).
pub fn mesmo_site(host: &str, dominio: &str) -> bool {
    let (h, d) = (
        host.trim_start_matches("www."),
        dominio.trim_start_matches("www."),
    );
    h == d || h.ends_with(&format!(".{d}")) || d.ends_with(&format!(".{h}"))
}

/// Regras de site que a sessão do aluno aplica sozinha, sem esperar o núcleo: o que está na
/// barra de endereço de um navegador decide se a aba fecha. Vêm prontas do núcleo
/// (`politica.rs`): `bloqueados` já inclui as listas de fábrica (IA, proxies) e `liberados`, os
/// sites do professor e os do próprio sistema.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RegrasDeSite {
    pub bloqueados: Vec<String>,
    pub complementos: Vec<String>,
    pub sistema: Vec<String>,
    pub liberados: Vec<String>,
    /// "Somente sites permitidos": tudo o que não estiver em `liberados` fecha.
    pub somente_permitidos: bool,
}

impl RegrasDeSite {
    /// `{"bloqueados": [...], "liberados": [...], "somente_permitidos": bool}`; sem o objeto, nada fecha.
    pub fn de_json(valor: &serde_json::Value) -> Option<RegrasDeSite> {
        let lista = |campo: &str| -> Vec<String> {
            valor[campo]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|d| d.as_str())
                        .map(|d| d.trim().trim_end_matches('.').to_lowercase())
                        .filter(|d| !d.is_empty())
                        .collect()
                })
                .unwrap_or_default()
        };
        valor.is_object().then(|| RegrasDeSite {
            bloqueados: lista("bloqueados"),
            complementos: lista("complementos"),
            sistema: lista("sistema"),
            liberados: lista("liberados"),
            somente_permitidos: valor["somente_permitidos"].as_bool().unwrap_or(false),
        })
    }

    /// Por que a aba com este domínio fecha (`None`: pode ficar aberta).
    pub fn motivo(&self, host: &str) -> Option<&'static str> {
        let host = host.trim().trim_end_matches('.').to_lowercase();
        if host.is_empty() {
            return None;
        }
        if dominio_em(&host, &self.liberados) {
            return None;
        }
        if dominio_em(&host, &self.bloqueados) {
            return Some("bloqueado");
        }
        if dominio_em(&host, &self.complementos) {
            return Some("bloqueado");
        }
        // Tradutor usado como proxy: "chatgpt-com.translate.goog" carrega o destino no nome.
        if let Some(prefixo) = host.strip_suffix(".translate.goog") {
            let destino = prefixo
                .replace("--", "\u{1}")
                .replace('-', ".")
                .replace('\u{1}', "-");
            if dominio_em(&destino, &self.bloqueados) {
                return Some("bloqueado");
            }
        }
        (self.somente_permitidos && host.contains('.') && !dominio_em(&host, &self.sistema))
            .then_some("fora_da_lista")
    }
}

/// O domínio é um da lista ou subdomínio dele ("chat.openai.com" está em "openai.com").
fn dominio_em(dominio: &str, lista: &[String]) -> bool {
    lista.iter().any(|entrada| {
        if let Some(host) = entrada.strip_prefix('.') {
            return dominio == host;
        }
        dominio == entrada
            || (dominio.len() > entrada.len()
                && dominio.ends_with(entrada.as_str())
                && dominio.as_bytes()[dominio.len() - entrada.len() - 1] == b'.')
    })
}

pub fn base64(dados: &[u8]) -> String {
    const LETRAS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut saida = String::with_capacity(dados.len().div_ceil(3) * 4);
    for bloco in dados.chunks(3) {
        let n = (bloco[0] as u32) << 16
            | (*bloco.get(1).unwrap_or(&0) as u32) << 8
            | *bloco.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= bloco.len() {
                saida.push(LETRAS[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                saida.push('=');
            }
        }
    }
    saida
}

fn codificar(texto: &str) -> String {
    let mut saida = String::new();
    for b in texto.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            saida.push(b as char);
        } else {
            saida.push_str(&format!("%{b:02X}"));
        }
    }
    saida
}

/// Endereço `file:///` da página "Este site é bloqueado", com os parâmetros que ela lê.
/// `permitidos` vai separado por vírgula em `permitidos=`; a lista é cortada para o endereço não
/// passar de uns 6 mil caracteres, e `mais=` diz quantos ficaram de fora.
pub fn endereco_da_pagina(
    caminho: &str,
    site: &str,
    disciplina: &str,
    inicio: &str,
    permitidos: &[String],
) -> String {
    let caminho = caminho.replace('\\', "/");
    let caminho: String = caminho
        .split('/')
        .map(|parte| {
            if parte.ends_with(':') {
                parte.to_string()
            } else {
                codificar(parte)
            }
        })
        .collect::<Vec<_>>()
        .join("/");
    let mut endereco = format!(
        "file:///{}?site={}",
        caminho.trim_start_matches('/'),
        codificar(site)
    );
    if !disciplina.is_empty() {
        endereco.push_str(&format!("&disciplina={}", codificar(disciplina)));
    }
    if !inicio.is_empty() {
        // O rodapé da página mostra "Monitorado · Atalaia desde 14:05".
        endereco.push_str(&format!("&sigla=Atalaia&inicio={}", codificar(inicio)));
    }
    if !permitidos.is_empty() {
        let mut lista = String::new();
        let mut cabem = 0;
        for site in permitidos {
            let codificado = codificar(site);
            if lista.len() + codificado.len() + 3 > 6000 {
                break;
            }
            if cabem > 0 {
                lista.push_str("%2C");
            }
            lista.push_str(&codificado);
            cabem += 1;
        }
        endereco.push_str(&format!("&permitidos={lista}"));
        if cabem < permitidos.len() {
            endereco.push_str(&format!("&mais={}", permitidos.len() - cabem));
        }
    }
    endereco
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn palavras_inteiras_no_titulo() {
        let lista = vec!["ChatGPT".to_string(), "ia".to_string()];
        assert_eq!(
            palavra_em("ChatGPT - Google Chrome", &lista).as_deref(),
            Some("ChatGPT")
        );
        assert_eq!(palavra_em("Mariana - Documentos", &lista), None);
        assert_eq!(
            palavra_em("Usando IA na prova", &lista).as_deref(),
            Some("ia")
        );
        assert_eq!(
            palavra_em(
                "chatgpt.com · Bloqueado pelo Atalaia - Microsoft Edge",
                &lista
            ),
            None
        );
        assert!(
            eh_editor(r"C:\Program Files\Microsoft VS Code\Code.exe") && !eh_editor("chrome.exe")
        );
        assert!(
            eh_navegador("msedge.exe")
                && eh_navegador("Firefox.EXE")
                && !eh_navegador("notepad.exe")
        );
    }

    #[test]
    fn dominio_da_barra_de_endereco() {
        assert_eq!(
            dominio_de_endereco("chatgpt.com/c/123").as_deref(),
            Some("chatgpt.com")
        );
        assert_eq!(
            dominio_de_endereco("https://User@Docs.Python.org:8443/3/?q=1").as_deref(),
            Some("docs.python.org")
        );
        assert_eq!(dominio_de_endereco("localhost:8080"), None);
        assert_eq!(dominio_de_endereco("como usar listas em python"), None);
        assert_eq!(dominio_de_endereco("chrome://settings"), None);
        assert_eq!(dominio_de_endereco("file:///C:/x.html"), None);
        assert_eq!(dominio_de_endereco("about:blank"), None);
        assert_eq!(
            dominio_de_endereco("suap.ifrn.edu.br:443/x").as_deref(),
            Some("suap.ifrn.edu.br")
        );
        assert!(
            mesmo_site("chatgpt.com", "chatgpt.com")
                && mesmo_site("www.chatgpt.com", "chatgpt.com")
        );
        assert!(
            mesmo_site("chat.openai.com", "openai.com")
                && mesmo_site("openai.com", "api.openai.com")
        );
        assert!(
            !mesmo_site("docs.google.com", "gemini.google.com")
                && !mesmo_site("notchatgpt.com", "chatgpt.com")
        );
    }

    #[test]
    fn regras_de_site() {
        let r = RegrasDeSite::de_json(
            &serde_json::json!({"bloqueados": ["chatgpt.com", "openai.com"],
                                                        "liberados": ["ifrn.edu.br"]}),
        )
        .unwrap();
        assert_eq!(r.motivo("chatgpt.com"), Some("bloqueado"));
        assert_eq!(r.motivo("CHAT.openai.com."), Some("bloqueado"));
        assert_eq!(r.motivo("chatgpt-com.translate.goog"), Some("bloqueado"));
        assert_eq!(r.motivo("notchatgpt.com"), None);
        assert_eq!(r.motivo("docs.python.org"), None);
        let so = RegrasDeSite {
            somente_permitidos: true,
            ..r.clone()
        };
        assert_eq!(so.motivo("docs.python.org"), Some("fora_da_lista"));
        assert_eq!(so.motivo("suap.ifrn.edu.br"), None);
        assert_eq!(so.motivo("chatgpt.com"), Some("bloqueado"));
        assert_eq!(RegrasDeSite::de_json(&serde_json::Value::Null), None);
    }

    #[test]
    fn regras_respeitam_liberacoes_e_excecoes_do_sistema() {
        let r = RegrasDeSite::de_json(&serde_json::json!({
            "bloqueados": ["chatgpt.com"], "complementos": ["sider.ai", "translate.goog"],
            "liberados": ["sider.ai", "chatgpt.com"], "sistema": ["windowsupdate.com"],
            "somente_permitidos": true
        }))
        .unwrap();
        assert_eq!(r.motivo("chatgpt.com"), None);
        assert_eq!(r.motivo("app.sider.ai"), None);
        assert_eq!(r.motivo("chatgpt-com.translate.goog"), Some("bloqueado"));
        assert_eq!(r.motivo("download.windowsupdate.com"), None);
        assert_eq!(r.motivo("intranet"), None);
        assert_eq!(r.motivo("sider.ai.example.com"), Some("fora_da_lista"));
    }

    #[test]
    fn base64_e_pagina() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(endereco_da_pagina(r"C:\Program Files\Atalaia\bloqueado.html", "chatgpt.com", "POO & Cia", "14:05", &[]),
                   "file:///C:/Program%20Files/Atalaia/bloqueado.html?site=chatgpt.com&disciplina=POO%20%26%20Cia&sigla=Atalaia&inicio=14%3A05");
        let permitidos = [
            "classroom.google.com".to_string(),
            "docs.python.org".to_string(),
        ];
        assert!(endereco_da_pagina("/b.html", "x.com", "", "", &permitidos)
            .ends_with("&permitidos=classroom.google.com%2Cdocs.python.org"));
        let muitos: Vec<String> = (0..400)
            .map(|i| format!("site-numero-{i}-com-nome-bem-comprido.exemplo.com.br"))
            .collect();
        let endereco = endereco_da_pagina("/b.html", "x.com", "", "", &muitos);
        assert!(endereco.len() < 6200 && endereco.contains("&mais="));
    }
}
