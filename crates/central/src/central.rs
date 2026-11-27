//! Estado vivo da central: máquinas, sessão em andamento e comandos à espera de resposta.

use crate::banco::{Banco, Evento, Integridade, MaquinaSalva, Participante, ResumoSessao, Sessao};
use crate::certificado::Certificado;
use crate::{agora, conexao, farol, pareamento, politica, ALERTA, AVISO, INFO, LIMITE_SEM_SINAL};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// "Máquina" dos eventos do próprio painel (início de sessão, pausa...).
pub const MAQUINA_PAINEL: &str = "painel";

// Limites contra agente adulterado (os mesmos do painel Python; ver docs/arquitetura.md).
/// Eventos por segundo e rajada por máquina. O excedente não é confirmado: o agente honesto
/// reenvia depois; o que inunda fica no teto.
const EVENTOS_POR_SEGUNDO: f64 = 50.0;
const RAJADA_EVENTOS: f64 = 500.0;
/// No máximo um aviso de excesso por minuto.
const INTERVALO_AVISO_EXCESSO: Duration = Duration::from_secs(60);
/// Segundos entre duas identificações aceitas da mesma máquina.
pub(crate) const INTERVALO_IDENTIFICACAO: Duration = Duration::from_secs(5);
/// Hora de um evento aceita além do fim da sessão.
const TOLERANCIA_FIM: f64 = 120.0;
/// Até quando, depois do fim, aceitar a entrega atrasada (agente que ficou sem rede).
const PRAZO_ENTREGA_POS_FIM: f64 = 30.0 * 60.0;
/// Tamanho máximo de uma captura (JPEG).
const LIMITE_CAPTURA: usize = 8 * 1024 * 1024;

/// Balde de fichas: `taxa` por segundo, até `rajada` guardadas.
pub(crate) struct Balde {
    fichas: f64,
    ultimo: Instant,
}

impl Balde {
    fn novo() -> Balde {
        Balde { fichas: RAJADA_EVENTOS, ultimo: Instant::now() }
    }

    fn tirar(&mut self) -> bool {
        let agora = Instant::now();
        self.fichas = (self.fichas + agora.duration_since(self.ultimo).as_secs_f64() * EVENTOS_POR_SEGUNDO).min(RAJADA_EVENTOS);
        self.ultimo = agora;
        if self.fichas >= 1.0 {
            self.fichas -= 1.0;
            true
        } else {
            false
        }
    }
}

/// Id de sessão gerado pela central: 32 caracteres hexadecimais.
fn formato_sessao(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

type R<T> = Result<T, String>;

pub struct Configuracao {
    pub pasta: PathBuf,
    pub porta_agentes: u16,
    /// `None` desliga a descoberta por UDP.
    pub porta_descoberta: Option<u16>,
    /// Laboratório desta mesa (o prefixo, como `LAB03`). Com ele, só entram os agentes instalados
    /// neste laboratório. `None` aceita qualquer um (desenvolvimento e versões anteriores).
    pub laboratorio: Option<String>,
}

impl Default for Configuracao {
    fn default() -> Self {
        Configuracao {
            pasta: crate::pasta_padrao(),
            porta_agentes: crate::PORTA_AGENTES,
            porta_descoberta: Some(crate::PORTA_DESCOBERTA),
            laboratorio: crate::laboratorio_da_mesa(),
        }
    }
}

/// As três situações do edital.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Situacao {
    Normal,
    Alerta,
    Desconectada,
}

/// Retrato de uma máquina para o painel.
#[derive(Clone, Debug)]
pub struct MaquinaPublica {
    pub id: String,
    pub hostname: String,
    pub so: String,
    pub versao: String,
    pub apelido: Option<String>,
    pub ip: Option<String>,
    /// Laboratório e número do PC (da instalação ou posto pelo professor).
    pub local: Option<(String, u32)>,
    pub conectada: bool,
    pub situacao: Situacao,
    pub caiu_em: Option<f64>,
    /// Último `sinal.resumo` do agente (`usuario`, `em_sessao`, `fila`...).
    pub resumo: Value,
    /// Janela em primeiro plano (`programa`, `titulo`), quando o agente manda.
    pub janela: Option<(String, String)>,
    /// O que este agente sabe fazer (`ola.recursos`).
    pub recursos: Vec<String>,
    pub alertas_pendentes: u32,
    pub alertas: u32,
    pub avisos: u32,
    pub ultimo_evento: Option<Evento>,
    pub participante: Option<Participante>,
}

#[derive(Clone, Debug)]
#[allow(clippy::large_enum_variant)] // poucas por segundo; caixa não compensa
pub enum Novidade {
    Maquina(MaquinaPublica),
    Evento(Evento),
    /// A sessão começou, mudou (pausa, tempo, regras) ou acabou (`None`).
    Sessao(Option<Sessao>),
    Esquecida(String),
}

pub struct NovaSessao {
    pub nome: String,
    pub turma: String,
    pub professor: String,
    pub duracao_min: u32,
    pub politica: Value,
    /// Matrícula → nome. Confere a identificação dos alunos; não vai para as máquinas.
    pub lista: BTreeMap<String, String>,
}

pub(crate) struct Maquina {
    pub salva: MaquinaSalva,
    pub ip: Option<String>,
    /// Fila de saída da conexão atual. `None` = sem linha com o agente.
    pub saida: Option<Sender<Value>>,
    /// Número da conexão atual; uma conexão antiga que vê outro número se encerra.
    pub conexao: u64,
    pub conectada: bool,
    pub ultimo_sinal: Instant,
    pub caiu_em: Option<f64>,
    pub despedida: Option<String>,
    pub resumo: Value,
    pub recursos: Vec<String>,
    pub alertas_pendentes: u32,
    pub alertas: u32,
    pub avisos: u32,
    pub ultimo_evento: Option<Evento>,
    pub balde: Balde,
    pub ultimo_aviso_excesso: Option<Instant>,
    pub ultima_identificacao: Option<Instant>,
}

impl Maquina {
    pub fn nova(salva: MaquinaSalva) -> Maquina {
        Maquina {
            salva,
            ip: None,
            saida: None,
            conexao: 0,
            conectada: false,
            ultimo_sinal: Instant::now(),
            caiu_em: None,
            despedida: None,
            resumo: json!({}),
            recursos: Vec::new(),
            alertas_pendentes: 0,
            alertas: 0,
            avisos: 0,
            ultimo_evento: None,
            balde: Balde::novo(),
            ultimo_aviso_excesso: None,
            ultima_identificacao: None,
        }
    }

    fn zerar_contagem(&mut self) {
        self.alertas_pendentes = 0;
        self.alertas = 0;
        self.avisos = 0;
        self.ultimo_evento = None;
    }
}

pub(crate) struct Nucleo {
    pub banco: Banco,
    pub maquinas: HashMap<String, Maquina>,
    pub sessao: Option<Sessao>,
    /// Comandos à espera de resposta: id → (máquina que deve responder, quem espera).
    pub pendentes: HashMap<String, (String, Sender<Value>)>,
    janelas: HashMap<String, Option<(f64, Option<f64>)>>,
    pub proxima_conexao: u64,
    avisar: Sender<Novidade>,
}

impl Nucleo {
    fn emitir(&self, novidade: Novidade) {
        let _ = self.avisar.send(novidade);
    }

    pub fn publica(&self, maquina: &Maquina) -> MaquinaPublica {
        let participante = self
            .sessao
            .as_ref()
            .and_then(|s| self.banco.participante(&s.id, &maquina.salva.id).ok().flatten());
        let janela = maquina.resumo.get("janela").and_then(|j| {
            Some((j.get("programa")?.as_str()?.to_string(), j.get("titulo")?.as_str()?.to_string()))
        });
        MaquinaPublica {
            id: maquina.salva.id.clone(),
            hostname: maquina.salva.hostname.clone(),
            so: maquina.salva.so.clone(),
            versao: maquina.salva.versao.clone(),
            apelido: maquina.salva.apelido.clone(),
            ip: maquina.ip.clone(),
            local: maquina.salva.local.clone(),
            conectada: maquina.conectada,
            situacao: if !maquina.conectada {
                Situacao::Desconectada
            } else if maquina.alertas_pendentes > 0 {
                Situacao::Alerta
            } else {
                Situacao::Normal
            },
            caiu_em: maquina.caiu_em,
            resumo: maquina.resumo.clone(),
            janela,
            recursos: maquina.recursos.clone(),
            alertas_pendentes: maquina.alertas_pendentes,
            alertas: maquina.alertas,
            avisos: maquina.avisos,
            ultimo_evento: maquina.ultimo_evento.clone(),
            participante,
        }
    }

    pub fn emitir_maquina(&self, id: &str) {
        if let Some(maquina) = self.maquinas.get(id) {
            self.emitir(Novidade::Maquina(self.publica(maquina)));
        }
    }

    fn emitir_sessao(&self) {
        self.emitir(Novidade::Sessao(self.sessao.clone()));
    }

    fn contabilizar(&mut self, evento: &Evento) {
        let Some(maquina) = self.maquinas.get_mut(&evento.maquina_id) else { return };
        match evento.gravidade.as_str() {
            ALERTA => {
                maquina.alertas += 1;
                if evento.visto.is_none() {
                    maquina.alertas_pendentes += 1;
                }
            }
            AVISO => maquina.avisos += 1,
            _ => {}
        }
        maquina.ultimo_evento = Some(evento.clone());
    }

    /// Refaz os contadores a partir do registro (ao reabrir com uma sessão em andamento).
    fn recontar(&mut self) {
        for maquina in self.maquinas.values_mut() {
            maquina.zerar_contagem();
        }
        let Some(sessao) = &self.sessao else { return };
        for evento in self.banco.eventos(&sessao.id, None).unwrap_or_default() {
            self.contabilizar(&evento);
        }
    }

    /// Evento gerado pela própria central. Fora de sessão, nada é gravado.
    pub fn registrar(&mut self, maquina_id: &str, tipo: &str, gravidade: &str, descricao: &str,
                     detalhes: Value) -> Option<Evento> {
        let sessao_id = self.sessao.as_ref()?.id.clone();
        let evento = json!({"id": pareamento::aleatorio_hex(16), "sessao_id": sessao_id, "ts": agora(),
                            "tipo": tipo, "gravidade": gravidade, "descricao": descricao, "detalhes": detalhes});
        self.gravar(&evento, maquina_id)
    }

    fn gravar(&mut self, evento: &Value, maquina_id: &str) -> Option<Evento> {
        let gravado = self.banco.gravar_evento(evento, maquina_id).ok().flatten()?;
        if self.sessao.as_ref().is_some_and(|s| s.id == gravado.sessao_id) {
            self.contabilizar(&gravado);
            self.emitir(Novidade::Evento(gravado.clone()));
            self.emitir_maquina(maquina_id);
        }
        Some(gravado)
    }

    /// (início, fim) da sessão do evento; `None` se a sessão é desconhecida. Só as sessões
    /// encerradas de verdade ficam na memória: ids inventados não ocupam espaço, e os que nem
    /// têm o formato certo nem vão ao banco.
    fn janela(&mut self, sessao_id: &str) -> Option<(f64, Option<f64>)> {
        if let Some(sessao) = self.sessao.as_ref().filter(|s| s.id == sessao_id) {
            return Some((sessao.inicio, None));
        }
        if let Some(janela) = self.janelas.get(sessao_id) {
            return *janela;
        }
        if !formato_sessao(sessao_id) {
            return None;
        }
        let sessao = self.banco.sessao(sessao_id).ok().flatten().filter(|s| s.fim.is_some())?;
        let janela = Some((sessao.inicio, sessao.fim));
        self.janelas.insert(sessao_id.to_string(), janela);
        janela
    }

    /// Grava o lote vindo de um agente e devolve os ids a confirmar. Só vale o que aconteceu
    /// dentro da avaliação; o resto é confirmado (para sair da fila do agente) e descartado.
    ///
    /// Acima da taxa da máquina, o evento não é confirmado (volta depois). Depois do fim da
    /// sessão, só vale a entrega atrasada de quem participou, dentro do prazo, e fica marcada.
    pub fn receber_eventos(&mut self, maquina_id: &str, lote: &[Value]) -> Vec<String> {
        let mut confirmados = Vec::new();
        let mut excesso = 0;
        for evento in lote.iter().take(500) {
            let Some(maquina) = self.maquinas.get_mut(maquina_id) else { break };
            if !maquina.balde.tirar() {
                excesso += 1;
                continue;
            }
            // Confirma mesmo o que descartar, para sair da fila do agente.
            let Some(id) = evento["id"].as_str().filter(|id| (1..=64).contains(&id.len())) else { continue };
            confirmados.push(id.to_string());
            let valido = [INFO, AVISO, ALERTA].contains(&evento["gravidade"].as_str().unwrap_or(""))
                && evento["tipo"].is_string()
                && evento["descricao"].is_string()
                && (evento["detalhes"].is_object() || evento["detalhes"].is_null());
            let ts = evento["ts"].as_f64().filter(|t| t.is_finite());
            let sessao_id = evento["sessao_id"].as_str().unwrap_or("");
            let (true, Some(ts), Some((inicio, fim))) = (valido, ts, self.janela(sessao_id)) else { continue };
            if ts < inicio - 5.0 || fim.is_some_and(|fim| ts > fim + TOLERANCIA_FIM) {
                continue;    // só vale o que aconteceu dentro da avaliação (privacidade)
            }
            let mut evento = evento.clone();
            if let Some(fim) = fim {
                // Sem isto, quem conhece o id da prova de ontem escreveria nela hoje.
                if agora() > fim + PRAZO_ENTREGA_POS_FIM || !self.banco.participou(sessao_id, maquina_id) {
                    continue;
                }
                if !evento["detalhes"].is_object() {
                    evento["detalhes"] = json!({});
                }
                evento["detalhes"]["chegou_apos_fim"] = json!(true);
            }
            evento["ts"] = json!(ts.min(agora() + 5.0));    // relógio adiantado não vai para o futuro
            self.gravar(&evento, maquina_id);
            // Conta do Windows que não é a do estudante (genérica do laboratório): a matrícula
            // vem digitada no app do aluno e vale como identificação.
            if fim.is_none() && evento["tipo"] == "matricula_informada" {
                // O agente já espaça a ação do aluno (uma a cada 2 s) e o balde limita a máquina.
                let matricula = evento["detalhes"]["matricula"].as_str().unwrap_or("").to_string();
                if parece_matricula(&matricula) {
                    if let Some(resposta) = self.identificar(maquina_id, &matricula, "") {
                        self.enviar(maquina_id, resposta);
                    }
                }
            }
        }
        let avisar = excesso > 0
            && self.maquinas.get_mut(maquina_id).is_some_and(|m| {
                let pode = m.ultimo_aviso_excesso.is_none_or(|t| t.elapsed() >= INTERVALO_AVISO_EXCESSO);
                if pode {
                    m.ultimo_aviso_excesso = Some(Instant::now());
                }
                pode
            });
        if avisar {
            self.registrar(maquina_id, "excesso_eventos", AVISO,
                           &format!("Excesso de eventos: a máquina mandou mais de {EVENTOS_POR_SEGUNDO:.0} por segundo; \
                                     o excedente ficou para depois"), json!({"excedente": excesso}));
        }
        confirmados
    }

    /// Confere a matrícula com a lista da turma; devolve o nome a usar.
    pub fn conferir_matricula(&mut self, maquina_id: &str, matricula: &str, nome: &str) -> String {
        let Some(sessao) = self.sessao.clone() else { return nome.to_string() };
        let mut nome = nome.to_string();
        if !sessao.lista.is_empty() {
            match sessao.lista.get(matricula) {
                Some(da_lista) => nome = da_lista.clone(),
                None => {
                    let quem = if matricula.is_empty() { "(vazia)" } else { matricula };
                    self.registrar(maquina_id, "matricula_desconhecida", AVISO,
                                   &format!("Matrícula {quem} não consta na lista da turma"), json!({}));
                }
            }
        }
        if !matricula.is_empty() {
            let participantes = self.banco.participantes(&sessao.id).unwrap_or_default();
            for (outra, participante) in participantes {
                if outra != maquina_id && participante.matricula.as_deref() == Some(matricula) {
                    let onde = self.maquinas.get(&outra).map(|m| m.salva.hostname.clone()).unwrap_or(outra);
                    self.registrar(maquina_id, "matricula_repetida", AVISO,
                                   &format!("Matrícula {matricula} já foi informada em outra máquina ({onde})"),
                                   json!({}));
                }
            }
        }
        nome
    }

    /// Estudante identificado na máquina (pelo login do Windows ou pela matrícula digitada no
    /// app do aluno): confere com a lista, grava, registra e devolve a resposta `aluno`.
    pub fn identificar(&mut self, maquina_id: &str, matricula: &str, nome: &str) -> Option<Value> {
        let sessao_id = self.sessao.as_ref()?.id.clone();
        let matricula: String = matricula.trim().chars().take(30).collect();
        let nome: String = nome.trim().chars().take(120).collect();
        let nome = self.conferir_matricula(maquina_id, &matricula, &nome);
        let _ = self.banco.identificar(&sessao_id, maquina_id, Some(&matricula), Some(&nome), None);
        let mostrar = |t: &str| if t.is_empty() { "—".to_string() } else { t.to_string() };
        self.registrar(maquina_id, "identificacao", INFO,
                       &format!("Estudante identificou-se: {} (matrícula {})", mostrar(&nome), mostrar(&matricula)),
                       json!({}));
        self.emitir_maquina(maquina_id);
        Some(json!({"t": "aluno", "matricula": matricula, "nome": nome}))
    }

    pub fn marcar_desconectada(&mut self, id: &str, descricao: &str) {
        let Some(maquina) = self.maquinas.get_mut(id) else { return };
        if !maquina.conectada {
            return;
        }
        maquina.conectada = false;
        maquina.saida = None;
        maquina.conexao = 0;
        maquina.caiu_em = Some(agora());
        self.registrar(id, "desconectada", ALERTA, descricao, json!({}));
        self.emitir_maquina(id);
    }

    pub fn enviar(&self, id: &str, mensagem: Value) -> bool {
        self.maquinas.get(id).and_then(|m| m.saida.as_ref()).is_some_and(|saida| saida.send(mensagem).is_ok())
    }

    fn enviar_sessao_a_todos(&self) {
        let Some(sessao) = &self.sessao else { return };
        let mensagem = json!({"t": "sessao", "estado": "iniciada", "sessao": sessao.para_agente()});
        for id in self.maquinas.keys() {
            self.enviar(id, mensagem.clone());
        }
    }

    /// Grava as mudanças da sessão, avisa os agentes e o painel.
    fn sessao_mudou(&mut self) -> R<()> {
        if let Some(sessao) = &self.sessao {
            self.banco.atualizar_sessao(sessao)?;
        }
        self.enviar_sessao_a_todos();
        self.emitir_sessao();
        Ok(())
    }

    fn encerrar_sessao(&mut self, automatico: bool) -> R<Option<Sessao>> {
        if self.sessao.is_none() {
            return Ok(None);
        }
        self.registrar(MAQUINA_PAINEL, "sessao_encerrada", INFO,
                       if automatico { "Sessão encerrada automaticamente (prazo máximo atingido)" }
                       else { "Sessão encerrada pelo professor" }, json!({}));
        let mut encerrada = self.sessao.take().expect("conferido acima");
        encerrada.fim = Some(self.banco.encerrar_sessao(&encerrada.id)?);
        encerrada.pausada_em = None;
        self.janelas.insert(encerrada.id.clone(), Some((encerrada.inicio, encerrada.fim)));
        let mensagem = json!({"t": "sessao", "estado": "encerrada", "id": encerrada.id});
        let ids: Vec<String> = self.maquinas.keys().cloned().collect();
        for id in &ids {
            self.enviar(id, mensagem.clone());
            if let Some(maquina) = self.maquinas.get_mut(id) {
                maquina.zerar_contagem();
            }
            self.emitir_maquina(id);
        }
        self.emitir_sessao();
        Ok(Some(encerrada))
    }
}

pub(crate) struct Interno {
    pub nucleo: Mutex<Nucleo>,
    /// Conexões que ainda não mandaram o `ola`, por endereço (antes do pareamento, qualquer um
    /// da rede chega até aqui).
    pub pendentes_ip: Mutex<HashMap<std::net::IpAddr, usize>>,
    pub token: String,
    pub parar: Arc<AtomicBool>,
    pub tls: Arc<rustls::ServerConfig>,
    /// Só agentes deste laboratório entram (ver [`Configuracao::laboratorio`]).
    pub laboratorio: Option<String>,
}

impl Interno {
    pub fn nucleo(&self) -> MutexGuard<'_, Nucleo> {
        self.nucleo.lock().unwrap_or_else(|envenenado| envenenado.into_inner())
    }
}

pub struct Central {
    interno: Arc<Interno>,
    novidades: Mutex<Receiver<Novidade>>,
    pasta: PathBuf,
    impressao: String,
    porta: u16,
    farol: Result<(), String>,
}

/// Matrícula do SUAP (só dígitos), não uma conta genérica do laboratório.
pub fn parece_matricula(texto: &str) -> bool {
    (4..=20).contains(&texto.len()) && texto.bytes().all(|b| b.is_ascii_digit())
}

/// Código de pareamento da central guardada em `pasta`, sem ligá-la (cria o banco e o
/// certificado na primeira vez, como `Central::iniciar`).
pub fn codigo_da_pasta(pasta: &std::path::Path) -> R<String> {
    std::fs::create_dir_all(pasta).map_err(|e| format!("pasta {}: {e}", pasta.display()))?;
    let token = Banco::abrir(&pasta.join("atalaia.db"))?.token()?;
    let certificado = Certificado::garantir(pasta)?;
    Ok(pareamento::montar_codigo(&token, &certificado.impressao_digital(), crate::PORTA_AGENTES))
}

/// Endereço deste computador na rede (o da placa que sai para a rede local).
pub fn endereco_local() -> Option<String> {
    let soquete = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    soquete.connect(("10.255.255.255", 1)).ok()?;   // não envia nada: só escolhe a placa de saída
    soquete.local_addr().ok().map(|a| a.ip().to_string()).filter(|ip| ip != "0.0.0.0")
}

impl Central {
    /// Abre o banco, garante o certificado e liga a escuta dos agentes, o farol e a vigia.
    pub fn iniciar(cfg: Configuracao) -> R<Central> {
        std::fs::create_dir_all(&cfg.pasta).map_err(|e| format!("pasta {}: {e}", cfg.pasta.display()))?;
        let banco = Banco::abrir(&cfg.pasta.join("atalaia.db"))?;
        let token = banco.token()?;
        let certificado = Certificado::garantir(&cfg.pasta)?;
        let escuta = TcpListener::bind(("0.0.0.0", cfg.porta_agentes))
            .map_err(|e| format!("não consegui escutar os agentes na porta {}: {e}", cfg.porta_agentes))?;
        let porta = escuta.local_addr().map(|a| a.port()).unwrap_or(cfg.porta_agentes);

        let (avisar, novidades) = mpsc::channel();
        let maquinas = banco.maquinas()?.into_iter().map(|m| (m.id.clone(), Maquina::nova(m))).collect();
        let sessao = banco.sessao_ativa()?;
        let mut nucleo = Nucleo {
            banco,
            maquinas,
            sessao,
            pendentes: HashMap::new(),
            janelas: HashMap::new(),
            proxima_conexao: 1,
            avisar,
        };
        nucleo.recontar();

        let interno = Arc::new(Interno {
            nucleo: Mutex::new(nucleo),
            pendentes_ip: Mutex::new(HashMap::new()),
            token: token.clone(),
            parar: Arc::new(AtomicBool::new(false)),
            tls: certificado.configuracao_tls()?,
            laboratorio: cfg.laboratorio.clone().map(|l| l.trim().to_uppercase()).filter(|l| !l.is_empty()),
        });
        let _ = escuta.set_nonblocking(true);
        let para_escuta = interno.clone();
        std::thread::Builder::new()
            .name("atalaia-escuta".into())
            .spawn(move || escutar(para_escuta, escuta))
            .map_err(|e| format!("escuta: {e}"))?;
        let para_vigia = interno.clone();
        std::thread::Builder::new()
            .name("atalaia-vigia".into())
            .spawn(move || vigiar(para_vigia))
            .map_err(|e| format!("vigia: {e}"))?;
        let farol = match cfg.porta_descoberta {
            Some(porta_udp) => farol::ligar(token, porta, porta_udp, interno.parar.clone()),
            None => Err("descoberta desligada".into()),
        };
        // Um cadeado de cada vez: dois `nucleo()` na mesma expressão travariam a central.
        let (cadastradas, sessao_ativa) = {
            let nucleo = interno.nucleo();
            (nucleo.maquinas.len(), nucleo.sessao.as_ref().map(|s| s.id.clone()).unwrap_or_else(|| "nenhuma".into()))
        };
        crate::depurar(|| format!(
            "central ligada · pasta {} · agentes na porta TCP {porta} · descoberta {} · laboratório {} · {} máquina(s) cadastrada(s) · sessão {}",
            cfg.pasta.display(),
            match (&farol, cfg.porta_descoberta) { (Ok(()), Some(p)) => format!("na porta UDP {p}"), (Err(e), _) => format!("DESLIGADA ({e})"), _ => "?".into() },
            cfg.laboratorio.as_deref().unwrap_or("qualquer um"),
            cadastradas,
            sessao_ativa,
        ));
        Ok(Central {
            interno,
            novidades: Mutex::new(novidades),
            pasta: cfg.pasta,
            impressao: certificado.impressao_digital(),
            porta,
            farol,
        })
    }

    fn nucleo(&self) -> MutexGuard<'_, Nucleo> {
        self.interno.nucleo()
    }

    // ------------------------------------------------------------------ informações
    /// Código que o técnico informa na instalação de cada agente.
    pub fn codigo_pareamento(&self) -> String {
        pareamento::montar_codigo(&self.interno.token, &self.impressao, self.porta)
    }

    pub fn porta(&self) -> u16 {
        self.porta
    }

    /// `Err` com o motivo se a descoberta por UDP não ligou.
    pub fn farol(&self) -> Result<(), String> {
        self.farol.clone()
    }

    /// Endereço deste computador na rede, para mostrar junto do código.
    pub fn endereco_local(&self) -> Option<String> {
        endereco_local()
    }

    /// Mudanças desde a última chamada, na ordem em que aconteceram.
    pub fn novidades(&self) -> Vec<Novidade> {
        self.novidades.lock().map(|r| r.try_iter().collect()).unwrap_or_default()
    }

    pub fn maquinas(&self) -> Vec<MaquinaPublica> {
        let nucleo = self.nucleo();
        let mut lista: Vec<MaquinaPublica> = nucleo.maquinas.values().map(|m| nucleo.publica(m)).collect();
        lista.sort_by(|a, b| a.local.cmp(&b.local).then_with(|| a.hostname.cmp(&b.hostname)));
        lista
    }

    pub fn sessao(&self) -> Option<Sessao> {
        self.nucleo().sessao.clone()
    }

    pub fn politica(&self) -> Value {
        let nucleo = self.nucleo();
        nucleo.sessao.as_ref().map(|s| s.politica.clone()).unwrap_or_else(|| nucleo.banco.politica())
    }

    // ------------------------------------------------------------------ sessão
    pub fn iniciar_sessao(&self, nova: NovaSessao) -> R<Sessao> {
        crate::depurar(|| format!("iniciar avaliação: {} · {} ({} na lista, {} min) · política {}", nova.turma, nova.nome, nova.lista.len(), nova.duracao_min, nova.politica));
        let mut nucleo = self.nucleo();
        if nucleo.sessao.is_some() {
            return Err("já existe uma avaliação em andamento".into());
        }
        let politica = politica::normalizar(&nova.politica);
        let sessao = nucleo.banco.criar_sessao(&nova.nome, &nova.turma, &nova.professor, nova.duracao_min,
                                               politica, nova.lista)?;
        nucleo.sessao = Some(sessao.clone());
        let ids: Vec<String> = nucleo.maquinas.keys().cloned().collect();
        for id in &ids {
            let maquina = nucleo.maquinas.get_mut(id).expect("id da lista");
            maquina.zerar_contagem();
            let usuario = maquina.resumo["usuario"].as_str().filter(|u| !u.is_empty()).map(str::to_string);
            if let (true, Some(usuario)) = (maquina.conectada, usuario) {
                nucleo.banco.identificar(&sessao.id, id, None, None, Some(&usuario))?;
            }
        }
        let conectadas = nucleo.maquinas.values().filter(|m| m.conectada).count();
        nucleo.registrar(MAQUINA_PAINEL, "sessao_iniciada", INFO,
                         &format!("Sessão iniciada: {} ({conectadas} máquina(s) conectada(s))", sessao.nome), json!({}));
        nucleo.enviar_sessao_a_todos();
        for id in &ids {
            nucleo.emitir_maquina(id);
        }
        nucleo.emitir_sessao();
        Ok(sessao)
    }

    /// Congela o cronômetro e cobre as telas; os detectores seguem ligados.
    pub fn pausar(&self) -> R<()> {
        crate::depurar(|| "avaliação pausada".into());
        let mut nucleo = self.nucleo();
        let Some(sessao) = nucleo.sessao.as_mut() else { return Err("não há avaliação em andamento".into()) };
        if sessao.pausada_em.is_some() {
            return Ok(());
        }
        sessao.pausada_em = Some(agora());
        nucleo.registrar(MAQUINA_PAINEL, "sessao_pausada", INFO, "Avaliação pausada pelo professor", json!({}));
        nucleo.sessao_mudou()
    }

    /// Libera as telas e empurra o prazo máximo pelo tempo que ficou pausada.
    pub fn retomar(&self) -> R<()> {
        crate::depurar(|| "avaliação retomada".into());
        let mut nucleo = self.nucleo();
        let Some(sessao) = nucleo.sessao.as_mut() else { return Err("não há avaliação em andamento".into()) };
        let Some(desde) = sessao.pausada_em.take() else { return Ok(()) };
        let pausa = (agora() - desde).max(0.0);
        sessao.limite += pausa;
        sessao.pausas_seg += pausa;
        nucleo.registrar(MAQUINA_PAINEL, "sessao_retomada", INFO,
                         &format!("Avaliação retomada após {} de pausa", duracao(pausa)), json!({"segundos": pausa}));
        nucleo.sessao_mudou()
    }

    pub fn mais_tempo(&self, minutos: u32) -> R<()> {
        let mut nucleo = self.nucleo();
        let Some(sessao) = nucleo.sessao.as_mut() else { return Err("não há avaliação em andamento".into()) };
        sessao.duracao_min += minutos;
        sessao.limite += minutos as f64 * 60.0;
        nucleo.registrar(MAQUINA_PAINEL, "tempo_adicionado", INFO, &format!("Mais {minutos} min de avaliação"),
                         json!({"minutos": minutos}));
        nucleo.sessao_mudou()
    }

    pub fn encerrar_sessao(&self) -> R<Option<Sessao>> {
        crate::depurar(|| "encerrar avaliação".into());
        self.nucleo().encerrar_sessao(false)
    }

    /// Troca as regras (da sessão em andamento ou das próximas) e devolve a versão normalizada.
    pub fn atualizar_politica(&self, nova: &Value) -> R<Value> {
        let politica = politica::normalizar(nova);
        let mut nucleo = self.nucleo();
        match nucleo.sessao.as_mut() {
            Some(sessao) => {
                sessao.politica = politica.clone();
                nucleo.registrar(MAQUINA_PAINEL, "politica_alterada", INFO, "Regras da sessão alteradas pelo professor",
                                 json!({}));
                nucleo.sessao_mudou()?;
            }
            None => nucleo.banco.salvar_config("politica", &politica)?,
        }
        Ok(politica)
    }

    // ------------------------------------------------------------------ comandos
    /// Pede algo ao agente e espera a resposta (bloqueia: chame fora da thread da interface).
    pub fn comando(&self, maquina_id: &str, acao: &str, extra: Value, espera: Duration) -> Value {
        let (resposta_tx, resposta_rx) = mpsc::channel();
        let comando_id = pareamento::aleatorio_hex(8);
        {
            let mut nucleo = self.nucleo();
            if nucleo.sessao.is_none() {
                return json!({"ok": false, "erro": "só durante uma avaliação"});
            }
            let Some(maquina) = nucleo.maquinas.get(maquina_id).filter(|m| m.conectada) else {
                return json!({"ok": false, "erro": "máquina desconectada"});
            };
            if acao != "processos" && !maquina.recursos.iter().any(|r| r == recurso_de(acao)) {
                return json!({"ok": false, "erro": "o agente desta máquina ainda não faz isso"});
            }
            let mut pedido = json!({"t": "comando", "id": comando_id, "acao": acao});
            for (chave, valor) in extra.as_object().into_iter().flatten() {
                pedido[chave] = valor.clone();
            }
            nucleo.pendentes.insert(comando_id.clone(), (maquina_id.to_string(), resposta_tx));
            if !nucleo.enviar(maquina_id, pedido) {
                nucleo.pendentes.remove(&comando_id);
                return json!({"ok": false, "erro": "falha ao enviar o comando"});
            }
        }
        let resposta = match resposta_rx.recv_timeout(espera) {
            Ok(resposta) => resposta,
            Err(_) => {
                self.nucleo().pendentes.remove(&comando_id);
                json!({"ok": false, "erro": "o agente não respondeu a tempo"})
            }
        };
        crate::depurar(|| format!("comando {acao} para {maquina_id}: ok={} {}", resposta["ok"], resposta["erro"].as_str().unwrap_or("")));
        resposta
    }

    /// Manda o comando a várias máquinas sem esperar resposta (mensagem, bloqueio de tela).
    fn avisar_maquinas(&self, alvos: &[String], acao: &str, extra: Value) -> usize {
        let nucleo = self.nucleo();
        if nucleo.sessao.is_none() {
            return 0;
        }
        let mut enviados = 0;
        for id in alvos {
            let Some(maquina) = nucleo.maquinas.get(id).filter(|m| m.conectada) else { continue };
            if !maquina.recursos.iter().any(|r| r == recurso_de(acao)) {
                continue;
            }
            let mut pedido = json!({"t": "comando", "id": pareamento::aleatorio_hex(8), "acao": acao});
            for (chave, valor) in extra.as_object().into_iter().flatten() {
                pedido[chave] = valor.clone();
            }
            if nucleo.enviar(id, pedido) {
                enviados += 1;
            }
        }
        enviados
    }

    /// Captura sob demanda. Grava a imagem na pasta da sessão e devolve o caminho.
    pub fn capturar_tela(&self, maquina_id: &str) -> R<PathBuf> {
        let permitida = self.nucleo().sessao.as_ref().map(|s| s.politica["permitir_captura"] != false);
        if permitida == Some(false) {
            return Err("captura desativada nas regras desta avaliação".into());
        }
        let resposta = self.comando(maquina_id, "captura", json!({"largura_max": 1600}), Duration::from_secs(15));
        let mut nucleo = self.nucleo();
        let Some(sessao_id) = nucleo.sessao.as_ref().map(|s| s.id.clone()) else { return Err("a avaliação acabou".into()) };
        let imagem = resposta["imagem"]
            .as_str()
            .filter(|b| resposta["ok"] == true && b.len() <= LIMITE_CAPTURA * 4 / 3 + 4)
            .and_then(|b| {
                use base64::Engine;
                base64::engine::general_purpose::STANDARD.decode(b).ok()
            })
            .filter(|i| i.starts_with(&[0xff, 0xd8, 0xff]) && i.len() <= LIMITE_CAPTURA);
        let Some(imagem) = imagem else {
            let motivo = resposta["erro"].as_str().map(|e| e.chars().take(200).collect())
                .unwrap_or_else(|| "resposta sem imagem JPEG válida".to_string());
            nucleo.registrar(maquina_id, "captura_tela", INFO,
                             &format!("Captura de tela pedida pelo professor falhou: {motivo}"), json!({}));
            return Err(motivo);
        };
        let pasta = self.pasta.join("capturas").join(&sessao_id);
        std::fs::create_dir_all(&pasta).map_err(|e| format!("pasta das capturas: {e}"))?;
        // Nunca o id vindo do agente no nome do arquivo.
        let arquivo = pasta.join(format!("{}.jpg", pareamento::aleatorio_hex(16)));
        std::fs::write(&arquivo, imagem).map_err(|e| format!("gravar a captura: {e}"))?;
        let captura = nucleo.banco.gravar_captura(&sessao_id, maquina_id, &arquivo.to_string_lossy())?;
        nucleo.registrar(maquina_id, "captura_tela", INFO, "Captura de tela feita a pedido do professor",
                         json!({"captura": captura}));
        Ok(arquivo)
    }

    pub fn listar_processos(&self, maquina_id: &str) -> Value {
        let resposta = self.comando(maquina_id, "processos", json!({}), Duration::from_secs(12));
        if resposta["ok"] == true {
            self.nucleo().registrar(maquina_id, "processos_consultados", INFO,
                                    "Lista de programas abertos consultada pelo professor", json!({}));
        }
        resposta
    }

    pub fn encerrar_processo(&self, maquina_id: &str, pid: u32) -> Value {
        self.comando(maquina_id, "encerrar", json!({"pid": pid}), Duration::from_secs(12))
    }

    pub fn abas(&self, maquina_id: &str) -> Value {
        self.comando(maquina_id, "abas", json!({}), Duration::from_secs(12))
    }

    pub fn fechar_aba(&self, maquina_id: &str, pid: u32, titulo: &str) -> Value {
        self.comando(maquina_id, "fechar_aba", json!({"pid": pid, "titulo": titulo}), Duration::from_secs(12))
    }

    /// Mensagem do professor na tela dos alunos. Devolve quantas máquinas receberam.
    pub fn enviar_mensagem(&self, alvos: &[String], texto: &str, de: &str) -> usize {
        let enviados = self.avisar_maquinas(alvos, "mensagem", json!({"texto": texto, "de": de}));
        if enviados > 0 {
            self.nucleo().registrar(MAQUINA_PAINEL, "mensagem_enviada", INFO,
                                    &format!("Mensagem para {enviados} máquina(s): {texto}"), json!({"texto": texto}));
        }
        enviados
    }

    pub fn bloquear_telas(&self, alvos: &[String], bloquear: bool, texto: &str) -> usize {
        let enviados = self.avisar_maquinas(alvos, "bloquear_tela", json!({"bloquear": bloquear, "texto": texto}));
        if enviados > 0 {
            let descricao = if bloquear { "Telas bloqueadas" } else { "Telas liberadas" };
            self.nucleo().registrar(MAQUINA_PAINEL, if bloquear { "telas_bloqueadas" } else { "telas_liberadas" },
                                    INFO, &format!("{descricao} em {enviados} máquina(s)"), json!({}));
        }
        enviados
    }

    pub fn chamado_atendido(&self, maquina_id: &str) {
        self.avisar_maquinas(&[maquina_id.to_string()], "chamado_atendido", json!({}));
        self.nucleo().registrar(maquina_id, "chamado_atendido", INFO, "Professor atendeu o chamado", json!({}));
    }

    // ------------------------------------------------------------------ máquinas
    pub fn marcar_vistos(&self, maquina_id: &str) -> R<()> {
        let mut nucleo = self.nucleo();
        let Some(sessao_id) = nucleo.sessao.as_ref().map(|s| s.id.clone()) else { return Ok(()) };
        nucleo.banco.marcar_vistos(&sessao_id, maquina_id)?;
        if let Some(maquina) = nucleo.maquinas.get_mut(maquina_id) {
            maquina.alertas_pendentes = 0;
        }
        nucleo.emitir_maquina(maquina_id);
        Ok(())
    }

    /// O professor diz quem está na máquina.
    pub fn identificar(&self, maquina_id: &str, matricula: &str, nome: &str) -> R<()> {
        let mut nucleo = self.nucleo();
        let Some(sessao) = nucleo.sessao.clone() else { return Err("não há avaliação em andamento".into()) };
        let matricula = matricula.trim();
        let nome = Some(nome.trim()).filter(|n| !n.is_empty()).map(str::to_string)
            .or_else(|| sessao.lista.get(matricula).cloned()).unwrap_or_default();
        nucleo.banco.identificar(&sessao.id, maquina_id, Some(matricula), Some(&nome), None)?;
        nucleo.registrar(maquina_id, "identificacao", INFO,
                         &format!("Professor associou a máquina a {} (matrícula {})", traco(&nome), traco(matricula)),
                         json!({}));
        nucleo.enviar(maquina_id, json!({"t": "aluno", "matricula": matricula, "nome": nome}));
        nucleo.emitir_maquina(maquina_id);
        Ok(())
    }

    /// Põe a máquina num lugar da planta (ou tira, com `None`).
    pub fn mover(&self, maquina_id: &str, local: Option<(String, u32)>) -> R<()> {
        let mut nucleo = self.nucleo();
        nucleo.banco.mover(maquina_id, local.as_ref())?;
        if let Some(maquina) = nucleo.maquinas.get_mut(maquina_id) {
            maquina.salva.local = local;
        }
        nucleo.emitir_maquina(maquina_id);
        Ok(())
    }

    pub fn apelidar(&self, maquina_id: &str, apelido: &str) -> R<()> {
        let mut nucleo = self.nucleo();
        let apelido = apelido.trim();
        nucleo.banco.apelidar(maquina_id, Some(apelido))?;
        if let Some(maquina) = nucleo.maquinas.get_mut(maquina_id) {
            maquina.salva.apelido = Some(apelido.to_string()).filter(|a| !a.is_empty());
        }
        nucleo.emitir_maquina(maquina_id);
        Ok(())
    }

    /// Tira a máquina da sala (se o agente voltar a falar, ela reaparece).
    pub fn esquecer(&self, maquina_id: &str) -> R<()> {
        let mut nucleo = self.nucleo();
        nucleo.maquinas.remove(maquina_id);
        nucleo.banco.esquecer_maquina(maquina_id)?;
        nucleo.emitir(Novidade::Esquecida(maquina_id.to_string()));
        Ok(())
    }

    // ------------------------------------------------------------------ registro
    pub fn sessoes(&self) -> R<Vec<ResumoSessao>> {
        self.nucleo().banco.sessoes()
    }

    pub fn eventos(&self, sessao_id: &str) -> R<Vec<Evento>> {
        self.nucleo().banco.eventos(sessao_id, None)
    }

    pub fn eventos_da_maquina(&self, sessao_id: &str, maquina_id: &str) -> R<Vec<Evento>> {
        self.nucleo().banco.eventos(sessao_id, Some(maquina_id))
    }

    pub fn verificar_integridade(&self, sessao_id: &str) -> R<Integridade> {
        self.nucleo().banco.verificar_integridade(sessao_id)
    }

    pub fn captura(&self, captura_id: &str) -> R<Option<PathBuf>> {
        Ok(self.nucleo().banco.captura(captura_id)?.map(PathBuf::from))
    }

    /// Para de escutar e fecha as conexões (as threads saem em até 1 s).
    pub fn parar(&self) {
        self.interno.parar.store(true, Ordering::Release);
    }
}

impl Drop for Central {
    fn drop(&mut self) {
        self.parar();
    }
}

/// Qual item de `ola.recursos` cada comando exige.
fn recurso_de(acao: &str) -> &str {
    match acao {
        "chamado_atendido" => "mensagem",
        outro => outro,
    }
}

fn traco(texto: &str) -> &str {
    if texto.is_empty() { "—" } else { texto }
}

fn duracao(segundos: f64) -> String {
    let segundos = segundos.round() as u64;
    if segundos < 60 { format!("{segundos} s") } else { format!("{} min {:02} s", segundos / 60, segundos % 60) }
}

fn escutar(interno: Arc<Interno>, escuta: TcpListener) {
    while !interno.parar.load(Ordering::Acquire) {
        match escuta.accept() {
            Ok((tcp, origem)) => {
                let interno = interno.clone();
                let _ = std::thread::Builder::new()
                    .name(format!("atalaia-agente-{origem}"))
                    .spawn(move || conexao::atender(interno, tcp, origem));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => {
                crate::depurar(|| format!("escuta: erro ao aceitar conexão: {e}"));
                std::thread::sleep(Duration::from_millis(500))
            }
        }
    }
}

/// Ronda de 1 s: quem ficou calado demais cai; sessão esquecida aberta encerra no prazo máximo.
fn vigiar(interno: Arc<Interno>) {
    while !interno.parar.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_secs(1));
        let mut nucleo = interno.nucleo();
        let caladas: Vec<String> = nucleo
            .maquinas
            .values()
            .filter(|m| m.conectada && m.ultimo_sinal.elapsed().as_secs_f64() > LIMITE_SEM_SINAL)
            .map(|m| m.salva.id.clone())
            .collect();
        for id in caladas {
            nucleo.marcar_desconectada(&id, &format!(
                "Sem sinal há {LIMITE_SEM_SINAL:.0} s (rede desconectada, máquina travada ou desligada)"));
        }
        let vencida = nucleo.sessao.as_ref().is_some_and(|s| s.pausada_em.is_none() && agora() > s.limite);
        if vencida {
            let _ = nucleo.encerrar_sessao(true);
        }
    }
}

