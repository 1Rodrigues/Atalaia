//! Extensões e plugins de IA: em editores (VS Code e derivados, JetBrains, Visual Studio, Eclipse,
//! NetBeans) e em navegadores (Chrome, Edge, Brave, Firefox...).
//!
//! Três perguntas, três sinais:
//! - **Está instalada?** A pasta da extensão existe no perfil do usuário. No início da avaliação
//!   isso é só um aviso (o laboratório pode tê-la de antes); aparecer DURANTE a avaliação é alerta.
//! - **Foi ativada?** O VS Code e derivados anotam `_doActivateExtension <id>` no registro do
//!   "extension host" no instante em que carregam a extensão. O agente lê só essas linhas.
//! - **Houve login?** O arquivo de credenciais do Copilot foi criado ou alterado durante a
//!   avaliação. Só a data do arquivo é consultada; o conteúdo nunca é lido.
//!
//! O uso (motor do plugin em execução, consultas aos servidores do plugin) é visto pelos
//! detectores de processos e de rede.

use super::{Contexto, Detector, EmThread};
use crate::politica::{self, Politica};
use crate::protocolo::{ALERTA, AVISO, INFO};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

/// Pastas fora do padrão descobertas pelo detector de processos (editor portátil,
/// `--extensions-dir`, `--user-data-dir`, `--load-extension`).
static EXTRAS: Mutex<Vec<(PathBuf, Origem)>> = Mutex::new(Vec::new());

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origem {
    /// Pasta `extensions` de um editor da família VS Code.
    Editor,
    /// Pasta de dados de um navegador da família Chromium (contém os perfis).
    Navegador,
    /// Uma extensão de navegador carregada direto de uma pasta (`--load-extension`).
    ExtensaoSolta,
}

pub fn registrar_pasta(pasta: PathBuf, origem: Origem) {
    let mut extras = EXTRAS.lock().unwrap();
    if !extras.iter().any(|(p, o)| *p == pasta && *o == origem) && extras.len() < 64 {
        extras.push((pasta, origem));
    }
}

pub fn esquecer_pastas() {
    EXTRAS.lock().unwrap().clear();
}

const EDITORES: &[(&str, &str, &str)] = &[
    // (pasta no perfil, pasta de dados, nome para o professor)
    (".vscode", "Code", "VS Code"), (".vscode-insiders", "Code - Insiders", "VS Code Insiders"),
    (".vscode-oss", "VSCodium", "VSCodium"), (".cursor", "Cursor", "Cursor"), (".windsurf", "Windsurf", "Windsurf"),
    (".trae", "Trae", "Trae"), (".kiro", "Kiro", "Kiro"), (".antigravity", "Antigravity", "Antigravity"),
    (".positron", "Positron", "Positron"),
];

const NAVEGADORES_WINDOWS: &[(&str, &str)] = &[
    (r"AppData\Local\Google\Chrome\User Data", "Chrome"), (r"AppData\Local\Microsoft\Edge\User Data", "Edge"),
    (r"AppData\Local\BraveSoftware\Brave-Browser\User Data", "Brave"), (r"AppData\Local\Vivaldi\User Data", "Vivaldi"),
    (r"AppData\Local\Chromium\User Data", "Chromium"), (r"AppData\Roaming\Opera Software", "Opera"),
    (r"AppData\Local\Google\Chrome Beta\User Data", "Chrome Beta"), (r"AppData\Local\Google\Chrome SxS\User Data", "Chrome Canary"),
];
const NAVEGADORES_LINUX: &[(&str, &str)] = &[
    (".config/google-chrome", "Chrome"), (".config/chromium", "Chromium"), (".config/microsoft-edge", "Edge"),
    (".config/BraveSoftware/Brave-Browser", "Brave"), (".config/vivaldi", "Vivaldi"),
];

/// Palavras no nome de um plugin (JetBrains, Visual Studio, Eclipse, NetBeans) que indicam IA.
const PALAVRAS_PLUGIN: &[&str] = &[
    "copilot", "codeium", "tabnine", "chatgpt", "codegpt", "cody", "amazonq", "amazon-q", "amazon q",
    "codewhisperer", "gemini", "claude", "aiassistant", "ai-assistant", "ai assistant", "ml-llm", "windsurf",
    "blackbox", "supermaven", "bito", "junie", "full-line", "fullline", "intellicode", "continue",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Achado {
    pub chave: String,
    pub rotulo: String,
    pub onde: String,
    pub identificador: String,
    pub caminho: String,
}

fn subpastas(pasta: &Path) -> Vec<(String, PathBuf)> {
    fs::read_dir(pasta).map(|itens| {
        itens.flatten().filter(|i| i.path().is_dir())
            .map(|i| (i.file_name().to_string_lossy().into_owned(), i.path())).collect()
    }).unwrap_or_default()
}

fn itens(pasta: &Path) -> Vec<(String, PathBuf)> {
    fs::read_dir(pasta).map(|itens| {
        itens.flatten().map(|i| (i.file_name().to_string_lossy().into_owned(), i.path())).collect()
    }).unwrap_or_default()
}

fn ler_json(arquivo: &Path, limite: u64) -> Option<Value> {
    if fs::metadata(arquivo).ok()?.len() > limite {
        return None;
    }
    let texto = fs::read(arquivo).ok()?;
    // Alguns manifestos vêm com marca de ordem de bytes (BOM) no começo.
    let texto = texto.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&texto);
    serde_json::from_slice(texto).ok()
}

fn palavra_de_plugin(nome: &str) -> bool {
    let nome = nome.to_lowercase();
    PALAVRAS_PLUGIN.iter().any(|p| nome.contains(p))
}

/// "github.copilot-chat-0.22.4-win32-x64" -> "github.copilot-chat": a versão começa no primeiro
/// hífen seguido de número.
fn sem_versao(nome: &str) -> &str {
    let bytes = nome.as_bytes();
    (1..bytes.len()).find(|&i| bytes[i - 1] == b'-' && bytes[i].is_ascii_digit()).map_or(nome, |i| &nome[..i - 1])
}

/// Extensões instaladas numa pasta `extensions` da família VS Code.
fn extensoes_de_editor(pasta: &Path, editor: &str, politica: &Politica, saida: &mut Vec<Achado>) {
    // Extensões desinstaladas ficam na pasta até o editor reiniciar, listadas em ".obsolete".
    let obsoletas = ler_json(&pasta.join(".obsolete"), 1 << 20).unwrap_or(Value::Null);
    for (nome, caminho) in subpastas(pasta) {
        if obsoletas[&nome].as_bool() == Some(true) {
            continue;
        }
        if let Some(rotulo) = politica.classificar_extensao(&nome) {
            // A pasta leva a versão ("github.copilot-1.250.0"): a atualização automática do
            // editor durante a prova cria outra pasta da mesma extensão, que não é instalação nova.
            saida.push(Achado { chave: format!("editor|{}|{}", pasta.display(), sem_versao(&nome).to_lowercase()), rotulo,
                                onde: editor.to_string(), identificador: nome, caminho: caminho.display().to_string() });
        }
    }
}

/// Nome legível de uma extensão de navegador a partir do manifesto (resolve `__MSG_...__`).
fn nome_da_extensao(pasta_versao: &Path) -> Option<String> {
    let manifesto = ler_json(&pasta_versao.join("manifest.json"), 2 << 20)?;
    let nome = manifesto["name"].as_str()?.to_string();
    let Some(chave) = nome.strip_prefix("__MSG_").and_then(|n| n.strip_suffix("__")) else { return Some(nome) };
    let idioma = manifesto["default_locale"].as_str().unwrap_or("en");
    for tentativa in [idioma, "en", "en_US", "pt_BR"] {
        let mensagens = ler_json(&pasta_versao.join("_locales").join(tentativa).join("messages.json"), 4 << 20);
        if let Some(mensagens) = mensagens.as_ref().and_then(Value::as_object) {
            if let Some((_, valor)) = mensagens.iter().find(|(k, _)| k.eq_ignore_ascii_case(chave)) {
                if let Some(texto) = valor["message"].as_str() {
                    return Some(texto.to_string());
                }
            }
        }
    }
    Some(nome)
}

fn extensao_solta(pasta: &Path, navegador: &str, cache: &mut HashMap<PathBuf, Option<String>>, saida: &mut Vec<Achado>) {
    let nome = cache.entry(pasta.to_path_buf()).or_insert_with(|| nome_da_extensao(pasta)).clone();
    let id = pasta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if let Some(rotulo) = politica::classificar_extensao_navegador(&id, nome.as_deref().unwrap_or("")) {
        saida.push(Achado { chave: format!("solta|{}", pasta.display()), rotulo, onde: navegador.to_string(),
                            identificador: id, caminho: pasta.display().to_string() });
    }
}

/// Extensões instaladas nos perfis de um navegador da família Chromium.
fn extensoes_de_navegador(dados: &Path, navegador: &str, cache: &mut HashMap<PathBuf, Option<String>>, saida: &mut Vec<Achado>) {
    let mut perfis: Vec<PathBuf> = subpastas(dados).into_iter()
        .filter(|(nome, _)| nome == "Default" || nome.starts_with("Profile ") || nome == "Guest Profile" || nome.starts_with("Opera "))
        .map(|(_, caminho)| caminho).collect();
    if dados.join("Extensions").is_dir() {
        perfis.push(dados.to_path_buf());
    }
    for perfil in perfis {
        for (id, pasta_id) in subpastas(&perfil.join("Extensions")) {
            if id.len() != 32 {
                continue;
            }
            // Dentro há uma pasta por versão; a mais nova por nome basta para ler o manifesto.
            let Some((_, versao)) = subpastas(&pasta_id).into_iter().max_by(|a, b| a.0.cmp(&b.0)) else { continue };
            let nome = cache.entry(versao.clone()).or_insert_with(|| nome_da_extensao(&versao)).clone();
            if let Some(rotulo) = politica::classificar_extensao_navegador(&id, nome.as_deref().unwrap_or("")) {
                saida.push(Achado { chave: format!("navegador|{}|{id}", perfil.display()), rotulo,
                                    onde: navegador.to_string(), identificador: id, caminho: pasta_id.display().to_string() });
            }
        }
    }
}

/// Complementos do Firefox: lidos do `extensions.json` do perfil (só os instalados pelo usuário).
fn extensoes_do_firefox(perfis: &Path, cache: &mut HashMap<PathBuf, (Option<SystemTime>, Vec<(String, String)>)>, saida: &mut Vec<Achado>) {
    for (_, perfil) in subpastas(perfis) {
        let arquivo = perfil.join("extensions.json");
        let Ok(dados) = fs::metadata(&arquivo) else { continue };
        let modificado = dados.modified().ok();
        let entrada = cache.entry(arquivo.clone()).or_insert((None, Vec::new()));
        if entrada.0 != modificado || modificado.is_none() {
            entrada.0 = modificado;
            entrada.1.clear();
            if let Some(json) = ler_json(&arquivo, 16 << 20) {
                for complemento in json["addons"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
                    if complemento["type"] != "extension" || complemento["location"] != "app-profile"
                        || complemento["active"].as_bool() == Some(false) {
                        continue;
                    }
                    let id = complemento["id"].as_str().unwrap_or("").to_string();
                    let nome = complemento["defaultLocale"]["name"].as_str().unwrap_or("").to_string();
                    entrada.1.push((id, nome));
                }
            }
        }
        for (id, nome) in &entrada.1 {
            if let Some(rotulo) = politica::classificar_extensao_navegador(id, nome) {
                saida.push(Achado { chave: format!("firefox|{}|{id}", perfil.display()), rotulo, onde: "Firefox".into(),
                                    identificador: id.clone(), caminho: perfil.display().to_string() });
            }
        }
    }
}

/// Plugins em que só o nome da pasta ou do arquivo diz o que é (JetBrains, Eclipse, NetBeans).
fn plugins_por_nome(pasta: &Path, onde: &str, politica: &Politica, saida: &mut Vec<Achado>) {
    for (nome, caminho) in itens(pasta) {
        let rotulo = politica.classificar_extensao(&nome).or_else(|| palavra_de_plugin(&nome).then(|| nome.clone()));
        if let Some(rotulo) = rotulo {
            saida.push(Achado { chave: format!("plugin|{}|{}", pasta.display(), nome.to_lowercase()), rotulo,
                                onde: onde.to_string(), identificador: nome, caminho: caminho.display().to_string() });
        }
    }
}

/// Extensões do Visual Studio: o nome está no manifesto de cada pasta.
fn extensoes_do_visual_studio(pasta: &Path, cache: &mut HashMap<PathBuf, Option<String>>, saida: &mut Vec<Achado>) {
    for (_, versao) in subpastas(pasta) {
        for (id, extensao) in subpastas(&versao.join("Extensions")) {
            let nome = cache.entry(extensao.clone()).or_insert_with(|| {
                let texto = fs::read_to_string(extensao.join("extension.vsixmanifest")).ok()?;
                let inicio = texto.find("<DisplayName>")? + "<DisplayName>".len();
                let fim = texto[inicio..].find("</DisplayName>")? + inicio;
                Some(texto[inicio..fim].trim().to_string())
            }).clone();
            if let Some(nome) = nome.filter(|n| palavra_de_plugin(n)) {
                saida.push(Achado { chave: format!("vs|{}", extensao.display()), rotulo: nome, onde: "Visual Studio".into(),
                                    identificador: id, caminho: extensao.display().to_string() });
            }
        }
    }
}

#[derive(Default)]
pub struct Varredor {
    manifestos: HashMap<PathBuf, Option<String>>,
    firefox: HashMap<PathBuf, (Option<SystemTime>, Vec<(String, String)>)>,
}

impl Varredor {
    /// Tudo o que há de IA instalado nos perfis dados (e nas pastas extras registradas).
    pub fn varrer(&mut self, casas: &[PathBuf], politica: &Politica) -> Vec<Achado> {
        let mut saida = Vec::new();
        for casa in casas {
            for (pasta, _, editor) in EDITORES {
                extensoes_de_editor(&casa.join(pasta).join("extensions"), editor, politica, &mut saida);
            }
            let navegadores = if cfg!(windows) { NAVEGADORES_WINDOWS } else { NAVEGADORES_LINUX };
            for (pasta, navegador) in navegadores {
                extensoes_de_navegador(&casa.join(pasta), navegador, &mut self.manifestos, &mut saida);
            }
            let (firefox, jetbrains): (PathBuf, Vec<PathBuf>) = if cfg!(windows) {
                (casa.join(r"AppData\Roaming\Mozilla\Firefox\Profiles"),
                 vec![casa.join(r"AppData\Roaming\JetBrains"), casa.join(r"AppData\Local\JetBrains"), casa.join(r"AppData\Roaming\Google")])
            } else {
                (casa.join(".mozilla/firefox"), vec![casa.join(".local/share/JetBrains"), casa.join(".local/share/Google")])
            };
            extensoes_do_firefox(&firefox, &mut self.firefox, &mut saida);
            for raiz in jetbrains {
                for (produto, pasta) in subpastas(&raiz) {
                    if raiz.ends_with("Google") && !produto.starts_with("AndroidStudio") {
                        continue;
                    }
                    plugins_por_nome(&pasta.join("plugins"), &format!("JetBrains ({produto})"), politica, &mut saida);
                    plugins_por_nome(&pasta, &format!("JetBrains ({produto})"), politica, &mut saida);
                }
            }
            extensoes_do_visual_studio(&casa.join(r"AppData\Local\Microsoft\VisualStudio"), &mut self.manifestos, &mut saida);
            plugins_por_nome(&casa.join(".p2").join("pool").join("plugins"), "Eclipse", politica, &mut saida);
            plugins_por_nome(&casa.join("eclipse").join("dropins"), "Eclipse", politica, &mut saida);
            for (_, versao) in subpastas(&casa.join(if cfg!(windows) { r"AppData\Roaming\NetBeans" } else { ".netbeans" })) {
                plugins_por_nome(&versao.join("modules"), "NetBeans", politica, &mut saida);
            }
        }
        for (pasta, origem) in EXTRAS.lock().unwrap().clone() {
            match origem {
                Origem::Editor => extensoes_de_editor(&pasta, "editor portátil", politica, &mut saida),
                Origem::Navegador => extensoes_de_navegador(&pasta, "navegador com perfil próprio", &mut self.manifestos, &mut saida),
                Origem::ExtensaoSolta => extensao_solta(&pasta, "extensão carregada de uma pasta", &mut self.manifestos, &mut saida),
            }
        }
        saida.sort_by(|a, b| a.chave.cmp(&b.chave));
        saida.dedup_by(|a, b| a.chave == b.chave);
        saida
    }
}

// ------------------------------------------------------------------ ativação (registro do editor)

/// Copilot e Copilot Chat têm o mesmo rótulo: um aviso de instalação por rótulo, lugar e fase.
/// A instalação durante a avaliação avisa mesmo que o rótulo já tenha aparecido no início.
fn chave_de_aviso(rotulo: &str, onde: &str, primeira: bool) -> String {
    format!("{rotulo}|{onde}|{}", if primeira { "inicio" } else { "durante" })
}

/// A abertura do editor a que pertence um registro de ativação: o VS Code cria
/// `logs/<hora>/windowN/exthost/exthost.log` a cada abertura, e as janelas da mesma abertura
/// contam uma vez. Um aviso de ativação por abertura.
fn abertura_do_editor(arquivo: &Path) -> &Path {
    if arquivo.parent().is_some_and(|p| p.ends_with("exthost")) {
        arquivo.ancestors().nth(3).unwrap_or(arquivo)
    } else {
        arquivo
    }
}

/// Extrai o identificador de uma linha `... ExtensionService#_doActivateExtension <id>, ...`.
pub fn extensao_ativada(linha: &str) -> Option<&str> {
    let resto = linha.split("_doActivateExtension ").nth(1)?;
    let id = resto.split(|c: char| c == ',' || c.is_whitespace()).next()?;
    (!id.is_empty()).then_some(id)
}

/// Registros do "extension host" da sessão mais recente de cada editor.
fn registros_de_ativacao(casas: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut raizes: Vec<(PathBuf, String)> = Vec::new();
    for casa in casas {
        for (_, dados, editor) in EDITORES {
            let base = if cfg!(windows) { casa.join(r"AppData\Roaming").join(dados) } else { casa.join(".config").join(dados) };
            raizes.push((base.join("logs"), editor.to_string()));
        }
    }
    for (pasta, origem) in EXTRAS.lock().unwrap().clone() {
        if origem == Origem::Editor {
            if let Some(acima) = pasta.parent() {
                raizes.push((acima.join("user-data").join("logs"), "editor portátil".into()));
                raizes.push((acima.join("logs"), "editor portátil".into()));
            }
        }
    }
    let mut saida = Vec::new();
    for (raiz, editor) in raizes {
        // As pastas têm nome de data (20261116T101500): a maior é a mais recente.
        let Some((_, recente)) = subpastas(&raiz).into_iter().max_by(|a, b| a.0.cmp(&b.0)) else { continue };
        for (nome, janela) in subpastas(&recente) {
            if nome.starts_with("window") {
                let arquivo = janela.join("exthost").join("exthost.log");
                if arquivo.is_file() {
                    saida.push((arquivo, editor.clone()));
                }
            }
        }
    }
    saida
}

fn ler_a_partir(arquivo: &Path, posicao: u64) -> Option<(String, u64)> {
    let mut f = fs::File::open(arquivo).ok()?;
    let tamanho = f.metadata().ok()?.len();
    let inicio = if tamanho < posicao { 0 } else { posicao };
    if tamanho == inicio {
        return Some((String::new(), tamanho));
    }
    f.seek(SeekFrom::Start(inicio)).ok()?;
    let mut bytes = Vec::new();
    f.take(4 << 20).read_to_end(&mut bytes).ok()?;
    let lidos = bytes.len() as u64;
    Some((String::from_utf8_lossy(&bytes).into_owned(), inicio + lidos))
}

/// Arquivos de credenciais de assistentes: só a data importa (login feito durante a avaliação).
fn arquivos_de_login(casas: &[PathBuf]) -> Vec<(PathBuf, &'static str)> {
    let mut saida = Vec::new();
    for casa in casas {
        let bases: Vec<PathBuf> = if cfg!(windows) {
            vec![casa.join(r"AppData\Local"), casa.join(r"AppData\Roaming"), casa.clone()]
        } else {
            vec![casa.join(".config"), casa.clone()]
        };
        for base in bases {
            for (relativo, rotulo) in [("github-copilot/hosts.json", "GitHub Copilot"), ("github-copilot/apps.json", "GitHub Copilot"),
                                       (".codeium/config.json", "Codeium / Windsurf"), (".claude/.credentials.json", "Claude Code"),
                                       (".claude.json", "Claude Code"), (".codex/auth.json", "Codex"),
                                       (".gemini/oauth_creds.json", "Gemini CLI"), (".aws/sso/cache", "Amazon Q"),
                                       (".tabnine/auth.json", "Tabnine"), (".continue/config.json", "Continue")] {
                saida.push((base.join(relativo), rotulo));
            }
        }
    }
    saida
}

/// O detector: varre a cada 2 s as pastas de extensões e os registros de ativação.
pub fn detector(casas_de_usuario: fn() -> Vec<PathBuf>, ides_abertas: fn() -> HashSet<String>) -> Box<dyn Detector> {
    EmThread::novo("extensoes", move |contexto: Contexto| {
        let mut varredor = Varredor::default();
        let mut vistos: HashMap<String, Achado> = HashMap::new();
        let mut posicoes: HashMap<PathBuf, u64> = HashMap::new();
        let mut ativadas: HashSet<String> = HashSet::new();
        // Rótulo e lugar já avisados: "github.copilot" e "github.copilot-chat" são o mesmo
        // GitHub Copilot para o professor.
        let mut avisadas: HashSet<String> = HashSet::new();
        let mut logins: HashMap<PathBuf, Option<SystemTime>> = HashMap::new();
        let mut primeira = true;
        let inicio = SystemTime::now();
        loop {
            let casas = casas_de_usuario();
            let politica = contexto.politica();

            // 1) Instalação.
            let achados = varredor.varrer(&casas, &politica);
            let atuais: HashSet<String> = achados.iter().map(|a| a.chave.clone()).collect();
            for achado in achados {
                if vistos.contains_key(&achado.chave) {
                    continue;
                }
                if !avisadas.insert(chave_de_aviso(&achado.rotulo, &achado.onde, primeira)) {
                    vistos.insert(achado.chave.clone(), achado);
                    continue;
                }
                let (gravidade, frase) = if primeira && !contexto.retomada {
                    (AVISO, format!("Extensão de IA já instalada no início: {} ({})", achado.rotulo, achado.onde))
                } else if primeira {
                    (AVISO, format!("Extensão de IA instalada (vista quando o agente voltou): {} ({})", achado.rotulo, achado.onde))
                } else {
                    (ALERTA, format!("Extensão de IA instalada durante a avaliação: {} ({})", achado.rotulo, achado.onde))
                };
                contexto.emissor.emitir("extensao_ia", gravidade, &frase,
                    json!({"extensao": achado.identificador, "nome": achado.rotulo, "onde": achado.onde,
                           "caminho": achado.caminho, "estado": "instalada"}));
                vistos.insert(achado.chave.clone(), achado);
            }
            let removidas: Vec<String> = vistos.keys().filter(|c| !atuais.contains(*c)).cloned().collect();
            for chave in removidas {
                if let Some(achado) = vistos.remove(&chave) {
                    let mesmo = |a: &Achado| a.rotulo == achado.rotulo && a.onde == achado.onde;
                    if vistos.values().any(mesmo) {
                        continue;
                    }
                    let prefixo = format!("{}|{}|", achado.rotulo, achado.onde);
                    avisadas.retain(|k| !k.starts_with(&prefixo));
                    contexto.emissor.emitir("extensao_removida", INFO,
                        &format!("Extensão de IA removida: {} ({})", achado.rotulo, achado.onde),
                        json!({"extensao": achado.identificador, "onde": achado.onde}));
                }
            }

            // 2) Ativação, pelo registro do editor.
            let abertas = if primeira { ides_abertas() } else { HashSet::new() };
            for (arquivo, editor) in registros_de_ativacao(&casas) {
                let conhecido = posicoes.contains_key(&arquivo);
                let posicao = match posicoes.get(&arquivo) {
                    Some(p) => *p,
                    // Registro que já existia no início: só interessa se o editor está aberto agora.
                    None if primeira && !abertas.contains(&editor) && editor != "editor portátil" => {
                        fs::metadata(&arquivo).map(|m| m.len()).unwrap_or(0)
                    }
                    None => 0,
                };
                let Some((texto, nova)) = ler_a_partir(&arquivo, posicao) else { continue };
                posicoes.insert(arquivo.clone(), nova);
                for linha in texto.lines() {
                    let Some(id) = extensao_ativada(linha) else { continue };
                    let Some(rotulo) = politica.classificar_extensao(id) else { continue };
                    if !ativadas.insert(format!("{}|{editor}|{rotulo}", abertura_do_editor(&arquivo).display())) {
                        continue;
                    }
                    let antes = primeira && !conhecido;
                    let frase = if antes {
                        format!("Plugin de IA já estava ativado no {editor} quando a avaliação começou: {rotulo}")
                    } else {
                        format!("Plugin de IA ativado no {editor}: {rotulo}")
                    };
                    contexto.emissor.emitir("plugin_ia_ativo", ALERTA, &frase,
                        json!({"plugin": rotulo, "extensao": id, "editor": editor, "sinal": "ativacao"}));
                }
            }

            // 3) Login feito durante a avaliação.
            for (arquivo, rotulo) in arquivos_de_login(&casas) {
                let modificado = fs::metadata(&arquivo).ok().and_then(|m| m.modified().ok());
                let anterior = logins.insert(arquivo.clone(), modificado);
                let Some(modificado) = modificado else { continue };
                let mudou = match anterior {
                    Some(antes) => antes != Some(modificado),
                    None => modificado > inicio,
                };
                if mudou && modificado > inicio {
                    contexto.emissor.emitir_espacado(&format!("login|{rotulo}"), Duration::from_secs(120), "plugin_ia_ativo", ALERTA,
                        &format!("Login em assistente de IA feito durante a avaliação: {rotulo}"),
                        json!({"plugin": rotulo, "sinal": "login"}));
                }
            }

            primeira = false;
            if !contexto.dormir(Duration::from_secs(2)) {
                break;
            }
        }
        esquecer_pastas();
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn versao_fora_da_chave() {
        assert_eq!(sem_versao("github.copilot-1.250.0"), "github.copilot");
        assert_eq!(sem_versao("github.copilot-chat-0.22.4-win32-x64"), "github.copilot-chat");
        assert_eq!(sem_versao("ms-python.python-2024.1.0"), "ms-python.python");
        assert_eq!(sem_versao("continue.continue"), "continue.continue");
    }

    fn casa_de_teste() -> PathBuf {
        let casa = std::env::temp_dir().join(format!("atalaia-ext-{}", crate::protocolo::novo_id()));
        fs::create_dir_all(&casa).unwrap();
        casa
    }

    fn escrever(arquivo: &Path, texto: &str) {
        fs::create_dir_all(arquivo.parent().unwrap()).unwrap();
        fs::write(arquivo, texto).unwrap();
    }

    #[test]
    fn extensoes_do_vs_code_e_controles() {
        let casa = casa_de_teste();
        let ext = casa.join(".vscode").join("extensions");
        for nome in ["github.copilot-1.300.0", "ms-python.python-2025.2.0", "redhat.java-1.40.0", "codeium.codeium-1.2.3", "continue.continue-0.9.0"] {
            escrever(&ext.join(nome).join("package.json"), "{}");
        }
        escrever(&ext.join(".obsolete"), r#"{"continue.continue-0.9.0":true}"#);
        let politica = Politica::do_painel(&json!({}));
        let achados = Varredor::default().varrer(&[casa.clone()], &politica);
        let rotulos: Vec<&str> = achados.iter().map(|a| a.rotulo.as_str()).collect();
        assert_eq!(rotulos, ["Codeium / Windsurf", "GitHub Copilot"]);
        assert!(achados.iter().all(|a| a.onde == "VS Code"));
        fs::remove_dir_all(casa).unwrap();
    }

    #[test]
    fn extensoes_de_navegador_pelo_id_e_pelo_nome_traduzido() {
        let casa = casa_de_teste();
        let base = if cfg!(windows) { casa.join(r"AppData\Local\Google\Chrome\User Data") } else { casa.join(".config/google-chrome") };
        let exts = base.join("Default").join("Extensions");
        // Sider, pelo identificador
        escrever(&exts.join("difoiogjjojoaoomphldepapgpbgkhkb").join("4.1.0_0").join("manifest.json"), r#"{"name":"x"}"#);
        // extensão desconhecida, com o nome num arquivo de tradução
        let outra = exts.join("abcdefghijklmnopabcdefghijklmnop").join("1.0_0");
        escrever(&outra.join("manifest.json"), r#"{"name":"__MSG_appName__","default_locale":"en"}"#);
        escrever(&outra.join("_locales").join("en").join("messages.json"), r#"{"appname":{"message":"Monica: ChatGPT AI Assistant"}}"#);
        // controles: bloqueador de anúncios e tema escuro
        escrever(&exts.join("cjpalhdlnbpafiamejdnhcphjbkeiagm").join("1.60_0").join("manifest.json"), r#"{"name":"uBlock Origin"}"#);
        escrever(&exts.join("eimadpbcbfnmbkopoojfekhnkhdbieeh").join("4.9_0").join("manifest.json"), r#"{"name":"Dark Reader"}"#);
        let politica = Politica::do_painel(&json!({}));
        let achados = Varredor::default().varrer(&[casa.clone()], &politica);
        let mut rotulos: Vec<&str> = achados.iter().map(|a| a.rotulo.as_str()).collect();
        rotulos.sort();
        assert_eq!(rotulos, ["Monica: ChatGPT AI Assistant", "Sider"]);
        fs::remove_dir_all(casa).unwrap();
    }

    #[test]
    fn complementos_do_firefox() {
        let casa = casa_de_teste();
        let perfis = if cfg!(windows) { casa.join(r"AppData\Roaming\Mozilla\Firefox\Profiles") } else { casa.join(".mozilla/firefox") };
        escrever(&perfis.join("abc.default-release").join("extensions.json"), &json!({"addons": [
            {"id": "sider@sider.ai", "type": "extension", "location": "app-profile", "active": true, "defaultLocale": {"name": "Sider"}},
            {"id": "uBlock0@raymondhill.net", "type": "extension", "location": "app-profile", "active": true, "defaultLocale": {"name": "uBlock Origin"}},
            {"id": "x@y", "type": "extension", "location": "app-profile", "active": false, "defaultLocale": {"name": "ChatGPT desligado"}},
            {"id": "formautofill@mozilla.org", "type": "extension", "location": "app-builtin", "active": true, "defaultLocale": {"name": "Form Autofill AI Chat"}}
        ]}).to_string());
        let achados = Varredor::default().varrer(&[casa.clone()], &Politica::do_painel(&json!({})));
        assert_eq!(achados.len(), 1);
        assert_eq!(achados[0].rotulo, "Sider");
        fs::remove_dir_all(casa).unwrap();
    }

    #[test]
    fn copilot_reaberto_ou_instalado_durante_a_prova_avisa_de_novo() {
        let janela = |hora: &str, n: u8| PathBuf::from(format!("/c/Code/logs/{hora}/window{n}/exthost/exthost.log"));
        // Duas janelas da mesma abertura: um aviso; editor reaberto (outra pasta de hora): outro.
        assert_eq!(abertura_do_editor(&janela("20261129T005000", 1)), abertura_do_editor(&janela("20261129T005000", 2)));
        assert_ne!(abertura_do_editor(&janela("20261129T005000", 1)), abertura_do_editor(&janela("20261129T005400", 1)));
        assert_eq!(abertura_do_editor(&janela("20261129T005000", 1)), Path::new("/c/Code/logs/20261129T005000"));
        // Rótulo visto no início não engole a instalação durante a prova.
        assert_ne!(chave_de_aviso("GitHub Copilot", "VS Code", true), chave_de_aviso("GitHub Copilot", "VS Code", false));
        assert_eq!(chave_de_aviso("GitHub Copilot", "VS Code", false), chave_de_aviso("GitHub Copilot", "VS Code", false));
    }

    #[test]
    fn linha_de_ativacao_do_editor() {
        let linha = "2026-11-16 10:01:02.123 [info] ExtensionService#_doActivateExtension GitHub.copilot, startup: false, activationEvent: 'onStartupFinished'";
        assert_eq!(extensao_ativada(linha), Some("GitHub.copilot"));
        assert_eq!(extensao_ativada("2026-11-16 10:01:02.123 [info] Extension host started"), None);
    }
}
