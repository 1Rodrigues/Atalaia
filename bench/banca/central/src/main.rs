//! Ponte da banca para a central em Rust (`crates/central`).
//!
//! A banca nasceu contra o painel Python e fala com ele por HTTP (`/api/...`). Este programa sobe
//! a central de verdade, a mesma que roda dentro do app do professor, e oferece a mesma API, mais
//! o que só a central tem: pausa, mais tempo e os comandos novos (encerrar, abas, fechar aba...).
//!
//!     banca-central --dados PASTA --porta INTERFACE --porta-agentes AGENTES
//!
//! Só escuta em 127.0.0.1. Não é produto: é instrumento de teste.

use atalaia_central::{Central, Configuracao, Evento, MaquinaPublica, NovaSessao, Sessao};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

fn opcao(nome: &str) -> Option<String> {
    let argumentos: Vec<String> = std::env::args().collect();
    argumentos.iter().position(|a| a == nome).and_then(|i| argumentos.get(i + 1).cloned())
}

fn main() {
    let pasta = PathBuf::from(opcao("--dados").expect("--dados PASTA"));
    let porta: u16 = opcao("--porta").and_then(|p| p.parse().ok()).expect("--porta N");
    let porta_agentes: u16 = opcao("--porta-agentes").and_then(|p| p.parse().ok()).expect("--porta-agentes N");
    let central = Arc::new(Central::iniciar(Configuracao { pasta, porta_agentes, porta_descoberta: None })
        .unwrap_or_else(|e| panic!("a central não subiu: {e}")));
    let escuta = TcpListener::bind(("127.0.0.1", porta)).expect("porta da interface");
    eprintln!("central da banca: interface em 127.0.0.1:{porta}, agentes em {}", central.porta());
    for conexao in escuta.incoming().flatten() {
        let central = central.clone();
        std::thread::spawn(move || atender(&central, conexao));
    }
}

fn atender(central: &Central, mut conexao: TcpStream) {
    let _ = conexao.set_read_timeout(Some(Duration::from_secs(30)));
    let mut leitor = BufReader::new(conexao.try_clone().unwrap());
    let mut linha = String::new();
    if leitor.read_line(&mut linha).is_err() {
        return;
    }
    let mut partes = linha.split_whitespace();
    let (metodo, caminho) = (partes.next().unwrap_or("").to_string(), partes.next().unwrap_or("").to_string());
    let mut tamanho = 0usize;
    loop {
        let mut cabecalho = String::new();
        if leitor.read_line(&mut cabecalho).is_err() || cabecalho.trim().is_empty() {
            break;
        }
        if let Some((nome, valor)) = cabecalho.split_once(':') {
            if nome.trim().eq_ignore_ascii_case("content-length") {
                tamanho = valor.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut corpo = vec![0u8; tamanho.min(1 << 20)];
    let _ = leitor.read_exact(&mut corpo);
    let corpo: Value = serde_json::from_slice(&corpo).unwrap_or(json!({}));
    let (codigo, resposta) = match rota(central, &metodo, &caminho, &corpo) {
        Ok(valor) => (200, valor),
        Err(erro) => (400, json!({"erro": erro})),
    };
    let texto = resposta.to_string();
    let _ = write!(conexao, "HTTP/1.1 {codigo} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{texto}",
                   texto.len());
}

fn maquina(m: &MaquinaPublica) -> Value {
    json!({"id": m.id, "hostname": m.hostname, "conectada": m.conectada, "situacao": format!("{:?}", m.situacao),
           "resumo": m.resumo, "recursos": m.recursos, "versao": m.versao,
           "janela": m.janela.as_ref().map(|(programa, titulo)| json!({"programa": programa, "titulo": titulo})),
           "local": m.local.as_ref().map(|(laboratorio, pc)| json!({"laboratorio": laboratorio, "pc": pc}))})
}

fn sessao(s: &Sessao) -> Value {
    json!({"id": s.id, "nome": s.nome, "inicio": s.inicio, "limite": s.limite, "pausada": s.pausada_em.is_some(),
           "duracao_min": s.duracao_min})
}

fn evento(e: &Evento) -> Value {
    json!({"seq": e.seq, "id": e.id, "maquina_id": e.maquina_id, "ts": e.ts, "ts_recebido": e.ts_recebido,
           "tipo": e.tipo, "gravidade": e.gravidade, "descricao": e.descricao, "detalhes": e.detalhes})
}

fn rota(central: &Central, metodo: &str, caminho: &str, corpo: &Value) -> Result<Value, String> {
    let partes: Vec<&str> = caminho.trim_matches('/').split('/').collect();
    Ok(match (metodo, partes.as_slice()) {
        ("GET", ["api", "estado"]) => json!({
            "pareamento": {"codigo": central.codigo_pareamento()},
            "maquinas": central.maquinas().iter().map(maquina).collect::<Vec<_>>(),
            "sessao": central.sessao().as_ref().map(sessao),
            "politica": central.politica(),
        }),
        ("POST", ["api", "sessao", "iniciar"]) => {
            let politica = if corpo["politica"].is_object() { corpo["politica"].clone() } else { central.politica() };
            let nova = central.iniciar_sessao(NovaSessao {
                nome: corpo["nome"].as_str().unwrap_or("Banca").into(),
                turma: corpo["turma"].as_str().unwrap_or("banca").into(),
                professor: corpo["professor"].as_str().unwrap_or("banca").into(),
                duracao_min: corpo["duracao_min"].as_u64().unwrap_or(120) as u32,
                politica,
                lista: Default::default(),
            })?;
            json!({"sessao": sessao(&nova)})
        }
        ("POST", ["api", "sessao", "encerrar"]) => json!({"ok": true, "sessao": central.encerrar_sessao()?.as_ref().map(sessao)}),
        ("POST", ["api", "sessao", "pausar"]) => {
            central.pausar()?;
            json!({"ok": true})
        }
        ("POST", ["api", "sessao", "retomar"]) => {
            central.retomar()?;
            json!({"ok": true})
        }
        ("POST", ["api", "sessao", "mais-tempo"]) => {
            central.mais_tempo(corpo["minutos"].as_u64().unwrap_or(10) as u32)?;
            json!({"ok": true})
        }
        ("PUT", ["api", "politica"]) => json!({"politica": central.atualizar_politica(corpo)?}),
        ("GET", ["api", "sessoes", id, "eventos"]) => {
            json!({"eventos": central.eventos(id)?.iter().map(evento).collect::<Vec<_>>()})
        }
        ("GET", ["api", "sessoes", id, "integridade"]) => {
            let i = central.verificar_integridade(id)?;
            json!({"integro": i.integro, "total": i.total, "falha_em": i.falha_em, "hash_final": i.hash_final})
        }
        ("POST", ["api", "maquinas", id, "captura"]) => match central.capturar_tela(id) {
            Ok(arquivo) => json!({"ok": true, "arquivo": arquivo.display().to_string(),
                                  "bytes": std::fs::metadata(&arquivo).map(|m| m.len()).unwrap_or(0)}),
            Err(erro) => json!({"ok": false, "erro": erro}),
        },
        ("POST", ["api", "maquinas", id, "processos"]) => central.listar_processos(id),
        // Qualquer comando do contrato (encerrar, abas, fechar_aba, mensagem, bloquear_tela...).
        ("POST", ["api", "maquinas", id, "comando"]) => {
            let acao = corpo["acao"].as_str().ok_or("falta a ação")?.to_string();
            let mut extra = corpo.clone();
            if let Some(objeto) = extra.as_object_mut() {
                objeto.remove("acao");
            }
            central.comando(id, &acao, extra, Duration::from_secs(20))
        }
        _ => return Err(format!("rota desconhecida: {metodo} {caminho}")),
    })
}
