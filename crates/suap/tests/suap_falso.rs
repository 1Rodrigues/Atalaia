//! O cliente contra um SUAP falso, local, com as respostas no formato do `/api/openapi.json`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use atalaia_suap::{Entrada, Falha, coletar, entrar_pelo_navegador, registro};
use base64::Engine;
use serde_json::{Value, json};

/// Sobe o servidor e devolve o endereço e os pedidos recebidos (caminho, tinha o token?).
fn suap_falso() -> (String, Arc<Mutex<Vec<(String, bool)>>>) {
    let ouvinte = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", ouvinte.local_addr().unwrap());
    let pedidos = Arc::new(Mutex::new(Vec::new()));
    let registro = pedidos.clone();
    std::thread::spawn(move || {
        for conexao in ouvinte.incoming() {
            let Ok(mut conexao) = conexao else { continue };
            let mut leitor = BufReader::new(conexao.try_clone().unwrap());
            let mut linha = String::new();
            leitor.read_line(&mut linha).unwrap();
            let caminho = linha.split_whitespace().nth(1).unwrap_or("").to_string();
            let (mut tamanho, mut token) = (0usize, false);
            loop {
                let mut h = String::new();
                leitor.read_line(&mut h).unwrap();
                let h = h.trim_end();
                if h.is_empty() {
                    break;
                }
                let minus = h.to_lowercase();
                if let Some(v) = minus.strip_prefix("content-length:") {
                    tamanho = v.trim().parse().unwrap();
                }
                if minus == "authorization: bearer tok-acesso" {
                    token = true;
                }
            }
            let mut corpo = vec![0; tamanho];
            leitor.read_exact(&mut corpo).unwrap();
            registro.lock().unwrap().push((caminho.clone(), token));
            let (status, resposta) = responder(&caminho, &corpo, token);
            let texto = resposta.to_string();
            write!(conexao, "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{texto}", texto.len()).unwrap();
        }
    });
    (base, pedidos)
}

/// Desafio PKCE recebido no /o/authorize/ (o teste faz o papel do navegador e guarda aqui).
static DESAFIO: Mutex<String> = Mutex::new(String::new());

fn responder(caminho: &str, corpo: &[u8], token: bool) -> (u16, Value) {
    if caminho == "/o/token/" {
        // Formulário: o código certo e um code_verifier cujo SHA-256 é o desafio.
        let form: std::collections::HashMap<String, String> = String::from_utf8_lossy(corpo)
            .split('&')
            .filter_map(|p| p.split_once('='))
            .map(|(k, v)| (k.to_string(), v.replace("%2F", "/").replace("%3A", ":")))
            .collect();
        let verificador = form.get("code_verifier").cloned().unwrap_or_default();
        let calc = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(ring::digest::digest(
            &ring::digest::SHA256,
            verificador.as_bytes(),
        ));
        let ok = form.get("grant_type").map(String::as_str) == Some("authorization_code")
            && form.get("code").map(String::as_str) == Some("cod-1")
            && calc == *DESAFIO.lock().unwrap()
            && form.contains_key("client_id")
            && form
                .get("redirect_uri")
                .is_some_and(|r| r.starts_with("http://127.0.0.1:"));
        return if ok {
            (
                200,
                json!({ "access_token": "tok-acesso", "expires_in": 36000, "token_type": "Bearer", "scope": "identificacao email", "refresh_token": "tok-renovar" }),
            )
        } else {
            (400, json!({ "error": "invalid_grant" }))
        };
    }
    if caminho == "/api/token/pair" {
        let c: Value = serde_json::from_slice(corpo).unwrap();
        return if c["password"] == "certa" {
            (
                200,
                json!({ "username": c["username"], "access": "tok-acesso", "refresh": "tok-renovar" }),
            )
        } else {
            (
                401,
                json!({ "detail": "No active account found with the given credentials", "code": "authentication_failed" }),
            )
        };
    }
    if !token {
        return (401, json!({ "message": "Unauthorized" }));
    }
    // Como no SUAP real: `ano_letivo` é um código interno, não o ano.
    let diario = |id: i64, periodo: i64| {
        json!({
            "id": id, "ano_letivo": 73, "periodo_letivo": periodo, "componente_curricular": "TEC.0001 - Programação Orientada a Objetos",
            "professores": [{ "foto": "/media/x.jpg", "nome": "Ricardo Andrade", "matricula": "1234567", "email": "ricardo@ifrn.edu.br" }],
            "locais_de_aula": ["Laboratório 03 - DIAREN - Informática (PF)"],
            "horarios": [{ "dia": "Segunda", "horario": "07:00 - 07:45" }, { "dia": "Segunda", "horario": "07:45 - 08:30" }],
            "participantes": (0..38).map(|i| json!({ "foto": "", "nome": format!("Aluno {i}"), "matricula": format!("2025109401{i:04}"), "email": "a@escolar.ifrn.edu.br" })).collect::<Vec<_>>(),
        })
    };
    let pagina =
        |r: Vec<Value>| json!({ "count": r.len(), "next": null, "previous": null, "results": r });
    // O diário 11 vem sem a lista de alunos: o cliente pede `diarios/11/alunos/`.
    let sem_alunos = |id: i64| {
        let mut d = diario(id, 2);
        d.as_object_mut().unwrap().remove("participantes");
        d
    };
    match caminho {
        "/api/rh/eu/" => (200, json!({ "identificacao": "1234567", "nome_usual": "Ricardo Andrade", "nome": "Ricardo Andrade da Silva", "tipo_usuario": "Servidor", "campus": "PF", "cpf": "000.000.000-00", "email": "ricardo@ifrn.edu.br" })),
        "/api/rh/meus-dados/" => (200, json!({ "id": 9, "nome": "Ricardo Andrade da Silva", "email": "ricardo@ifrn.edu.br" })),
        "/api/rh/meus-vinculos/" => (200, pagina(vec![json!({ "id": 1, "identificador": "1234567", "tipo": "Servidor", "campus": "PF", "estrangeiro": false, "detalhamento": { "cargo": "Professor do Ensino Básico, Técnico e Tecnológico", "categoria": "docente" } })])),
        "/api/ensino/meus-diarios/" => (200, pagina(vec![diario(10, 2)])),
        "/api/ensino/meus-periodos-letivos/" => (200, pagina(vec![json!({ "ano_letivo": 2026, "periodo_letivo": 1 }), json!({ "ano_letivo": 2026, "periodo_letivo": 2 })])),
        // Duas páginas: a segunda vem pelo `next`, com o endereço completo.
        "/api/ensino/meus-diarios/2026/2/" => (200, json!({ "count": 3, "next": "https://suap.ifrn.edu.br/api/ensino/meus-diarios/2026/2/?page=2", "previous": null, "results": [diario(10, 2), sem_alunos(11)] })),
        "/api/ensino/meus-diarios/2026/2/?page=2" => (200, json!({ "count": 3, "next": null, "previous": "x", "results": [diario(12, 2)] })),
        "/api/ensino/diarios/11/alunos/" => (200, pagina((0..5).map(|i| json!({ "id": i, "nome": format!("ALUNO {i} DE TAL"), "matricula": format!("2025109402{i:04}"), "email": "x@academico.ifrn.edu.br" })).collect())),
        _ => (404, json!({ "message": "Not Found" })),
    }
}

#[test]
fn professor_entra_e_o_registro_sai_sem_dados_pessoais() {
    let (base, pedidos) = suap_falso();
    let r = coletar(&base, "1234567", "certa");
    let c = r.as_ref().unwrap();
    assert_eq!(c.nome, "Ricardo Andrade");
    assert_eq!(c.matricula, "1234567");
    assert!(c.servidor());
    assert_eq!(c.vinculos[0].categoria, "docente");
    assert_eq!(
        c.diarios.iter().map(|d| d.id).collect::<Vec<_>>(),
        vec![10, 11, 12]
    );
    assert_eq!(c.diarios[0].participantes.as_ref().map(Vec::len), Some(38));
    let d11 = c.diarios[1]
        .participantes
        .as_ref()
        .expect("alunos do diário 11 vieram de diarios/11/alunos/");
    assert_eq!((d11.len(), d11[0].nome.as_str()), (5, "Aluno 0 de Tal"));

    // Todas as chamadas depois do token levam o token.
    let p = pedidos.lock().unwrap().clone();
    assert_eq!(p[0], ("/api/token/pair".into(), false));
    assert!(p[1..].iter().all(|(_, t)| *t), "{p:?}");
    let caminhos: Vec<&str> = p.iter().map(|(c, _)| c.as_str()).collect();
    for esperado in [
        "/api/rh/eu/",
        "/api/rh/meus-vinculos/",
        "/api/ensino/meus-diarios/",
        "/api/ensino/meus-diarios/2026/2/",
        "/api/ensino/meus-diarios/2026/2/?page=2",
        "/api/ensino/diarios/11/alunos/",
    ] {
        assert!(
            caminhos.contains(&esperado),
            "faltou {esperado}: {caminhos:?}"
        );
    }
    // O código no lugar do ano não vira caminho; os diários com alunos não pedem a lista de novo.
    assert!(
        !caminhos
            .iter()
            .any(|c| c.contains("/73/") || *c == "/api/ensino/diarios/10/alunos/"),
        "{caminhos:?}"
    );

    let reg = registro(&base, &r);
    assert_eq!(reg["resumo"]["servidor"], true);
    assert_eq!(
        reg["resumo"]["vinculos"][0]["cargo"],
        "Professor do Ensino Básico, Técnico e Tecnológico"
    );
    assert_eq!(reg["resumo"]["diarios"][1]["participantes"], 5);
    let texto = reg.to_string();
    for pessoal in [
        "Ricardo",
        "1234567",
        "000.000",
        "tok-acesso",
        "tok-renovar",
        "certa",
        "Aluno 1",
        "ALUNO 1",
        "Aluno 0 de Tal",
        "20251094",
    ] {
        assert!(!texto.contains(pessoal), "{pessoal} vazou no registro");
    }
    assert!(
        texto.contains("‹9999999›"),
        "o formato da matrícula do professor deve aparecer"
    );
}

#[test]
fn senha_errada_e_credenciais() {
    let (base, _) = suap_falso();
    let r = coletar(&base, "1234567", "errada");
    let Err((Falha::Credenciais, chamadas)) = &r else {
        panic!("esperava credenciais recusadas: {r:?}")
    };
    assert_eq!(chamadas.len(), 1);
    assert_eq!(chamadas[0].status, 401);
    assert_eq!(registro(&base, &r)["resumo"]["entrou"], false);
}

/// Parâmetro de um endereço (sem decodificar, exceto `%3A` e `%2F`).
fn param(url: &str, nome: &str) -> String {
    url.split_once('?')
        .unwrap()
        .1
        .split('&')
        .find_map(|p| {
            p.split_once('=')
                .filter(|(k, _)| *k == nome)
                .map(|(_, v)| v.replace("%3A", ":").replace("%2F", "/"))
        })
        .unwrap()
}

#[test]
fn entrada_pelo_navegador_com_pkce_ate_as_turmas() {
    let (base, pedidos) = suap_falso();
    let cancelar = std::sync::atomic::AtomicBool::new(false);
    let r = entrar_pelo_navegador(
        &base,
        std::time::Duration::from_secs(15),
        &cancelar,
        |url| {
            // O "navegador": o professor entra no SUAP, autoriza, e o SUAP volta ao Atalaia.
            assert!(url.starts_with(&format!("{base}/o/authorize/?response_type=code&")));
            *DESAFIO.lock().unwrap() = param(url, "code_challenge");
            let (retorno, estado) = (param(url, "redirect_uri"), param(url, "state"));
            std::thread::spawn(move || {
                let sem = retorno.trim_start_matches("http://");
                let (host, caminho) = sem.split_once('/').unwrap();
                let mut c = std::net::TcpStream::connect(host).unwrap();
                write!(
                    c,
                    "GET /{caminho}?code=cod-1&state={estado} HTTP/1.1\r\nHost: {host}\r\n\r\n"
                )
                .unwrap();
                let mut pagina = String::new();
                c.read_to_string(&mut pagina).unwrap();
                assert!(pagina.contains("Pode fechar esta aba"), "{pagina}");
            });
            Ok(())
        },
    );
    let c = r.as_ref().unwrap();
    assert_eq!(c.entrada, Entrada::Navegador);
    assert_eq!(c.token.as_ref().map(|t| t.0.as_str()), Some("tok-acesso"));
    assert_eq!(format!("{:?}", c.token), "Some(‹segredo›)");
    assert!(c.servidor());
    assert_eq!(c.diarios.len(), 3);
    // Sem /api/token/pair: a senha não passou pelo Atalaia.
    let caminhos: Vec<String> = pedidos
        .lock()
        .unwrap()
        .iter()
        .map(|(c, _)| c.clone())
        .collect();
    assert!(
        caminhos.contains(&"/o/token/".to_string())
            && !caminhos.contains(&"/api/token/pair".to_string()),
        "{caminhos:?}"
    );
    let reg = registro(&base, &r);
    assert_eq!(reg["resumo"]["entrada"], "navegador");
    assert!(!reg.to_string().contains("tok-acesso"));
}

#[test]
fn token_recusado_na_entrada_pelo_navegador() {
    let (base, _) = suap_falso();
    let r = atalaia_suap::coletar_com_token(
        &base,
        &atalaia_suap::Segredo("outro".into()),
        Entrada::Navegador,
    );
    assert!(
        matches!(r, Err((Falha::Resposta(ref m), _)) if m.contains("recusou")),
        "{r:?}"
    );
}
