//! Política gerenciada dos navegadores no Windows: `HKLM\SOFTWARE\Policies`, que só o
//! administrador (e o agente, como SYSTEM) escreve.
//!
//! O JSON de cada navegador (`crate::navegadores`) vira registro do jeito que eles leem:
//! objeto → subchave; lista → subchave com os valores "1", "2", "3"...; texto → REG_SZ;
//! verdadeiro, falso e números → REG_DWORD. Chrome e Edge percebem a mudança com o navegador
//! aberto; o Firefox só lê ao abrir.
//!
//! Antes de escrever, o valor (ou a lista) que já estava lá — política da TI do campus — é
//! anotado em `navegadores.json`, na pasta de dados. Desfazer devolve cada um como era e apaga só
//! as chaves que o Atalaia criou. Numa lista que a TI já tinha, os sites do Atalaia vão depois
//! dos dela.

use super::util::{de_w, w};
use crate::navegadores::Regras;
use serde_json::{json, Map, Value};
use windows_sys::Win32::System::Registry::{RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_DWORD, REG_SZ};

/// (navegador, chave, é Edge)
const CHROMIUM: &[(&str, &str, bool)] = &[
    ("Google Chrome", r"SOFTWARE\Policies\Google\Chrome", false),
    ("Chromium", r"SOFTWARE\Policies\Chromium", false),
    ("Microsoft Edge", r"SOFTWARE\Policies\Microsoft\Edge", true),
    ("Brave", r"SOFTWARE\Policies\BraveSoftware\Brave", false),
];
const FIREFOX: &str = r"SOFTWARE\Policies\Mozilla\Firefox";

fn anotacoes() -> std::path::PathBuf {
    crate::estado::pasta().join("navegadores.json")
}

struct Chave(HKEY);

impl Drop for Chave {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn abrir(caminho: &str) -> Option<Chave> {
    let mut h: HKEY = std::ptr::null_mut();
    (unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, w(caminho).as_ptr(), 0, KEY_READ | KEY_WRITE, &mut h) } == 0).then(|| Chave(h))
}

fn existe(caminho: &str) -> bool {
    abrir(caminho).is_some()
}

/// Abre a chave, criando a que faltar; as criadas agora entram em `criadas`.
fn criar(caminho: &str, criadas: &mut Vec<String>, antes: &[Value]) -> Result<Chave, String> {
    let partes: Vec<&str> = caminho.split('\\').collect();
    for n in 1..=partes.len() {
        let parcial = partes[..n].join("\\");
        if !existe(&parcial) && !criadas.contains(&parcial) {
            criadas.push(parcial);
        }
    }
    anotar(criadas, antes)?;
    let mut h: HKEY = std::ptr::null_mut();
    let mut disposicao = 0u32;
    let erro = unsafe {
        RegCreateKeyExW(HKEY_LOCAL_MACHINE, w(caminho).as_ptr(), 0, std::ptr::null(), 0, KEY_READ | KEY_WRITE,
                        std::ptr::null(), &mut h, &mut disposicao)
    };
    if erro != 0 {
        return Err(format!("não consegui criar {caminho} (erro {erro})"));
    }
    Ok(Chave(h))
}

/// Valor bruto: (tipo, bytes).
fn ler(chave: &Chave, nome: &str) -> Option<(u32, Vec<u8>)> {
    let (mut tipo, mut tamanho) = (0u32, 0u32);
    let nome = w(nome);
    if unsafe { RegQueryValueExW(chave.0, nome.as_ptr(), std::ptr::null(), &mut tipo, std::ptr::null_mut(), &mut tamanho) } != 0 {
        return None;
    }
    let mut dados = vec![0u8; tamanho as usize];
    if unsafe { RegQueryValueExW(chave.0, nome.as_ptr(), std::ptr::null(), &mut tipo, dados.as_mut_ptr(), &mut tamanho) } != 0 {
        return None;
    }
    dados.truncate(tamanho as usize);
    Some((tipo, dados))
}

fn escrever(chave: &Chave, nome: &str, tipo: u32, dados: &[u8]) -> Result<(), String> {
    let erro = unsafe { RegSetValueExW(chave.0, w(nome).as_ptr(), 0, tipo, dados.as_ptr(), dados.len() as u32) };
    if erro != 0 {
        return Err(format!("não consegui gravar {nome} (erro {erro})"));
    }
    Ok(())
}

fn texto_sz(texto: &str) -> Vec<u8> {
    w(texto).iter().flat_map(|c| c.to_le_bytes()).collect()
}

fn texto_de_sz(dados: &[u8]) -> String {
    let unidades: Vec<u16> = dados.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    de_w(&unidades)
}

fn hex(dados: &[u8]) -> String {
    dados.iter().map(|b| format!("{b:02x}")).collect()
}

fn de_hex(texto: &str) -> Vec<u8> {
    (0..texto.len() / 2).filter_map(|i| u8::from_str_radix(&texto[i * 2..i * 2 + 2], 16).ok()).collect()
}

/// Lista no formato do Chromium e do Firefox: valores "1", "2", "3"... seguidos.
fn ler_lista(chave: &Chave) -> Vec<String> {
    let mut saida = Vec::new();
    for n in 1.. {
        match ler(chave, &n.to_string()) {
            Some((REG_SZ, dados)) => saida.push(texto_de_sz(&dados)),
            _ => break,
        }
    }
    saida
}

fn escrever_lista(chave: &Chave, itens: &[String], tinha: usize) -> Result<(), String> {
    for (i, item) in itens.iter().enumerate() {
        escrever(chave, &(i + 1).to_string(), REG_SZ, &texto_sz(item))?;
    }
    for i in itens.len()..tinha {
        conferir_remocao(unsafe { RegDeleteValueW(chave.0, w(&(i + 1).to_string()).as_ptr()) })?;
    }
    Ok(())
}

/// Grava um objeto JSON sob `caminho`, anotando o que havia antes em `antes`.
fn gravar_objeto(caminho: &str, objeto: &Map<String, Value>, criadas: &mut Vec<String>, antes: &mut Vec<Value>) -> Result<(), String> {
    let chave = criar(caminho, criadas, antes)?;
    for (nome, valor) in objeto {
        match valor {
            Value::Object(filho) => gravar_objeto(&format!("{caminho}\\{nome}"), filho, criadas, antes)?,
            Value::Array(itens) => {
                let caminho_lista = format!("{caminho}\\{nome}");
                let lista = criar(&caminho_lista, criadas, antes)?;
                let ja = ler_lista(&lista);
                antes.push(json!({"lista": caminho_lista, "itens": ja}));
                anotar(criadas, antes)?;
                let mut todos = ja.clone();
                for item in itens.iter().filter_map(Value::as_str) {
                    if !todos.iter().any(|t| t.eq_ignore_ascii_case(item)) {
                        todos.push(item.to_string());
                    }
                }
                escrever_lista(&lista, &todos, ja.len())?;
            }
            outro => {
                let anterior = ler(&chave, nome);
                antes.push(json!({"chave": caminho, "nome": nome,
                                  "antes": anterior.map(|(tipo, dados)| json!({"tipo": tipo, "hex": hex(&dados)}))}));
                anotar(criadas, antes)?;
                match outro {
                    Value::String(t) => escrever(&chave, nome, REG_SZ, &texto_sz(t))?,
                    Value::Bool(b) => escrever(&chave, nome, REG_DWORD, &(*b as u32).to_le_bytes())?,
                    Value::Number(n) => escrever(&chave, nome, REG_DWORD, &(n.as_u64().unwrap_or(0) as u32).to_le_bytes())?,
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

/// Grava (`Some`) ou desfaz (`None`). Devolve os navegadores atingidos.
pub fn aplicar(regras: Option<&Regras>) -> Result<Vec<String>, String> {
    // Sempre a partir do estado original: uma lista nova do professor desfaz a anterior antes.
    desfazer()?;
    let Some(regras) = regras else { return Ok(Vec::new()) };
    let mut criadas: Vec<String> = Vec::new();
    let mut antes: Vec<Value> = Vec::new();
    let mut atingidos = Vec::new();
    let mut resultado = Ok(());
    for (nome, caminho, edge) in CHROMIUM {
        if let Some(objeto) = regras.chromium(*edge).as_object() {
            resultado = gravar_objeto(caminho, objeto, &mut criadas, &mut antes);
        }
        anotar(&criadas, &antes)?;
        if resultado.is_err() {
            break;
        }
        atingidos.push(nome.to_string());
    }
    if resultado.is_ok() {
        if let Some(objeto) = regras.firefox().as_object() {
            resultado = gravar_objeto(FIREFOX, objeto, &mut criadas, &mut antes);
        }
        anotar(&criadas, &antes)?;
        atingidos.push("Firefox".into());
    }
    resultado.map(|_| atingidos)
}

fn anotar(criadas: &[String], antes: &[Value]) -> Result<(), String> {
    crate::estado::gravar_atomico(&anotacoes(), json!({"criadas": criadas, "antes": antes}).to_string().as_bytes())
        .map_err(|e| format!("não consegui preservar a configuração original dos navegadores: {e}"))
}

fn conferir_remocao(codigo: u32) -> Result<(), String> {
    if codigo == 0 || codigo == 2 { Ok(()) } // já ausente também está restaurado
    else { Err(format!("não consegui remover a política do navegador (erro {codigo})")) }
}

fn abrir_restauracao(caminho: &str) -> Result<Option<Chave>, String> {
    let mut h: HKEY = std::ptr::null_mut();
    let codigo = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, w(caminho).as_ptr(), 0, KEY_READ | KEY_WRITE, &mut h) };
    match codigo {
        0 => Ok(Some(Chave(h))),
        2 => Ok(None),
        _ => Err(format!("não consegui restaurar {caminho} (erro {codigo})")),
    }
}

/// Qualquer falha conserva o diário: a desinstalação não pode apagar a única cópia do original.
fn desfazer() -> Result<(), String> {
    crate::navegadores::restaurar_anotacoes(&anotacoes(), |anotado| {
        for item in anotado["antes"].as_array().unwrap().iter().rev() {
            if let Some(caminho) = item["lista"].as_str() {
                let itens = item["itens"].as_array().ok_or("lista original inválida")?;
                let itens: Vec<String> = itens.iter().map(|v| v.as_str().map(str::to_string)
                    .ok_or("item original inválido")).collect::<Result<_, _>>()?;
                match abrir_restauracao(caminho)? {
                    Some(lista) => escrever_lista(&lista, &itens, ler_lista(&lista).len())?,
                    None if itens.is_empty() => {},
                    None => return Err(format!("a chave original {caminho} desapareceu; diário preservado")),
                }
            } else if let (Some(caminho), Some(nome)) = (item["chave"].as_str(), item["nome"].as_str()) {
                match (abrir_restauracao(caminho)?, item.get("antes")) {
                    (Some(chave), Some(Value::Object(antes))) => {
                        let tipo = antes.get("tipo").and_then(Value::as_u64).ok_or("tipo original inválido")?;
                        let texto = antes.get("hex").and_then(Value::as_str).ok_or("valor original inválido")?;
                        if texto.len() % 2 != 0 || !texto.bytes().all(|c| c.is_ascii_hexdigit()) {
                            return Err("valor original corrompido; diário preservado".into());
                        }
                        escrever(&chave, nome, tipo as u32, &de_hex(texto))?;
                    }
                    (Some(chave), Some(Value::Null)) => {
                        conferir_remocao(unsafe { RegDeleteValueW(chave.0, w(nome).as_ptr()) })?;
                    }
                    (None, Some(Value::Null)) => {},
                    _ => return Err(format!("não consegui restaurar {caminho}\\{nome}; diário preservado")),
                }
            } else {
                return Err("entrada inválida no diário de restauração".into());
            }
        }
        let mut criadas: Vec<&str> = anotado["criadas"].as_array().unwrap().iter()
            .map(|c| c.as_str().ok_or("chave inválida no diário")).collect::<Result<_, _>>()?;
        criadas.sort_by_key(|c| std::cmp::Reverse(c.matches('\\').count()));
        for caminho in criadas {
            conferir_remocao(unsafe { RegDeleteKeyW(HKEY_LOCAL_MACHINE, w(caminho).as_ptr()) })?;
        }
        Ok(())
    })
}
