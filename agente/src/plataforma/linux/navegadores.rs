//! Política gerenciada dos navegadores no Linux: arquivos JSON que só o root escreve.
//!
//! - Chrome, Chromium, Edge e Brave leem todo `*.json` de `.../policies/managed/`; o Atalaia grava
//!   o próprio `atalaia.json` ali e não toca nos arquivos da TI. Eles percebem a mudança sozinhos,
//!   com o navegador aberto.
//! - Firefox (inclusive o snap do Ubuntu) lê um único `/etc/firefox/policies/policies.json`. Se a
//!   TI já tiver um, ele é guardado, as chaves do Atalaia são somadas e, no fim, o original volta
//!   byte a byte. O Firefox só lê ao abrir.
//!
//! O que foi gravado fica anotado em `navegadores.json`, na pasta de dados: a remoção desfaz só
//! isso, mesmo depois de uma queda no meio da avaliação.

use crate::navegadores::Regras;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// Pastas de política do Chromium e derivados (relativas à raiz): (navegador, pasta, é Edge).
const CHROMIUM: &[(&str, &str, bool)] = &[
    ("Google Chrome", "etc/opt/chrome/policies/managed", false),
    ("Chromium", "etc/chromium/policies/managed", false),
    ("Chromium (Ubuntu)", "etc/chromium-browser/policies/managed", false),
    ("Microsoft Edge", "etc/opt/edge/policies/managed", true),
    ("Brave", "etc/brave/policies/managed", false),
];
const FIREFOX: &str = "etc/firefox/policies/policies.json";
const ARQUIVO: &str = "atalaia.json";

/// Onde gravar: a raiz do sistema (`/`) e o arquivo de anotação. Os testes usam uma pasta
/// temporária, para nunca mexer no `/etc` de quem desenvolve.
struct Lugar {
    raiz: PathBuf,
    anotacoes: PathBuf,
}

impl Lugar {
    fn do_sistema() -> Lugar {
        Lugar { raiz: PathBuf::from("/"), anotacoes: crate::estado::pasta().join("navegadores.json") }
    }
}

/// O que o Atalaia criou: arquivos, pastas que não existiam e o `policies.json` original do Firefox.
#[derive(Default)]
struct Anotado {
    arquivos: Vec<PathBuf>,
    pastas: Vec<PathBuf>,
    /// `Some(None)`: o arquivo do Firefox não existia; `Some(Some(texto))`: o original.
    firefox: Option<Option<String>>,
}

impl Anotado {
    fn ler(lugar: &Lugar) -> Anotado {
        let Some(v) = fs::read(&lugar.anotacoes).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
            return Anotado::default();
        };
        let caminhos = |chave: &str| v[chave].as_array().into_iter().flatten().filter_map(|c| c.as_str().map(PathBuf::from)).collect();
        Anotado {
            arquivos: caminhos("arquivos"),
            pastas: caminhos("pastas"),
            firefox: if v.get("firefox").is_some() { Some(v["firefox"]["original"].as_str().map(str::to_string)) } else { None },
        }
    }

    fn gravar(&self, lugar: &Lugar) -> Result<(), String> {
        let mut v = json!({"arquivos": self.arquivos, "pastas": self.pastas});
        if let Some(original) = &self.firefox {
            v["firefox"] = json!({"original": original});
        }
        crate::estado::gravar_atomico(&lugar.anotacoes, v.to_string().as_bytes()).map_err(|e| format!("anotação: {e}"))
    }
}

/// Cria a pasta (e as de cima que faltarem), anotando as que o Atalaia criou.
fn criar_pasta(pasta: &Path, anotado: &mut Anotado) -> Result<(), String> {
    let mut faltando = Vec::new();
    let mut atual = Some(pasta);
    while let Some(p) = atual.filter(|p| !p.exists()) {
        faltando.push(p.to_path_buf());
        atual = p.parent();
    }
    fs::create_dir_all(pasta).map_err(|e| format!("{}: {e}", pasta.display()))?;
    for p in faltando.into_iter().rev() {
        if !anotado.pastas.contains(&p) {
            anotado.pastas.push(p);
        }
    }
    Ok(())
}

fn gravar(caminho: &Path, conteudo: &Value) -> Result<(), String> {
    let texto = serde_json::to_string_pretty(conteudo).unwrap_or_default();
    // Escrita atômica: o navegador nunca lê um arquivo pela metade.
    let temporario = caminho.with_extension("json.atalaia-tmp");
    fs::write(&temporario, texto).and_then(|_| fs::rename(&temporario, caminho)).map_err(|e| format!("{}: {e}", caminho.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(caminho, fs::Permissions::from_mode(0o644));
    }
    Ok(())
}

/// Grava (`Some`) ou desfaz (`None`). Devolve os navegadores atingidos.
pub fn aplicar(regras: Option<&Regras>) -> Result<Vec<String>, String> {
    aplicar_em(&Lugar::do_sistema(), regras)
}

fn aplicar_em(lugar: &Lugar, regras: Option<&Regras>) -> Result<Vec<String>, String> {
    let Some(regras) = regras else {
        desfazer(lugar);
        return Ok(Vec::new());
    };
    let raiz = &lugar.raiz;
    let mut anotado = Anotado::ler(lugar);
    let mut atingidos = Vec::new();
    for (nome, pasta, edge) in CHROMIUM {
        let pasta = raiz.join(pasta);
        criar_pasta(&pasta, &mut anotado)?;
        let arquivo = pasta.join(ARQUIVO);
        gravar(&arquivo, &regras.chromium(*edge))?;
        if !anotado.arquivos.contains(&arquivo) {
            anotado.arquivos.push(arquivo);
        }
        atingidos.push(nome.to_string());
        anotado.gravar(lugar)?;
    }
    // Firefox: soma às políticas que já existam.
    let arquivo = raiz.join(FIREFOX);
    if anotado.firefox.is_none() {
        anotado.firefox = Some(fs::read_to_string(&arquivo).ok());
        anotado.gravar(lugar)?;
    }
    let original = anotado.firefox.clone().flatten();
    let mut politicas: Value = original.as_deref().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_else(|| json!({}));
    if !politicas["policies"].is_object() {
        politicas["policies"] = json!({});
    }
    for (chave, valor) in regras.firefox().as_object().into_iter().flatten() {
        politicas["policies"][chave] = valor.clone();
    }
    if let Some(pasta) = arquivo.parent() {
        criar_pasta(pasta, &mut anotado)?;
    }
    gravar(&arquivo, &politicas)?;
    anotado.gravar(lugar)?;
    atingidos.push("Firefox".into());
    Ok(atingidos)
}

/// Desfaz o que estiver anotado. Sem anotação, não há nada do Atalaia para tirar.
fn desfazer(lugar: &Lugar) {
    let anotado = Anotado::ler(lugar);
    for arquivo in &anotado.arquivos {
        let _ = fs::remove_file(arquivo);
    }
    if let Some(original) = &anotado.firefox {
        let arquivo = lugar.raiz.join(FIREFOX);
        match original {
            Some(texto) => {
                let _ = fs::write(&arquivo, texto);
            }
            None => {
                let _ = fs::remove_file(&arquivo);
            }
        }
    }
    // Pastas criadas pelo Atalaia: da mais funda para a mais rasa, só se ficaram vazias.
    let mut pastas = anotado.pastas.clone();
    pastas.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for pasta in pastas {
        let _ = fs::remove_dir(pasta);
    }
    let _ = fs::remove_file(&lugar.anotacoes);
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::politica::Politica;

    fn ambiente(nome: &str) -> (PathBuf, Lugar) {
        let base = std::env::temp_dir().join(format!("atalaia-navegadores-{nome}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("dados")).unwrap();
        let lugar = Lugar { raiz: base.join("raiz"), anotacoes: base.join("dados/navegadores.json") };
        (base, lugar)
    }

    #[test]
    fn grava_e_desfaz_sem_deixar_rastro() {
        let (base, lugar) = ambiente("limpo");
        fs::create_dir_all(base.join("raiz/etc")).unwrap();
        let regras = Regras::da_politica(&Politica::do_painel(&json!({"internet": "permitidos"}))).unwrap();
        let atingidos = aplicar_em(&lugar, Some(&regras)).unwrap();
        assert!(atingidos.contains(&"Firefox".to_string()) && atingidos.contains(&"Google Chrome".to_string()));
        let chrome: Value = serde_json::from_slice(&fs::read(base.join("raiz/etc/opt/chrome/policies/managed/atalaia.json")).unwrap()).unwrap();
        assert_eq!(chrome["URLBlocklist"], json!(["*"]));
        let firefox: Value = serde_json::from_slice(&fs::read(base.join("raiz").join(FIREFOX)).unwrap()).unwrap();
        assert_eq!(firefox["policies"]["WebsiteFilter"]["Block"], json!(["<all_urls>"]));
        // aplicar de novo (o professor mudou a lista) não perde a anotação
        aplicar_em(&lugar, Some(&regras)).unwrap();
        aplicar_em(&lugar, None).unwrap();
        // sobra só o /etc que já existia
        let sobrou: Vec<_> = fs::read_dir(base.join("raiz/etc")).unwrap().collect();
        assert!(sobrou.is_empty(), "sobrou: {sobrou:?}");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn devolve_a_politica_da_ti_do_firefox() {
        let (base, lugar) = ambiente("ti");
        let arquivo = base.join("raiz").join(FIREFOX);
        fs::create_dir_all(arquivo.parent().unwrap()).unwrap();
        let da_ti = "{\"policies\": {\"Homepage\": {\"URL\": \"https://ifrn.edu.br\"}}}";
        fs::write(&arquivo, da_ti).unwrap();
        // a TI também tem a própria política do Chrome: não é tocada
        let chrome_ti = base.join("raiz/etc/opt/chrome/policies/managed/ti.json");
        fs::create_dir_all(chrome_ti.parent().unwrap()).unwrap();
        fs::write(&chrome_ti, "{}").unwrap();
        let regras = Regras::da_politica(&Politica::do_painel(&json!({}))).unwrap();
        aplicar_em(&lugar, Some(&regras)).unwrap();
        let somado: Value = serde_json::from_slice(&fs::read(&arquivo).unwrap()).unwrap();
        assert_eq!(somado["policies"]["Homepage"]["URL"], "https://ifrn.edu.br");
        assert!(somado["policies"]["WebsiteFilter"]["Block"].as_array().is_some_and(|b| !b.is_empty()));
        aplicar_em(&lugar, None).unwrap();
        assert_eq!(fs::read_to_string(&arquivo).unwrap(), da_ti);
        assert!(chrome_ti.exists());
        assert!(!chrome_ti.with_file_name(ARQUIVO).exists());
        let _ = fs::remove_dir_all(&base);
    }
}
