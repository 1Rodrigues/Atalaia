//! Cadeia de hash do registro de eventos.
//!
//! Cada evento guarda `hash = SHA-256(hash_anterior + "\n" + forma canônica)`. Mexer numa linha
//! quebra a cadeia dali em diante. Mesma conta de `atalaia/comum/cadeia.py`, para que registros
//! gravados pelo painel Python continuem conferindo.

use serde_json::{Map, Value};

pub const HASH_INICIAL: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// Campos que entram no carimbo.
pub const CAMPOS: [&str; 9] = [
    "id",
    "sessao_id",
    "maquina_id",
    "ts",
    "ts_recebido",
    "tipo",
    "gravidade",
    "descricao",
    "detalhes",
];

/// Texto sempre igual para o mesmo conteúdo: chaves em ordem, sem espaços, acentos como estão.
pub fn forma_canonica(registro: &Value) -> String {
    let mut recorte = Map::new();
    for campo in CAMPOS {
        recorte.insert(
            campo.to_string(),
            registro.get(campo).cloned().unwrap_or(Value::Null),
        );
    }
    // O `Map` do serde_json é ordenado pelas chaves, como `sort_keys=True` do Python.
    Value::Object(recorte).to_string()
}

pub fn calcular_hash(anterior: &str, registro: &Value) -> String {
    let material = format!("{anterior}\n{}", forma_canonica(registro));
    crate::pareamento::sha256_hex(material.as_bytes())
}

/// Confere a cadeia inteira. `Err(posição)` aponta o primeiro registro que não confere.
pub fn verificar(registros: &[Value]) -> Result<(), usize> {
    let mut anterior = HASH_INICIAL.to_string();
    for (posicao, registro) in registros.iter().enumerate() {
        if registro["hash_anterior"].as_str() != Some(anterior.as_str())
            || registro["hash"].as_str() != Some(calcular_hash(&anterior, registro).as_str())
        {
            return Err(posicao);
        }
        anterior = registro["hash"].as_str().unwrap_or_default().to_string();
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn igual_ao_python() {
        // python: calcular_hash("0"*64, {...}) com os mesmos campos
        let registro = json!({
            "id": "a1", "sessao_id": "s1", "maquina_id": "m1", "ts": 1732460000.5,
            "ts_recebido": 1732460001.25, "tipo": "processo_bloqueado", "gravidade": "alerta",
            "descricao": "Abriu o ChatGPT", "detalhes": "{\"pid\": 42}",
        });
        assert_eq!(
            forma_canonica(&registro),
            r#"{"descricao":"Abriu o ChatGPT","detalhes":"{\"pid\": 42}","gravidade":"alerta","id":"a1","maquina_id":"m1","sessao_id":"s1","tipo":"processo_bloqueado","ts":1732460000.5,"ts_recebido":1732460001.25}"#
        );
        assert_eq!(
            calcular_hash(HASH_INICIAL, &registro),
            "e3b57118863dfa2de42ccb30e4b65bd0d343c360bd4a400919c70ed996ad218b"
        );
    }

    #[test]
    fn acusa_a_linha_mexida() {
        let mut linhas = Vec::new();
        let mut anterior = HASH_INICIAL.to_string();
        for i in 0..3 {
            let mut r = json!({"id": format!("e{i}"), "ts": i as f64, "descricao": "x"});
            r["hash_anterior"] = json!(anterior);
            r["hash"] = json!(calcular_hash(&anterior, &r));
            anterior = r["hash"].as_str().unwrap().to_string();
            linhas.push(r);
        }
        assert_eq!(verificar(&linhas), Ok(()));
        linhas[1]["descricao"] = json!("adulterado");
        assert_eq!(verificar(&linhas), Err(1));
    }
}
