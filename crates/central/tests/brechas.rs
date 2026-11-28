//! A central contra um agente adulterado: o estudante tem a máquina na mão e pode extrair o
//! segredo, então nada do que chega é confiável. Casos portados de `tests/test_brechas.py`
//! (painel Python), um "agente falso" que fala o protocolo e manda o que não devia.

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

type Linha = WebSocket<StreamOwned<ClientConnection, TcpStream>>;

#[derive(Debug)]
struct Fixado(String, Arc<CryptoProvider>);

impl ServerCertVerifier for Fixado {
    fn verify_server_cert(&self, certificado: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>,
                          _: &[u8], _: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        if atalaia_central::pareamento::sha256_hex(certificado.as_ref()) == self.0 {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("certificado de outro".into()))
        }
    }
    fn verify_tls12_signature(&self, m: &[u8], c: &CertificateDer<'_>, a: &DigitallySignedStruct)
                              -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(m, c, a, &self.1.signature_verification_algorithms)
    }
    fn verify_tls13_signature(&self, m: &[u8], c: &CertificateDer<'_>, a: &DigitallySignedStruct)
                              -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(m, c, a, &self.1.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.1.signature_verification_algorithms.supported_schemes()
    }
}

struct Laboratorio {
    central: Central,
    pasta: std::path::PathBuf,
    token: String,
    impressao: String,
}

impl Drop for Laboratorio {
    fn drop(&mut self) {
        self.central.parar();
        let _ = std::fs::remove_dir_all(&self.pasta);
    }
}

fn laboratorio(nome: &str) -> Laboratorio {
    let pasta = std::env::temp_dir().join(format!("atalaia-brechas-{nome}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    let central = Central::iniciar(Configuracao { pasta: pasta.clone(), porta_agentes: 0, porta_descoberta: None, laboratorio: None }).unwrap();
    let codigo = central.codigo_pareamento();
    let dados: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(codigo.trim_start_matches("ATL1-")).unwrap()).unwrap();
    Laboratorio {
        central,
        pasta,
        token: dados["t"].as_str().unwrap().into(),
        impressao: dados["f"].as_str().unwrap().into(),
    }
}

impl Laboratorio {
    /// Abre TLS + WebSocket, sem aperto de mão do protocolo.
    fn linha(&self) -> std::io::Result<Linha> {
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
    fn agente(&self, maquina_id: &str, usuario: &str) -> Linha {
        self.agente_no_pc(maquina_id, usuario, "PC-FALSO", None)
    }

    /// Como [`Laboratorio::agente`], com o nome do computador e o lugar no LAB03.
    fn agente_no_pc(&self, maquina_id: &str, usuario: &str, hostname: &str, pc: Option<u32>) -> Linha {
        let mut ws = self.linha().unwrap();
        let desafio = ler(&mut ws).unwrap();
        let nonce = desafio["nonce"].as_str().unwrap();
        let assinatura = atalaia_central::pareamento::assinar(&self.token, &format!("{nonce}|{maquina_id}"));
        let local = pc.map(|pc| json!({"laboratorio": "LAB03", "pc": pc}));
        enviar(&mut ws, json!({"t": "ola", "v": 1, "maquina_id": maquina_id, "hostname": hostname, "so": "Windows",
                               "versao": "0.3.0", "usuario": usuario, "local": local, "assinatura": assinatura}));
        let bemvindo = ler(&mut ws).expect("bemvindo");
        assert_eq!(bemvindo["t"], "bemvindo");
        ws
    }

    fn sessao(&self) -> String {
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

    fn eventos(&self, sessao: &str, tipo: &str) -> usize {
        self.central.eventos(sessao).unwrap().iter().filter(|e| e.tipo == tipo).count()
    }
}

fn enviar(ws: &mut Linha, valor: Value) {
    ws.send(Message::Text(valor.to_string())).unwrap();
}

/// Próxima mensagem de texto; `None` se a linha caiu ou fechou.
fn ler(ws: &mut Linha) -> Option<Value> {
    loop {
        match ws.read() {
            Ok(Message::Text(t)) => return serde_json::from_str(&t).ok(),
            Ok(Message::Close(_)) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

/// Lê até achar a mensagem do tipo `t` (pulando sessão, comandos...).
fn esperar_tipo(ws: &mut Linha, t: &str) -> Option<Value> {
    let limite = Instant::now() + Duration::from_secs(5);
    while Instant::now() < limite {
        let m = ler(ws)?;
        if m["t"] == t {
            return Some(m);
        }
    }
    None
}

fn evento(sessao: &str, id: &str, ts: f64) -> Value {
    json!({"id": id, "sessao_id": sessao, "ts": ts, "tipo": "teste", "gravidade": "alerta", "descricao": "x", "detalhes": {}})
}

fn agora() -> f64 {
    atalaia_central::agora()
}

const ID: &str = "0123456789abcdef0123456789abcdef";

#[test]
fn id_de_maquina_fora_do_formato_e_recusado() {
    let lab = laboratorio("formato");
    for id in ["../../x", "curto", "a b c d e f g h", &"x".repeat(65)] {
        let mut ws = lab.linha().unwrap();
        let nonce = ler(&mut ws).unwrap()["nonce"].as_str().unwrap().to_string();
        let assinatura = atalaia_central::pareamento::assinar(&lab.token, &format!("{nonce}|{id}"));
        enviar(&mut ws, json!({"t": "ola", "v": 1, "maquina_id": id, "assinatura": assinatura}));
        assert!(ler(&mut ws).is_none(), "aceitou o id {id:?}");
    }
    assert!(lab.central.maquinas().is_empty());
}

#[test]
fn ola_que_nao_e_objeto_fecha_a_linha() {
    let lab = laboratorio("ola");
    let mut ws = lab.linha().unwrap();
    ler(&mut ws).unwrap();
    ws.send(Message::Text("[1, 2, 3]".into())).unwrap();
    assert!(ler(&mut ws).is_none());
}

#[test]
fn campos_estranhos_nao_derrubam_a_linha_nem_entram_no_registro() {
    let lab = laboratorio("campos");
    let sessao = lab.sessao();
    let mut ws = lab.agente(ID, "20231234");
    let lote = json!([
        {"id": 7, "sessao_id": sessao, "ts": agora(), "tipo": "x", "gravidade": "alerta", "descricao": "id numérico"},
        {"id": "e1", "sessao_id": sessao, "ts": "ontem", "tipo": "x", "gravidade": "alerta", "descricao": "hora em texto"},
        {"id": "e2", "sessao_id": sessao, "ts": agora(), "tipo": ["x"], "gravidade": "alerta", "descricao": "tipo lista"},
        {"id": "e3", "sessao_id": sessao, "ts": agora(), "tipo": "x", "gravidade": "gravíssimo", "descricao": "gravidade"},
        {"id": "e4", "sessao_id": sessao, "ts": agora(), "tipo": "x", "gravidade": "alerta", "descricao": "d", "detalhes": [1]},
        {"id": "e5", "sessao_id": sessao, "ts": 1e308, "tipo": "valido", "gravidade": "info", "descricao": "hora no futuro"},
        "não é objeto",
    ]);
    enviar(&mut ws, json!({"t": "eventos", "lote": lote}));
    let recebido = esperar_tipo(&mut ws, "recebido").expect("linha caiu");
    assert_eq!(recebido["ids"], json!(["e1", "e2", "e3", "e4", "e5"]));
    let gravados: Vec<_> = lab.central.eventos(&sessao).unwrap().into_iter().filter(|e| e.maquina_id == ID).collect();
    assert_eq!(gravados.len(), 1, "{gravados:?}");
    assert!(gravados[0].ts <= agora() + 6.0, "hora do futuro entrou");
    // A linha continua de pé.
    enviar(&mut ws, json!({"t": "sinal", "resumo": {"usuario": 42, "lixo": "x".repeat(5000)}}));
    enviar(&mut ws, json!({"t": "eventos", "lote": [evento(&sessao, "depois", agora())]}));
    assert!(esperar_tipo(&mut ws, "recebido").is_some());
    let maquina = lab.central.maquinas().remove(0);
    assert_eq!(maquina.resumo, json!({}), "resumo grande demais entrou");
}

#[test]
fn detalhes_grande_vira_amostra_e_a_cadeia_confere() {
    let lab = laboratorio("detalhes");
    let sessao = lab.sessao();
    let mut ws = lab.agente(ID, "20231234");
    let mut e = evento(&sessao, "grande", agora());
    e["detalhes"] = json!({"texto": "ç".repeat(10_000)});
    enviar(&mut ws, json!({"t": "eventos", "lote": [e]}));
    esperar_tipo(&mut ws, "recebido").unwrap();
    let gravado = lab.central.eventos(&sessao).unwrap().into_iter().find(|e| e.id == "grande").unwrap();
    assert_eq!(gravado.detalhes["truncado"], true);
    assert!(gravado.detalhes["amostra"].as_str().unwrap().chars().count() <= 500);
    assert!(lab.central.verificar_integridade(&sessao).unwrap().integro);
}

#[test]
fn evento_em_sessao_encerrada_so_de_quem_participou_e_marcado() {
    let lab = laboratorio("encerrada");
    let sessao = lab.sessao();
    let mut aluno = lab.agente(ID, "20231234");
    let durante = agora();
    enviar(&mut aluno, json!({"t": "eventos", "lote": [evento(&sessao, "durante", durante)]}));
    esperar_tipo(&mut aluno, "recebido").unwrap();
    lab.central.encerrar_sessao().unwrap();

    // Entrega atrasada de quem estava na prova (agente que ficou sem rede): vale e fica marcada.
    enviar(&mut aluno, json!({"t": "eventos", "lote": [evento(&sessao, "atrasado", durante + 1.0)]}));
    esperar_tipo(&mut aluno, "recebido").unwrap();
    // Outra máquina, que conhece o id da prova, tentando escrever nela depois.
    let mut intrusa = lab.agente("intrusa-0000000000", "outro");
    enviar(&mut intrusa, json!({"t": "eventos", "lote": [evento(&sessao, "injetado", durante + 1.0)]}));
    esperar_tipo(&mut intrusa, "recebido").unwrap();

    let eventos = lab.central.eventos(&sessao).unwrap();
    let atrasado = eventos.iter().find(|e| e.id == "atrasado").expect("entrega atrasada descartada");
    assert_eq!(atrasado.detalhes["chegou_apos_fim"], true);
    assert!(!eventos.iter().any(|e| e.id == "injetado"), "evento injetado em sessão encerrada");
    let conferencia = lab.central.verificar_integridade(&sessao).unwrap();
    assert!(conferencia.integro, "{conferencia:?}");
    assert_eq!((conferencia.lacre_confere, conferencia.apos_lacre), (Some(true), 1));
}

#[test]
fn rajada_de_eventos_fica_no_teto_e_gera_um_aviso() {
    let lab = laboratorio("rajada");
    let sessao = lab.sessao();
    let mut ws = lab.agente(ID, "20231234");
    let mut confirmados = 0;
    for lote in 0..3 {
        let eventos: Vec<Value> = (0..500).map(|i| evento(&sessao, &format!("r{lote}-{i}"), agora())).collect();
        enviar(&mut ws, json!({"t": "eventos", "lote": eventos}));
        confirmados += esperar_tipo(&mut ws, "recebido").unwrap()["ids"].as_array().unwrap().len();
    }
    assert!((500..600).contains(&confirmados), "confirmou {confirmados} de 1500");
    assert_eq!(lab.eventos(&sessao, "excesso_eventos"), 1);
}

#[test]
fn identificacao_em_rajada_vale_uma_vez() {
    let lab = laboratorio("identificacao");
    let sessao = lab.sessao();
    let mut ws = lab.agente(ID, "20231234");
    for _ in 0..30 {
        enviar(&mut ws, json!({"t": "identificacao", "matricula": "20231234", "nome": ""}));
    }
    let aluno = esperar_tipo(&mut ws, "aluno").unwrap();
    assert_eq!(aluno["nome"], "Ana Lima");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(lab.eventos(&sessao, "identificacao"), 1);
}

const PC1: &str = "pc01-00000000000000";
const PC2: &str = "pc02-00000000000000";
const PC3: &str = "pc03-00000000000000";

/// Evento que o agente manda quando o aluno informa a matrícula no app.
fn matricula_no_app(sessao: &str, id: &str, matricula: &str) -> Value {
    json!({"id": id, "sessao_id": sessao, "ts": agora(), "tipo": "matricula_informada", "gravidade": "info",
           "descricao": "Estudante informou a matrícula no app", "detalhes": {"matricula": matricula}})
}

#[test]
fn matricula_em_uso_em_outra_maquina_e_recusada() {
    let lab = laboratorio("em-uso");
    let sessao = lab.sessao();
    let mut primeira = lab.agente_no_pc(PC1, "20231234", "DESKTOP-A", Some(1));
    enviar(&mut primeira, json!({"t": "identificacao", "matricula": "20231234", "nome": ""}));
    assert_eq!(esperar_tipo(&mut primeira, "aluno").unwrap()["nome"], "Ana Lima");

    // Pelo login do Windows: a segunda máquina não vira a Ana, o app recebe o motivo.
    let mut segunda = lab.agente_no_pc(PC2, "20231234", "DESKTOP-B", Some(2));
    enviar(&mut segunda, json!({"t": "identificacao", "matricula": "20231234", "nome": ""}));
    let resposta = esperar_tipo(&mut segunda, "aluno").unwrap();
    assert_eq!(resposta["recusado"], true);
    assert_eq!(resposta["matricula"], "", "o app antigo precisa pedir a matrícula de novo");
    assert_eq!(resposta["motivo"], "Esta matrícula já está em uso no LAB03-PC01. Chame o professor.");
    let maquinas = lab.central.maquinas();
    let pc2 = maquinas.iter().find(|m| m.id == PC2).unwrap();
    assert_eq!(pc2.recusada.as_deref(), Some("20231234"));
    assert_ne!(pc2.participante.as_ref().and_then(|p| p.matricula.clone()).as_deref(), Some("20231234"));
    let alerta = lab.central.eventos(&sessao).unwrap().into_iter().find(|e| e.tipo == "matricula_em_uso").unwrap();
    assert_eq!((alerta.gravidade.as_str(), alerta.maquina_id.as_str()), ("alerta", PC2));
    assert!(alerta.descricao.contains("LAB03-PC01 (DESKTOP-A)") && alerta.descricao.contains("LAB03-PC02 (DESKTOP-B)"),
            "{}", alerta.descricao);

    // Informada no app (conta genérica do laboratório): também recusada.
    let mut terceira = lab.agente_no_pc(PC3, "aluno", "DESKTOP-C", Some(3));
    enviar(&mut terceira, json!({"t": "eventos", "lote": [matricula_no_app(&sessao, "no-app", "20231234")]}));
    let resposta = esperar_tipo(&mut terceira, "aluno").unwrap();
    assert_eq!(resposta["recusado"], true);
    assert_eq!(lab.eventos(&sessao, "matricula_em_uso"), 2);
    assert_eq!(lab.eventos(&sessao, "identificacao"), 1);
}

#[test]
fn matricula_liberada_quando_o_aluno_termina_na_outra_maquina() {
    let lab = laboratorio("terminou");
    let sessao = lab.sessao();
    let mut primeira = lab.agente_no_pc(PC1, "20231234", "DESKTOP-A", Some(1));
    enviar(&mut primeira, json!({"t": "identificacao", "matricula": "20231234", "nome": ""}));
    esperar_tipo(&mut primeira, "aluno").unwrap();
    let entrega = json!({"id": "terminei", "sessao_id": sessao, "ts": agora(), "tipo": "entrega", "gravidade": "info",
                         "descricao": "Estudante avisou que terminou a avaliação", "detalhes": {}});
    enviar(&mut primeira, json!({"t": "eventos", "lote": [entrega]}));
    esperar_tipo(&mut primeira, "recebido").unwrap();

    let mut segunda = lab.agente_no_pc(PC2, "aluno", "DESKTOP-B", Some(2));
    enviar(&mut segunda, json!({"t": "eventos", "lote": [matricula_no_app(&sessao, "no-app", "20231234")]}));
    let resposta = esperar_tipo(&mut segunda, "aluno").unwrap();
    assert_eq!((resposta["matricula"].as_str(), resposta["nome"].as_str()), (Some("20231234"), Some("Ana Lima")));
    assert!(resposta.get("recusado").is_none());
    let troca = lab.central.eventos(&sessao).unwrap().into_iter().find(|e| e.tipo == "troca_de_computador").unwrap();
    assert_eq!((troca.gravidade.as_str(), troca.maquina_id.as_str()), ("aviso", PC2));
    assert!(troca.descricao.contains("terminou a avaliação"), "{}", troca.descricao);
    assert_eq!(lab.eventos(&sessao, "matricula_em_uso"), 0);
}

/// Evento que o agente manda quando o aluno digita o nome no app.
fn nome_no_app(sessao: &str, id: &str, nome: &str) -> Value {
    json!({"id": id, "sessao_id": sessao, "ts": agora(), "tipo": "nome_informado", "gravidade": "info",
           "descricao": "Estudante informou o nome no app", "detalhes": {"nome": nome}})
}

#[test]
fn fora_da_lista_o_aluno_informa_o_nome_e_fica_marcado() {
    let lab = laboratorio("nome");
    let sessao = lab.sessao();
    let mut ws = lab.agente_no_pc(PC1, "20239999", "DESKTOP-A", Some(1));
    // Sem o nome da conta do Windows (vazio ou igual à matrícula), a central pede o nome.
    enviar(&mut ws, json!({"t": "identificacao", "matricula": "20239999", "nome": "20239999"}));
    let resposta = esperar_tipo(&mut ws, "aluno").unwrap();
    assert_eq!((resposta["nome"].as_str(), resposta["pedir_nome"].as_bool()), (Some(""), Some(true)));
    assert_eq!(lab.eventos(&sessao, "matricula_desconhecida"), 1);

    // Nome com cara de fórmula ou comprido demais não entra.
    enviar(&mut ws, json!({"t": "eventos", "lote": [nome_no_app(&sessao, "n1", "=HYPERLINK(\"x\")"),
                                                    nome_no_app(&sessao, "n2", &"a".repeat(200))]}));
    esperar_tipo(&mut ws, "recebido").unwrap();
    enviar(&mut ws, json!({"t": "eventos", "lote": [nome_no_app(&sessao, "n3", "  Bruno   Sena ")]}));
    let resposta = esperar_tipo(&mut ws, "aluno").unwrap();
    assert_eq!((resposta["matricula"].as_str(), resposta["nome"].as_str()), (Some("20239999"), Some("Bruno Sena")));
    let participante = lab.central.maquinas().remove(0).participante.unwrap();
    assert_eq!(participante.nome.as_deref(), Some("Bruno Sena"));
    assert_eq!(participante.nome_origem.as_deref(), Some(atalaia_central::origem::ALUNO));
    assert!(participante.nome_nao_conferido());
    let evento = lab.central.eventos(&sessao).unwrap().into_iter().rev().find(|e| e.tipo == "identificacao").unwrap();
    assert!(evento.descricao.contains("não conferido"), "{}", evento.descricao);

    // Na reconexão, o login manda a identificação de novo: o nome informado continua.
    std::thread::sleep(Duration::from_millis(5100));
    enviar(&mut ws, json!({"t": "identificacao", "matricula": "20239999", "nome": ""}));
    let resposta = esperar_tipo(&mut ws, "aluno").unwrap();
    assert_eq!((resposta["nome"].as_str(), resposta["pedir_nome"].as_bool()), (Some("Bruno Sena"), Some(false)));
}

#[test]
fn nome_da_conta_do_windows_vale_fora_da_lista_e_a_lista_vence() {
    let lab = laboratorio("conta");
    let sessao = lab.sessao();
    let mut fora = lab.agente_no_pc(PC1, "20239999", "DESKTOP-A", Some(1));
    enviar(&mut fora, json!({"t": "identificacao", "matricula": "20239999", "nome": "Carla Dias"}));
    assert_eq!(esperar_tipo(&mut fora, "aluno").unwrap()["nome"], "Carla Dias");
    let mut na_lista = lab.agente_no_pc(PC2, "20231234", "DESKTOP-B", Some(2));
    enviar(&mut na_lista, json!({"t": "identificacao", "matricula": "20231234", "nome": "Outro Nome"}));
    assert_eq!(esperar_tipo(&mut na_lista, "aluno").unwrap()["nome"], "Ana Lima");
    let maquinas = lab.central.maquinas();
    let origem = |id: &str| maquinas.iter().find(|m| m.id == id).unwrap().participante.clone().unwrap().nome_origem;
    assert_eq!(origem(PC1).as_deref(), Some(atalaia_central::origem::WINDOWS));
    assert_eq!(origem(PC2).as_deref(), Some(atalaia_central::origem::LISTA));
    // Quem está na lista não troca o nome pelo app.
    enviar(&mut na_lista, json!({"t": "eventos", "lote": [nome_no_app(&sessao, "troca", "Nome Inventado")]}));
    esperar_tipo(&mut na_lista, "recebido").unwrap();
    let pc2 = lab.central.maquinas().into_iter().find(|m| m.id == PC2).unwrap();
    assert_eq!(pc2.participante.unwrap().nome.as_deref(), Some("Ana Lima"));
}

#[test]
fn resposta_de_outra_maquina_e_ignorada() {
    let lab = Arc::new(laboratorio("resposta"));
    lab.sessao();
    let alvo_id = "alvo-000000000000";
    let mut alvo = lab.agente(alvo_id, "a");
    let mut outra = lab.agente("outra-00000000000", "b");
    // O professor pede a lista de processos ao alvo; a outra máquina tenta responder no lugar.
    let central = lab.clone();
    let pedido = std::thread::spawn(move || central.central.listar_processos(alvo_id));
    let comando = esperar_tipo(&mut alvo, "comando").unwrap();
    enviar(&mut outra, json!({"t": "resposta", "id": comando["id"], "ok": true, "processos": [{"pid": 1, "nome": "falso.exe"}]}));
    std::thread::sleep(Duration::from_millis(300));
    enviar(&mut alvo, json!({"t": "resposta", "id": comando["id"], "ok": true, "processos": [{"pid": 2, "nome": "code.exe"}]}));
    let resposta = pedido.join().unwrap();
    assert_eq!(resposta["processos"][0]["nome"], "code.exe");
}

#[test]
fn conexao_substituida_e_ip_novo_viram_aviso() {
    let lab = laboratorio("substituida");
    let sessao = lab.sessao();
    let mut primeira = lab.agente(ID, "20231234");
    let _segunda = lab.agente(ID, "20231234");
    assert!(ler(&mut primeira).is_none_or(|m| m["t"] != "bemvindo"));
    let limite = Instant::now() + Duration::from_secs(3);
    while lab.eventos(&sessao, "conexao_substituida") == 0 && Instant::now() < limite {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(lab.eventos(&sessao, "conexao_substituida"), 1);
}

#[test]
fn conexoes_ociosas_do_mesmo_ip_sao_limitadas() {
    let lab = laboratorio("ociosas");
    // Abre TCP e fica parado, sem nem começar o TLS.
    let ociosas: Vec<TcpStream> = (0..8).map(|_| TcpStream::connect(("127.0.0.1", lab.central.porta())).unwrap()).collect();
    std::thread::sleep(Duration::from_millis(300));
    assert!(lab.linha().is_err(), "a nona conexão do mesmo endereço passou");
    drop(ociosas);
    std::thread::sleep(Duration::from_millis(300));
    assert!(lab.linha().is_ok(), "as vagas não voltaram");
}

#[test]
fn mensagem_acima_do_limite_derruba_so_quem_mandou() {
    let lab = laboratorio("grande");
    lab.sessao();
    let mut grande = lab.agente(ID, "a");
    let mut vizinha = lab.agente("vizinha-000000000", "b");
    let _ = grande.send(Message::Text("x".repeat(5 * 1024 * 1024)));
    assert!(ler(&mut grande).is_none_or(|m| m["t"] == "sessao"));
    enviar(&mut vizinha, json!({"t": "sinal", "resumo": {"usuario": "b"}}));
    std::thread::sleep(Duration::from_millis(200));
    assert!(lab.central.maquinas().iter().any(|m| m.id == "vizinha-000000000" && m.conectada));
}

#[test]
fn sessoes_inventadas_e_integridade_de_sessao_inexistente() {
    let lab = laboratorio("inventadas");
    lab.sessao();
    let mut ws = lab.agente(ID, "20231234");
    let lote: Vec<Value> = (0..300).map(|i| evento(&format!("{i:032x}"), &format!("i{i}"), agora())).collect();
    enviar(&mut ws, json!({"t": "eventos", "lote": lote}));
    assert_eq!(esperar_tipo(&mut ws, "recebido").unwrap()["ids"].as_array().unwrap().len(), 300);
    assert!(lab.central.verificar_integridade(&"f".repeat(32)).is_err());
    // A lista de avaliações não conta o painel como máquina.
    let resumo = lab.central.sessoes().unwrap().remove(0);
    assert_eq!(resumo.maquinas, 0);
}

#[test]
fn lacre_pega_quem_apaga_o_fim_e_refaz_a_cadeia() {
    let lab = laboratorio("lacre");
    let sessao = lab.sessao();
    let mut ws = lab.agente(ID, "20231234");
    let lote: Vec<Value> = (0..5).map(|i| evento(&sessao, &format!("l{i}"), agora())).collect();
    enviar(&mut ws, json!({"t": "eventos", "lote": lote}));
    esperar_tipo(&mut ws, "recebido").unwrap();
    lab.central.encerrar_sessao().unwrap();
    let antes = lab.central.verificar_integridade(&sessao).unwrap();
    assert!(antes.integro && antes.lacre_confere == Some(true));
    lab.central.parar();
    std::thread::sleep(Duration::from_millis(200));
    // Com o arquivo na mão: tira os gatilhos e apaga os dois últimos eventos. O que sobra
    // continua sendo uma cadeia válida, mas não passa mais pelo hash do lacre.
    let banco = rusqlite::Connection::open(lab.pasta.join("atalaia.db")).unwrap();
    banco
        .execute_batch(&format!(
            "DROP TRIGGER eventos_sem_apagar; DELETE FROM eventos WHERE seq IN \
             (SELECT seq FROM eventos WHERE sessao_id = '{sessao}' ORDER BY seq DESC LIMIT 2)"
        ))
        .unwrap();
    let depois = atalaia_central::banco::Banco::abrir(&lab.pasta.join("atalaia.db")).unwrap().verificar_integridade(&sessao).unwrap();
    assert_eq!((depois.integro, depois.lacre_confere), (false, Some(false)), "{depois:?}");
}
