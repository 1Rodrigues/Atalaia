//! Entrada pelo navegador (OAuth2 do SUAP, "authorization code" com PKCE).
//!
//! A senha nunca passa pelo Atalaia: o professor entra no próprio site do SUAP (com verificação
//! em duas etapas ou gov.br, se a conta usar) e autoriza o aplicativo "Atalaia". O SUAP devolve
//! um código para um endereço só deste computador (`http://127.0.0.1:<porta>/suap/retorno`), e
//! o Atalaia troca o código por um token. Conferido no SUAP real em 28/11/2026:
//!
//! - `/o/authorize/` e `/o/token/` (django-oauth-toolkit); cliente público, sem segredo;
//! - qualquer porta em `127.0.0.1` vale (RFC 8252), mas `localhost` é recusado;
//! - escopo `identificacao email` (o escopo `ensino` não existe: `invalid_scope`); o token
//!   acessa os mesmos endpoints que o JWT, inclusive `/api/ensino/…`;
//! - o token vale 10 h; o consentimento aparece só na primeira vez;
//! - `/o/revoke_token/` encerra o token (usado ao sair).

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::Value;

use crate::{Falha, Segredo};

/// `client_id` do aplicativo "Atalaia" cadastrado no SUAP (cliente público: o id não é segredo).
pub const CLIENT_ID_PADRAO: &str = "IEpZcdHbdlxiJiGjd7cWVDRG5NA2dfjzT4gYA3HL";

/// Caminho de retorno cadastrado no aplicativo.
pub const CAMINHO_RETORNO: &str = "/suap/retorno";

/// Escopos pedidos: nome, matrícula, campus e e-mail. Bastam para todos os endpoints usados.
pub const ESCOPOS: &str = "identificacao email";

/// `ATALAIA_SUAP_CLIENT_ID` troca o aplicativo (outro cadastro, outro SUAP).
pub fn client_id() -> String {
    std::env::var("ATALAIA_SUAP_CLIENT_ID")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| CLIENT_ID_PADRAO.into())
}

/// `ATALAIA_SUAP_CLIENT_SECRET`, só se o aplicativo for confidencial. O cadastro atual é público.
fn client_secret() -> Option<String> {
    std::env::var("ATALAIA_SUAP_CLIENT_SECRET")
        .ok()
        .filter(|v| !v.trim().is_empty())
}

/// Um pedido de autorização em andamento: o endereço para abrir no navegador e o ouvinte local
/// que recebe a resposta.
pub struct Autorizacao {
    /// Endereço do SUAP para abrir no navegador.
    pub url: String,
    base: String,
    retorno: String,
    estado: String,
    verificador: String,
    ouvinte: TcpListener,
}

/// Prepara a autorização: abre uma porta livre em 127.0.0.1 e monta o endereço com o `state` e
/// o desafio PKCE (S256).
pub fn preparar(base: &str) -> Result<Autorizacao, Falha> {
    let ouvinte = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|e| Falha::Resposta(format!("porta local: {e}")))?;
    let porta = ouvinte
        .local_addr()
        .map_err(|e| Falha::Resposta(format!("porta local: {e}")))?
        .port();
    let retorno = format!("http://127.0.0.1:{porta}{CAMINHO_RETORNO}");
    let estado = aleatorio(24)?;
    let verificador = aleatorio(48)?;
    let desafio = URL_SAFE_NO_PAD.encode(ring::digest::digest(
        &ring::digest::SHA256,
        verificador.as_bytes(),
    ));
    let base = base.trim_end_matches('/').to_string();
    let url = format!(
        "{base}/o/authorize/?response_type=code&client_id={}&redirect_uri={}&scope={}&state={estado}&code_challenge={desafio}&code_challenge_method=S256",
        codificar(&client_id()),
        codificar(&retorno),
        codificar(ESCOPOS),
    );
    Ok(Autorizacao {
        url,
        base,
        retorno,
        estado,
        verificador,
        ouvinte,
    })
}

impl Autorizacao {
    /// Espera o SUAP voltar ao Atalaia (até `limite`, ou até `cancelar` virar `true`) e troca o
    /// código pelo token. O navegador recebe uma página dizendo que já pode voltar ao Atalaia.
    pub fn esperar(self, limite: Duration, cancelar: &AtomicBool) -> Result<Segredo, Falha> {
        self.ouvinte
            .set_nonblocking(true)
            .map_err(|e| Falha::Resposta(format!("porta local: {e}")))?;
        let fim = Instant::now() + limite;
        loop {
            if cancelar.load(Ordering::Relaxed) {
                return Err(Falha::Cancelado);
            }
            if Instant::now() >= fim {
                return Err(Falha::Expirou);
            }
            match self.ouvinte.accept() {
                Ok((conexao, _)) => {
                    if let Some(r) = self.atender(conexao) {
                        return r.and_then(|codigo| self.trocar(&codigo));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(100))
                }
                Err(e) => return Err(Falha::Resposta(format!("porta local: {e}"))),
            }
        }
    }

    /// Lê um pedido do navegador. `None` quando não é o retorno do SUAP (o ícone da aba, por
    /// exemplo): a espera continua.
    fn atender(&self, mut conexao: TcpStream) -> Option<Result<String, Falha>> {
        let _ = conexao.set_nonblocking(false);
        let _ = conexao.set_read_timeout(Some(Duration::from_secs(5)));
        let mut linha = String::new();
        BufReader::new(&conexao).read_line(&mut linha).ok()?;
        let alvo = linha.split_whitespace().nth(1).unwrap_or("");
        let (caminho, consulta) = alvo.split_once('?').unwrap_or((alvo, ""));
        if caminho != CAMINHO_RETORNO {
            let _ = conexao.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
            return None;
        }
        let parametro = |nome: &str| {
            consulta.split('&').find_map(|p| {
                p.split_once('=')
                    .filter(|(k, _)| *k == nome)
                    .map(|(_, v)| decodificar(v))
            })
        };
        let resultado = if parametro("state").as_deref() != Some(self.estado.as_str()) {
            Err(Falha::Resposta(
                "o retorno do SUAP não corresponde a este pedido (state)".into(),
            ))
        } else if let Some(erro) = parametro("error") {
            if erro == "access_denied" {
                Err(Falha::Negado)
            } else {
                Err(Falha::Resposta(format!("autorização: {erro}")))
            }
        } else {
            parametro("code")
                .filter(|c| !c.is_empty())
                .ok_or_else(|| Falha::Resposta("autorização sem código".into()))
        };
        let (titulo, texto) = match &resultado {
            Ok(_) => (
                "Pronto",
                "O SUAP confirmou a sua entrada. Pode fechar esta aba e voltar ao Atalaia.",
            ),
            Err(Falha::Negado) => (
                "Acesso negado",
                "Você negou o acesso no SUAP. Volte ao Atalaia para tentar de novo ou entrar de outro jeito.",
            ),
            Err(_) => (
                "Não deu certo",
                "O SUAP não confirmou a entrada. Volte ao Atalaia e tente de novo.",
            ),
        };
        let _ = responder(&mut conexao, titulo, texto);
        Some(resultado)
    }

    fn trocar(&self, codigo: &str) -> Result<Segredo, Falha> {
        let mut form = vec![
            ("grant_type", "authorization_code".to_string()),
            ("code", codigo.to_string()),
            ("redirect_uri", self.retorno.clone()),
            ("client_id", client_id()),
            ("code_verifier", self.verificador.clone()),
        ];
        if let Some(s) = client_secret() {
            form.push(("client_secret", s));
        }
        let pares: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
        match agente()
            .post(&format!("{}/o/token/", self.base))
            .send_form(&pares)
        {
            Ok(r) => {
                let v: Value = r
                    .into_json()
                    .map_err(|e| Falha::Resposta(format!("token: {e}")))?;
                v.get("access_token")
                    .and_then(Value::as_str)
                    .map(|t| Segredo(t.to_string()))
                    .ok_or_else(|| Falha::Resposta("token: resposta sem access_token".into()))
            }
            Err(ureq::Error::Status(s, r)) => {
                let erro = r
                    .into_json::<Value>()
                    .ok()
                    .and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_string))
                    .unwrap_or_default();
                Err(Falha::Resposta(
                    format!("token: HTTP {s} {erro}").trim().to_string(),
                ))
            }
            Err(ureq::Error::Transport(t)) => Err(Falha::SemConexao(t.to_string())),
        }
    }
}

/// Encerra o token no SUAP (ao sair do painel). Erros são ignorados: o token expira sozinho em 10 h.
pub fn revogar(base: &str, token: &Segredo) {
    let mut form = vec![("token", token.0.clone()), ("client_id", client_id())];
    if let Some(s) = client_secret() {
        form.push(("client_secret", s));
    }
    let pares: Vec<(&str, &str)> = form.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let _ = agente()
        .post(&format!("{}/o/revoke_token/", base.trim_end_matches('/')))
        .send_form(&pares);
}

/// Abre o endereço no navegador padrão.
pub fn abrir_navegador(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        // `start` quebraria o endereço nos "&"; o rundll32 recebe o endereço inteiro.
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .map(|_| ())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(url)
            .spawn()
            .map(|_| ())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
    }
}

fn agente() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("Atalaia/", env!("CARGO_PKG_VERSION")))
        .build()
}

fn aleatorio(bytes: usize) -> Result<String, Falha> {
    let mut b = vec![0u8; bytes];
    SystemRandom::new()
        .fill(&mut b)
        .map_err(|_| Falha::Resposta("sem gerador aleatório".into()))?;
    Ok(URL_SAFE_NO_PAD.encode(b))
}

fn responder(conexao: &mut TcpStream, titulo: &str, texto: &str) -> std::io::Result<()> {
    let html = format!(
        "<!doctype html><html lang=\"pt-BR\"><head><meta charset=\"utf-8\"><title>Atalaia · {titulo}</title>\
         <style>body{{font-family:system-ui,sans-serif;display:grid;place-items:center;min-height:90vh;margin:0;color:#1d2a22}}\
         main{{max-width:28rem;text-align:center}}h1{{color:#2f9e41;font-size:1.6rem}}p{{line-height:1.5}}</style></head>\
         <body><main><h1>{titulo}</h1><p>{texto}</p></main></body></html>"
    );
    write!(
        conexao,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
        html.len()
    )
}

/// Codificação de URL (RFC 3986): letras, dígitos e `-._~` ficam; o resto vira `%XX`.
fn codificar(t: &str) -> String {
    t.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

fn decodificar(t: &str) -> String {
    let b = t.as_bytes();
    let mut saida = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => saida.push(b' '),
            b'%' if i + 2 < b.len() => {
                match std::str::from_utf8(&b[i + 1..i + 3])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                {
                    Some(x) => {
                        saida.push(x);
                        i += 2;
                    }
                    None => saida.push(b'%'),
                }
            }
            x => saida.push(x),
        }
        i += 1;
    }
    String::from_utf8_lossy(&saida).into_owned()
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::io::Read;

    /// O navegador "volta" ao Atalaia: pede o endereço de retorno no ouvinte local.
    fn voltar(url_retorno: &str) -> String {
        let sem = url_retorno.trim_start_matches("http://");
        let (host, caminho) = sem.split_once('/').unwrap();
        let mut c = TcpStream::connect(host).unwrap();
        write!(c, "GET /{caminho} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut r = String::new();
        c.read_to_string(&mut r).unwrap();
        r
    }

    fn param(url: &str, nome: &str) -> String {
        url.split_once('?')
            .unwrap()
            .1
            .split('&')
            .find_map(|p| {
                p.split_once('=')
                    .filter(|(k, _)| *k == nome)
                    .map(|(_, v)| decodificar(v))
            })
            .unwrap()
    }

    #[test]
    fn endereco_de_autorizacao_tem_pkce_state_e_retorno_local() {
        let a = preparar("https://suap.ifrn.edu.br/").unwrap();
        assert!(
            a.url
                .starts_with("https://suap.ifrn.edu.br/o/authorize/?response_type=code&")
        );
        assert_eq!(param(&a.url, "client_id"), client_id());
        assert_eq!(param(&a.url, "scope"), "identificacao email");
        assert_eq!(param(&a.url, "code_challenge_method"), "S256");
        let retorno = param(&a.url, "redirect_uri");
        assert!(
            retorno.starts_with("http://127.0.0.1:") && retorno.ends_with("/suap/retorno"),
            "{retorno}"
        );
        // O desafio é o SHA-256 do verificador.
        let esperado = URL_SAFE_NO_PAD.encode(ring::digest::digest(
            &ring::digest::SHA256,
            a.verificador.as_bytes(),
        ));
        assert_eq!(param(&a.url, "code_challenge"), esperado);
        assert!(a.estado.len() >= 32 && a.verificador.len() >= 43);
        assert_ne!(preparar("https://x").unwrap().estado, a.estado);
    }

    #[test]
    fn negar_no_suap_e_state_errado_terminam_a_espera() {
        let a = preparar("http://127.0.0.1:9").unwrap();
        let retorno = param(&a.url, "redirect_uri");
        let estado = a.estado.clone();
        let t =
            std::thread::spawn(move || a.esperar(Duration::from_secs(10), &AtomicBool::new(false)));
        // O ícone da aba não encerra a espera.
        let base = retorno.trim_end_matches(CAMINHO_RETORNO);
        assert!(voltar(&format!("{base}/favicon.ico")).starts_with("HTTP/1.1 404"));
        let pagina = voltar(&format!("{retorno}?error=access_denied&state={estado}"));
        assert!(pagina.contains("Acesso negado"));
        assert!(matches!(t.join().unwrap(), Err(Falha::Negado)));

        let b = preparar("http://127.0.0.1:9").unwrap();
        let retorno = param(&b.url, "redirect_uri");
        let t =
            std::thread::spawn(move || b.esperar(Duration::from_secs(10), &AtomicBool::new(false)));
        voltar(&format!("{retorno}?code=abc&state=outro"));
        assert!(matches!(t.join().unwrap(), Err(Falha::Resposta(m)) if m.contains("state")));
    }

    #[test]
    fn cancelar_e_tempo_esgotado() {
        let a = preparar("http://127.0.0.1:9").unwrap();
        assert!(matches!(
            a.esperar(Duration::from_secs(5), &AtomicBool::new(true)),
            Err(Falha::Cancelado)
        ));
        let b = preparar("http://127.0.0.1:9").unwrap();
        assert!(matches!(
            b.esperar(Duration::from_millis(150), &AtomicBool::new(false)),
            Err(Falha::Expirou)
        ));
    }

    #[test]
    fn codificacao_de_url() {
        assert_eq!(codificar("identificacao email"), "identificacao%20email");
        assert_eq!(
            codificar("http://127.0.0.1:5/a"),
            "http%3A%2F%2F127.0.0.1%3A5%2Fa"
        );
        assert_eq!(decodificar("a%20b+c%2Fd"), "a b c/d");
        assert_eq!(decodificar("100%"), "100%");
    }
}
