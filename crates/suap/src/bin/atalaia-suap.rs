//! Testa a entrada no SUAP e grava o registro das respostas, sem dados pessoais.
//!
//!     atalaia-suap [matrícula]     matrícula e senha (a senha não aparece na tela)
//!     atalaia-suap --navegador     pelo navegador (OAuth2 com PKCE), como o painel
//!     ATALAIA_SUAP_TOKEN=… atalaia-suap --token
//!                                  com um token já obtido (JWT ou OAuth), sem senha
//!
//! O registro vai para a pasta atual.

use std::io::Write;
use std::time::Duration;

use atalaia_suap::{Entrada, Segredo};

fn main() {
    let base = atalaia_suap::base_padrao();
    let arg = std::env::args().nth(1).unwrap_or_default();
    println!("Falando com {base}…");
    let r = match arg.as_str() {
        "--navegador" => atalaia_suap::entrar_pelo_navegador(
            &base,
            Duration::from_secs(300),
            &Default::default(),
            |url| {
                println!("Abrindo o navegador. Se não abrir, copie o endereço:\n{url}");
                atalaia_suap::oauth::abrir_navegador(url)
            },
        ),
        "--token" => {
            let token = std::env::var("ATALAIA_SUAP_TOKEN").unwrap_or_default();
            if token.trim().is_empty() {
                eprintln!("Defina ATALAIA_SUAP_TOKEN.");
                std::process::exit(2);
            }
            atalaia_suap::coletar_com_token(&base, &Segredo(token.trim().into()), Entrada::Senha)
        }
        _ => {
            let matricula = if arg.is_empty() {
                print!("Matrícula do SUAP: ");
                let _ = std::io::stdout().flush();
                let mut m = String::new();
                let _ = std::io::stdin().read_line(&mut m);
                m.trim().to_string()
            } else {
                arg.clone()
            };
            let senha =
                rpassword::prompt_password("Senha do SUAP (não aparece): ").unwrap_or_default();
            atalaia_suap::coletar(&base, &matricula, &senha)
        }
    };
    match &r {
        Ok(c) => {
            println!(
                "Entrou como {} ({}).",
                if c.nome.is_empty() { "?" } else { &c.nome },
                if c.tipo_usuario.is_empty() {
                    "tipo não informado"
                } else {
                    &c.tipo_usuario
                }
            );
            for v in &c.vinculos {
                println!(
                    "  vínculo: {} · {} · {} · {}",
                    v.tipo, v.categoria, v.cargo, v.campus
                );
            }
            println!("  diários: {}", c.diarios.len());
            for d in &c.diarios {
                let horarios: Vec<String> = d
                    .horarios
                    .iter()
                    .map(|h| format!("{} {}", h.dia, h.horario))
                    .collect();
                let alunos = d
                    .participantes
                    .as_ref()
                    .map(|p| p.len().to_string())
                    .unwrap_or("não informado".into());
                println!(
                    "    {} · {}/{} · locais {:?} · horários {:?} · participantes {alunos}",
                    d.componente, d.ano_letivo, d.periodo_letivo, d.locais, horarios
                );
            }
        }
        Err((f, _)) => println!("Não entrou: {f}."),
    }
    for c in r.as_ref().map(|c| &c.chamadas).unwrap_or_else(|(_, ch)| ch) {
        println!(
            "  {} {} → {} ({} ms)",
            c.metodo,
            c.caminho,
            if c.status == 0 {
                "sem resposta".into()
            } else {
                c.status.to_string()
            },
            c.ms
        );
    }
    let arquivo = format!("{}.json", atalaia_suap::nome_do_registro());
    let texto = serde_json::to_string_pretty(&atalaia_suap::registro(&base, &r)).unwrap();
    match std::fs::write(&arquivo, texto) {
        Ok(()) => println!("Registro (sem senha, tokens nem dados pessoais): {arquivo}"),
        Err(e) => eprintln!("Não foi possível gravar {arquivo}: {e}"),
    }
}
