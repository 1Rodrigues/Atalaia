//! A linha direta com o painel: WebSocket sobre TLS, dentro da rede local.
//!
//! O agente abre a conexão (as máquinas dos estudantes não precisam de porta aberta), confere a
//! impressão digital do certificado do painel e prova que conhece o segredo do laboratório
//! respondendo a um desafio com HMAC. Depois disso: "estou vivo" a cada 2 s, eventos em lotes
//! confirmados um a um, e as ordens do painel (início e fim de sessão, comandos).

use crate::estado::Config;
use crate::fila::Fila;
use crate::pareamento;
use crate::protocolo::{self, relogio, INTERVALO_SINAL_MS, VERSAO_PROTOCOLO};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};
use serde_json::{json, Value};
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

const TEXTO_IMPRESSAO: &str = "impressão digital do certificado não confere";
/// Sem nenhuma resposta do painel por este tempo, a conexão é dada como morta.
const SILENCIO_MAXIMO: Duration = Duration::from_secs(6);

/// Quem recebe as novidades do canal (o núcleo; o vigia usa uma versão mínima).
pub trait Ouvinte: Send + Sync {
    /// Conexão aceita: hora do painel e a sessão em andamento, se houver.
    fn bemvindo(&self, hora_painel: f64, sessao: Option<&Value>);
    /// O painel iniciou, alterou (Some) ou encerrou (None) a sessão.
    fn sessao(&self, sessao: Option<&Value>);
    /// Pedido do professor; a resposta volta pelo mesmo canal. `None`: a resposta demora (precisa
    /// da sessão do aluno) e vem depois, com o mesmo `id`, por [`Ouvinte::pendentes`].
    fn comando(&self, pedido: &Value) -> Option<Value>;
    /// Resposta da central à identificação: o nome do estudante na lista da turma.
    fn aluno(&self, _dados: &Value) {}
    /// Perdeu o painel (primeira falha de uma série).
    fn caiu(&self, tentou_conectar: bool);
    /// Um computador respondeu no lugar do painel com outro certificado.
    fn painel_falso(&self, endereco: &str);
    /// Resumo leve que acompanha cada "estou vivo".
    fn resumo(&self) -> Value;
    /// Mensagens avulsas a enviar (identificação do estudante).
    fn pendentes(&self) -> Vec<Value>;
    /// Dados do "olá".
    fn apresentacao(&self) -> Value;
    /// Motivo informado ao painel quando o agente consegue avisar que vai sair.
    fn despedida(&self) -> String;
}

#[derive(Debug)]
struct CertificadoFixado {
    impressao: Vec<u8>,
    provedor: Arc<CryptoProvider>,
}

impl ServerCertVerifier for CertificadoFixado {
    fn verify_server_cert(&self, certificado: &CertificateDer<'_>, _intermediarios: &[CertificateDer<'_>],
                          _nome: &ServerName<'_>, _ocsp: &[u8], _agora: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        let visto = ring::digest::digest(&ring::digest::SHA256, certificado.as_ref());
        // Comparação sem atalho: percorre os 32 bytes sempre.
        let diferenca = visto.as_ref().iter().zip(&self.impressao).fold(0u8, |d, (a, b)| d | (a ^ b));
        if visto.as_ref().len() == self.impressao.len() && diferenca == 0 {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General(TEXTO_IMPRESSAO.into()))
        }
    }

    fn verify_tls12_signature(&self, mensagem: &[u8], certificado: &CertificateDer<'_>,
                              assinatura: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(mensagem, certificado, assinatura, &self.provedor.signature_verification_algorithms)
    }

    fn verify_tls13_signature(&self, mensagem: &[u8], certificado: &CertificateDer<'_>,
                              assinatura: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(mensagem, certificado, assinatura, &self.provedor.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provedor.signature_verification_algorithms.supported_schemes()
    }
}

type Linha = WebSocket<StreamOwned<ClientConnection, TcpStream>>;

enum Falha {
    /// Não deu nem para chegar ao painel.
    SemContato,
    /// Chegou, mas o certificado é de outro.
    Impostor(String),
    /// A conversa começou e caiu.
    Caiu,
}

pub struct Canal {
    cfg: Config,
    maquina_id: String,
    fila: Arc<Fila>,
    parar: Arc<AtomicBool>,
    pub conectado: AtomicBool,
    tls: Arc<ClientConfig>,
}

impl Canal {
    pub fn novo(cfg: Config, fila: Arc<Fila>, parar: Arc<AtomicBool>) -> Result<Canal, String> {
        let impressao = pareamento::de_hex(&cfg.impressao_digital).filter(|i| i.len() == 32)
            .ok_or("impressão digital inválida na configuração")?;
        let provedor = Arc::new(rustls::crypto::ring::default_provider());
        let tls = ClientConfig::builder_with_provider(provedor.clone())
            .with_safe_default_protocol_versions().map_err(|e| e.to_string())?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(CertificadoFixado { impressao, provedor }))
            .with_no_client_auth();
        let maquina_id = cfg.maquina_id();
        Ok(Canal { cfg, maquina_id, fila, parar, conectado: AtomicBool::new(false), tls: Arc::new(tls) })
    }

    fn parando(&self) -> bool {
        self.parar.load(Ordering::Acquire)
    }

    fn dormir(&self, tempo: Duration) {
        let fim = Instant::now() + tempo;
        while Instant::now() < fim && !self.parando() {
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// Mantém a linha com o painel até mandarem parar; se cair, tenta de novo indefinidamente.
    pub fn rodar(&self, ouvinte: &dyn Ouvinte) {
        let mut conhecido: Option<SocketAddr> = None;
        let mut em_queda = false;
        while !self.parando() {
            let destino = conhecido.or_else(|| self.localizar());
            let falha = match destino {
                Some(endereco) => self.conversar(endereco, ouvinte, &mut conhecido, &mut em_queda),
                None => Falha::SemContato,
            };
            self.conectado.store(false, Ordering::Release);
            if self.parando() {
                break;
            }
            conhecido = None;
            if let Falha::Impostor(endereco) = &falha {
                ouvinte.painel_falso(endereco);
            }
            if !em_queda {
                em_queda = true;
                ouvinte.caiu(!matches!(falha, Falha::SemContato));
            }
            self.dormir(Duration::from_millis(if matches!(falha, Falha::Caiu) { 500 } else { 1500 }));
        }
    }

    fn localizar(&self) -> Option<SocketAddr> {
        match &self.cfg.painel {
            Some(host) => (host.as_str(), self.cfg.porta).to_socket_addrs().ok()?.next(),
            None => descobrir_painel(&self.cfg.token, protocolo::PORTA_DESCOBERTA, Duration::from_secs(2)),
        }
    }

    fn abrir(&self, endereco: SocketAddr) -> Result<Linha, Falha> {
        let tcp = TcpStream::connect_timeout(&endereco, Duration::from_secs(3)).map_err(|_| Falha::SemContato)?;
        let _ = tcp.set_nodelay(true);
        let _ = tcp.set_read_timeout(Some(Duration::from_secs(10)));
        let _ = tcp.set_write_timeout(Some(Duration::from_secs(5)));
        let nome = ServerName::IpAddress(endereco.ip().into());
        let conexao = ClientConnection::new(self.tls.clone(), nome).map_err(|_| Falha::SemContato)?;
        let fluxo = StreamOwned::new(conexao, tcp);
        let alvo = match endereco {
            SocketAddr::V4(v4) => format!("wss://{}:{}/agente", v4.ip(), v4.port()),
            SocketAddr::V6(v6) => format!("wss://[{}]:{}/agente", v6.ip(), v6.port()),
        };
        match tungstenite::client::client(alvo.as_str(), fluxo) {
            Ok((ws, _)) => Ok(ws),
            Err(erro) => {
                if erro.to_string().contains(TEXTO_IMPRESSAO) {
                    Err(Falha::Impostor(endereco.ip().to_string()))
                } else {
                    Err(Falha::SemContato)
                }
            }
        }
    }

    fn ler_json(ws: &mut Linha) -> Option<Value> {
        loop {
            match ws.read().ok()? {
                Message::Text(texto) => return serde_json::from_str(&texto).ok(),
                Message::Close(_) => return None,
                _ => continue,
            }
        }
    }

    fn enviar(ws: &mut Linha, mensagem: &Value) -> bool {
        ws.send(Message::Text(mensagem.to_string())).is_ok()
    }

    fn conversar(&self, endereco: SocketAddr, ouvinte: &dyn Ouvinte, conhecido: &mut Option<SocketAddr>,
                 em_queda: &mut bool) -> Falha {
        let mut ws = match self.abrir(endereco) {
            Ok(ws) => ws,
            Err(falha) => return falha,
        };
        // 1) Aperto de mão: desafio do painel, resposta assinada, boas-vindas.
        let Some(desafio) = Self::ler_json(&mut ws) else { return Falha::SemContato };
        if desafio["t"] != "desafio" || desafio["v"].as_i64() != Some(VERSAO_PROTOCOLO) {
            return Falha::SemContato;
        }
        let nonce = desafio["nonce"].as_str().unwrap_or("");
        let mut ola = ouvinte.apresentacao();
        ola["t"] = json!("ola");
        ola["v"] = json!(VERSAO_PROTOCOLO);
        ola["maquina_id"] = json!(self.maquina_id);
        ola["assinatura"] = json!(pareamento::assinar(&self.cfg.token, &format!("{nonce}|{}", self.maquina_id)));
        if !Self::enviar(&mut ws, &ola) {
            return Falha::SemContato;
        }
        let Some(bemvindo) = Self::ler_json(&mut ws) else { return Falha::SemContato };
        if bemvindo["t"] != "bemvindo" {
            return Falha::SemContato;
        }
        *conhecido = Some(endereco);
        *em_queda = false;
        self.conectado.store(true, Ordering::Release);
        ouvinte.bemvindo(bemvindo["hora"].as_f64().unwrap_or_else(relogio),
                         Some(&bemvindo["sessao"]).filter(|s| s.is_object()));

        // 2) Conversa.
        let _ = ws.get_ref().sock.set_read_timeout(Some(Duration::from_millis(200)));
        let intervalo = Duration::from_millis(INTERVALO_SINAL_MS);
        let mut ultimo_sinal = Instant::now() - intervalo;
        let mut ultima_resposta = Instant::now();
        let mut aguardando: Option<Instant> = None;
        let mut ultima_varredura = Instant::now() - Duration::from_secs(5);
        loop {
            if self.parando() {
                self.despedir(&mut ws, ouvinte);
                return Falha::Caiu;
            }
            match ws.read() {
                Ok(Message::Text(texto)) => {
                    ultima_resposta = Instant::now();
                    let Ok(dados) = serde_json::from_str::<Value>(&texto) else { continue };
                    match dados["t"].as_str() {
                        Some("recebido") => {
                            let ids: Vec<String> = dados["ids"].as_array().map(|a| {
                                a.iter().filter_map(|i| i.as_str().map(str::to_string)).collect()
                            }).unwrap_or_default();
                            self.fila.confirmar(&ids);
                            aguardando = None;
                            ultima_varredura = Instant::now() - Duration::from_secs(5);
                        }
                        Some("sessao") => {
                            let iniciada = dados["estado"] == "iniciada" && dados["sessao"].is_object();
                            ouvinte.sessao(if iniciada { Some(&dados["sessao"]) } else { None });
                        }
                        Some("comando") => {
                            if let Some(mut resposta) = ouvinte.comando(&dados) {
                                resposta["t"] = json!("resposta");
                                resposta["id"] = dados["id"].clone();
                                if !Self::enviar(&mut ws, &resposta) {
                                    return Falha::Caiu;
                                }
                            }
                        }
                        Some("aluno") => ouvinte.aluno(&dados),
                        _ => {}
                    }
                }
                Ok(Message::Close(_)) => return Falha::Caiu,
                Ok(_) => ultima_resposta = Instant::now(),
                Err(tungstenite::Error::Io(erro)) if matches!(erro.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(_) => return Falha::Caiu,
            }
            if ultima_resposta.elapsed() > SILENCIO_MAXIMO {
                return Falha::Caiu;                       // cabo puxado: ninguém responde
            }
            if ultimo_sinal.elapsed() >= intervalo {
                ultimo_sinal = Instant::now();
                let sinal = json!({"t": "sinal", "ts": relogio(), "resumo": ouvinte.resumo()});
                // O "ping" pede uma resposta do painel: é ela que prova que a linha está de pé.
                if !Self::enviar(&mut ws, &sinal) || ws.send(Message::Ping(Vec::new())).is_err() {
                    return Falha::Caiu;
                }
            }
            for mensagem in ouvinte.pendentes() {
                if !Self::enviar(&mut ws, &mensagem) {
                    return Falha::Caiu;
                }
            }
            if let Some(desde) = aguardando {
                if desde.elapsed() > SILENCIO_MAXIMO {
                    return Falha::Caiu;
                }
            } else if self.fila.novidade.swap(false, Ordering::AcqRel) || ultima_varredura.elapsed() > Duration::from_secs(1) {
                ultima_varredura = Instant::now();
                let lote = self.fila.lote(100);
                if !lote.is_empty() {
                    if !Self::enviar(&mut ws, &json!({"t": "eventos", "lote": lote})) {
                        return Falha::Caiu;
                    }
                    aguardando = Some(Instant::now());
                }
            }
        }
    }

    /// Últimos instantes: entrega o que der e diz ao painel por que está saindo.
    fn despedir(&self, ws: &mut Linha, ouvinte: &dyn Ouvinte) {
        let motivo = ouvinte.despedida();
        let lote = self.fila.lote(200);
        if !lote.is_empty() && Self::enviar(ws, &json!({"t": "eventos", "lote": lote})) {
            let fim = Instant::now() + Duration::from_millis(1500);
            while Instant::now() < fim {
                if let Ok(Message::Text(texto)) = ws.read() {
                    if let Ok(dados) = serde_json::from_str::<Value>(&texto) {
                        if dados["t"] == "recebido" {
                            let ids: Vec<String> = dados["ids"].as_array().map(|a| {
                                a.iter().filter_map(|i| i.as_str().map(str::to_string)).collect()
                            }).unwrap_or_default();
                            self.fila.confirmar(&ids);
                            break;
                        }
                    }
                }
            }
        }
        if !motivo.is_empty() {
            let _ = Self::enviar(ws, &json!({"t": "despedida", "motivo": motivo}));
        }
        let _ = ws.close(None);
        let _ = ws.flush();
    }
}

/// Pergunta na rede local "onde está o painel?" e confere a assinatura da resposta.
pub fn descobrir_painel(token: &str, porta_descoberta: u16, espera: Duration) -> Option<SocketAddr> {
    let soquete = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    soquete.set_broadcast(true).ok()?;
    soquete.set_read_timeout(Some(Duration::from_millis(250))).ok()?;
    let nonce = protocolo::novo_id()[..16].to_string();
    let pergunta = json!({"atalaia": VERSAO_PROTOCOLO, "q": "onde", "nonce": nonce}).to_string();
    let mut destinos = vec!["255.255.255.255".to_string(), "127.0.0.1".to_string()];
    destinos.extend(crate::plataforma::enderecos_de_difusao());
    for destino in destinos {
        let _ = soquete.send_to(pergunta.as_bytes(), (destino.as_str(), porta_descoberta));
    }
    let fim = Instant::now() + espera;
    let mut buffer = [0u8; 2048];
    while Instant::now() < fim {
        let Ok((lidos, origem)) = soquete.recv_from(&mut buffer) else { continue };
        let Ok(resposta) = serde_json::from_slice::<Value>(&buffer[..lidos]) else { continue };
        let Some(porta) = resposta["porta"].as_u64().filter(|p| *p > 0 && *p < 65536) else { continue };
        if resposta["nonce"] == nonce.as_str()
            && pareamento::conferir(token, &format!("{nonce}|{porta}"), resposta["mac"].as_str().unwrap_or("")) {
            return Some(SocketAddr::new(origem.ip(), porta as u16));
        }
    }
    None
}
