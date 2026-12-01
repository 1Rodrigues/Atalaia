//! O "agente falso" dos testes de integração: fala o protocolo com a central de verdade e
//! manda o que o teste quiser.
#![allow(dead_code)]

use atalaia_central::{Central, Configuracao, NovaSessao};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};
use serde_json::{json, Value};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

pub type Linha = WebSocket<StreamOwned<ClientConnection, TcpStream>>;

#[derive(Debug)]
struct Fixado(String, Arc<CryptoProvider>);

impl ServerCertVerifier for Fixado {
    fn verify_server_cert(
        &self,
        certificado: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if atalaia_central::pareamento::sha256_hex(certificado.as_ref()) == self.0 {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("certificado de outro".into()))
        }
    }
    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        a: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(m, c, a, &self.1.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        a: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(m, c, a, &self.1.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.1.signature_verification_algorithms.supported_schemes()
    }
}

pub struct Laboratorio {
    pub central: Central,
    pub pasta: std::path::PathBuf,
    pub token: String,
    pub impressao: String,
}

impl Drop for Laboratorio {
    fn drop(&mut self) {
        self.central.parar();
        let _ = std::fs::remove_dir_all(&self.pasta);
    }
}

pub fn laboratorio(nome: &str) -> Laboratorio {
    let pasta = std::env::temp_dir().join(format!("atalaia-brechas-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    let central = Central::iniciar(Configuracao {
        pasta: pasta.clone(),
        porta_agentes: 0,
        porta_descoberta: None,
        laboratorio: None,
    })
    .unwrap();
    let codigo = central.codigo_pareamento();
    let dados: Value = serde_json::from_slice(
        &URL_SAFE_NO_PAD
            .decode(codigo.trim_start_matches("ATL1-"))
            .unwrap(),
    )
    .unwrap();
    Laboratorio {
        central,
        pasta,
        token: dados["t"].as_str().unwrap().into(),
        impressao: dados["f"].as_str().unwrap().into(),
    }
}

impl Laboratorio {
    /// Abre TLS + WebSocket, sem aperto de mão do protocolo.
    pub fn linha(&self) -> std::io::Result<Linha> {
        let provedor = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provedor.clone())
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Fixado(self.impressao.clone(), provedor)))
            .with_no_client_auth();
        let tcp = TcpStream::connect(("127.0.0.1", self.central.porta()))?;
        tcp.set_read_timeout(Some(Duration::from_secs(5)))?;
        let nome = ServerName::IpAddress(std::net::IpAddr::from([127, 0, 0, 1]).into());
        let tls = StreamOwned::new(ClientConnection::new(Arc::new(config), nome).unwrap(), tcp);
        let url = format!("wss://127.0.0.1:{}/agente", self.central.porta());
        tungstenite::client::client(url.as_str(), tls)
            .map(|(ws, _)| ws)
            .map_err(|e| std::io::Error::other(e.to_string()))
    }

    /// Agente pareado (sabe o segredo) com o id dado. Devolve a linha depois do `bemvindo`.
    pub fn agente(&self, maquina_id: &str, usuario: &str) -> Linha {
        self.agente_no_pc(maquina_id, usuario, "PC-FALSO", None)
    }

    /// Como [`Laboratorio::agente`], com o nome do computador e o lugar no LAB03.
    pub fn agente_no_pc(
        &self,
        maquina_id: &str,
        usuario: &str,
        hostname: &str,
        pc: Option<u32>,
    ) -> Linha {
        let mut ws = self.linha().unwrap();
        let desafio = ler(&mut ws).unwrap();
        let nonce = desafio["nonce"].as_str().unwrap();
        let assinatura =
            atalaia_central::pareamento::assinar(&self.token, &format!("{nonce}|{maquina_id}"));
        let local = pc.map(|pc| json!({"laboratorio": "LAB03", "pc": pc}));
        enviar(
            &mut ws,
            json!({"t": "ola", "v": 1, "maquina_id": maquina_id, "hostname": hostname, "so": "Windows",
                               "versao": "0.3.0", "usuario": usuario, "local": local, "assinatura": assinatura}),
        );
        let bemvindo = ler(&mut ws).expect("bemvindo");
        assert_eq!(bemvindo["t"], "bemvindo");
        ws
    }

    pub fn sessao(&self) -> String {
        self.central
            .iniciar_sessao(NovaSessao {
                nome: "Prova".into(),
                turma: "TADS".into(),
                professor: "Prof".into(),
                duracao_min: 60,
                politica: json!({}),
                lista: [("20231234".to_string(), "Ana Lima".to_string())].into(),
            })
            .unwrap()
            .id
    }

    /// Desliga a central e liga de novo na mesma pasta (o painel fechou e abriu).
    pub fn religar(&mut self) {
        self.central.parar();
        std::thread::sleep(Duration::from_millis(1200));
        self.central = Central::iniciar(Configuracao {
            pasta: self.pasta.clone(),
            porta_agentes: 0,
            porta_descoberta: None,
            laboratorio: None,
        })
        .unwrap();
    }

    pub fn eventos(&self, sessao: &str, tipo: &str) -> usize {
        self.central
            .eventos(sessao)
            .unwrap()
            .iter()
            .filter(|e| e.tipo == tipo)
            .count()
    }
}

pub fn enviar(ws: &mut Linha, valor: Value) {
    ws.send(Message::Text(valor.to_string())).unwrap();
}

/// Próxima mensagem de texto; `None` se a linha caiu ou fechou.
pub fn ler(ws: &mut Linha) -> Option<Value> {
    loop {
        match ws.read() {
            Ok(Message::Text(t)) => return serde_json::from_str(&t).ok(),
            Ok(Message::Close(_)) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

/// Lê até achar a mensagem do tipo `t` (pulando sessão, comandos...).
pub fn esperar_tipo(ws: &mut Linha, t: &str) -> Option<Value> {
    let limite = Instant::now() + Duration::from_secs(5);
    while Instant::now() < limite {
        let m = ler(ws)?;
        if m["t"] == t {
            return Some(m);
        }
    }
    None
}

pub fn evento(sessao: &str, id: &str, ts: f64) -> Value {
    json!({"id": id, "sessao_id": sessao, "ts": ts, "tipo": "teste", "gravidade": "alerta", "descricao": "x", "detalhes": {}})
}

pub fn agora() -> f64 {
    atalaia_central::agora()
}

pub const ID: &str = "0123456789abcdef0123456789abcdef";

pub const PC1: &str = "pc01-00000000000000";
pub const PC2: &str = "pc02-00000000000000";
pub const PC3: &str = "pc03-00000000000000";

/// Evento que o agente manda quando o aluno informa a matrícula no app.
pub fn matricula_no_app(sessao: &str, id: &str, matricula: &str) -> Value {
    json!({"id": id, "sessao_id": sessao, "ts": agora(), "tipo": "matricula_informada", "gravidade": "info",
           "descricao": "Estudante informou a matrícula no app", "detalhes": {"matricula": matricula}})
}

/// Evento que o agente manda quando o aluno digita o nome no app.
pub fn nome_no_app(sessao: &str, id: &str, nome: &str) -> Value {
    json!({"id": id, "sessao_id": sessao, "ts": agora(), "tipo": "nome_informado", "gravidade": "info",
           "descricao": "Estudante informou o nome no app", "detalhes": {"nome": nome}})
}

/// Evento `entrega` (o aluno apertou "Terminei").
pub fn entrega(sessao: &str, id: &str) -> Value {
    json!({"id": id, "sessao_id": sessao, "ts": agora(), "tipo": "entrega", "gravidade": "info",
           "descricao": "Estudante avisou que terminou a avaliação", "detalhes": {}})
}
