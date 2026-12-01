//! Regras da avaliação que a central manda aos agentes.
//!
//! O padrão é o mesmo de `atalaia/comum/listas.py` (copiado para `politica_padrao.json`), mais
//! as chaves novas da integração. `normalizar` completa o que faltar e corrige formatos, para o
//! agente nunca receber uma regra que não sabe ler.

use serde_json::{json, Map, Value};

const PADRAO: &str = include_str!("politica_padrao.json");

pub fn padrao() -> Value {
    serde_json::from_str(PADRAO).expect("politica_padrao.json válido")
}

pub fn normalizar(dados: &Value) -> Value {
    let mut politica = padrao();
    let Some(entrada) = dados.as_object() else {
        return politica;
    };
    let saida = politica.as_object_mut().expect("padrão é um objeto");
    for (chave, valor) in entrada {
        let Some(atual) = saida.get_mut(chave) else {
            continue;
        }; // chave desconhecida: fora
        *atual = match chave.as_str() {
            "processos" | "dominios" => {
                let mut limpo = Map::new();
                for (categoria, itens) in valor.as_object().into_iter().flatten() {
                    limpo.insert(categoria.clone(), limpar_lista(itens));
                }
                Value::Object(limpo)
            }
            "dominios_liberados"
            | "sites_permitidos"
            | "palavras_janela"
            | "dominios_catalogados"
            | "catalogo_desligado" => limpar_lista(valor),
            "extensoes" => {
                let mut limpo = Map::new();
                for (id, nome) in valor.as_object().into_iter().flatten() {
                    let id = id.trim().to_lowercase();
                    if !id.is_empty() {
                        limpo.insert(id, json!(texto(nome).trim()));
                    }
                }
                Value::Object(limpo)
            }
            "internet" => {
                let modo = valor.as_str().unwrap_or("");
                json!(
                    if ["alertar", "permitidos", "avisar", "ignorar"].contains(&modo) {
                        modo
                    } else {
                        "avisar"
                    }
                )
            }
            _ => json!(verdadeiro(valor)),
        };
    }
    politica
}

/// Tira espaços, vazios e repetidos, em minúsculas, mantendo a ordem.
fn limpar_lista(itens: &Value) -> Value {
    let mut saida: Vec<String> = Vec::new();
    for item in itens.as_array().into_iter().flatten() {
        let item = texto(item).trim().to_lowercase();
        if !item.is_empty() && !saida.contains(&item) {
            saida.push(item);
        }
    }
    json!(saida)
}

fn texto(valor: &Value) -> String {
    match valor {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        outro => outro.to_string(),
    }
}

/// O mesmo que `bool(valor)` do Python.
fn verdadeiro(valor: &Value) -> bool {
    match valor {
        Value::Bool(b) => *b,
        Value::Null => false,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn completa_e_corrige() {
        let p = normalizar(&json!({
            "internet": "qualquer", "dominios_liberados": [" IFRN.edu.br ", "", "ifrn.edu.br"],
            "fechar_abas": false, "chave_estranha": 1, "encerrar_processos": 1,
        }));
        assert_eq!(p["internet"], "avisar");
        assert_eq!(p["dominios_liberados"], json!(["ifrn.edu.br"]));
        assert_eq!(p["fechar_abas"], false);
        assert_eq!(p["encerrar_processos"], true);
        assert!(p.get("chave_estranha").is_none());
        assert!(p["processos"]["ia"]
            .as_array()
            .is_some_and(|l| !l.is_empty()));
    }
}
