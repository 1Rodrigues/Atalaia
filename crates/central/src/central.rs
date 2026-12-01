//! Estado vivo da central: máquinas, sessão em andamento e comandos à espera de resposta.

use crate::banco::{
    Banco, Evento, Integridade, MaquinaSalva, Participante, ResumoSessao, Sessao, origem,
};
use crate::certificado::Certificado;
use crate::{ALERTA, AVISO, INFO, LIMITE_SEM_SINAL, agora, conexao, farol, pareamento, politica};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// "Máquina" dos eventos do próprio painel (início de sessão, pausa...).
pub const MAQUINA_PAINEL: &str = "painel";

// Limites contra agente adulterado, também exercitados em tests/brechas.rs.
/// Eventos por segundo e rajada por máquina. O excedente não é confirmado: o agente honesto
/// reenvia depois; o que inunda fica no teto.
const EVENTOS_POR_SEGUNDO: f64 = 50.0;
const RAJADA_EVENTOS: f64 = 500.0;
/// No máximo um aviso de excesso por minuto.
const INTERVALO_AVISO_EXCESSO: Duration = Duration::from_secs(60);
/// Segundos entre duas identificações aceitas da mesma máquina.
pub(crate) const INTERVALO_IDENTIFICACAO: Duration = Duration::from_secs(5);
/// Por quanto tempo a máquina que caiu ainda guarda a matrícula de quem estava nela. Antes
/// disso, a mesma matrícula em outra máquina é recusada como "em uso" (o PC que reinicia não
/// perde o aluno); depois, a outra máquina só fica com a prova se o professor autorizar.
pub(crate) const CARENCIA_TROCA_DE_PC: f64 = 120.0;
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
        Balde {
            fichas: RAJADA_EVENTOS,
            ultimo: Instant::now(),
        }
    }

    fn tirar(&mut self) -> bool {
        let agora = Instant::now();
        self.fichas = (self.fichas
            + agora.duration_since(self.ultimo).as_secs_f64() * EVENTOS_POR_SEGUNDO)
            .min(RAJADA_EVENTOS);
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
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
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
    /// Matrícula que esta máquina tentou usar e foi recusada (em uso em outra máquina, à espera
    /// do professor, entregue ou levada para outra máquina). O painel não mostra a máquina como
    /// desse aluno, nem pela conta do Windows.
    pub recusada: Option<String>,
    /// Pedido de volta feito nesta máquina, à espera do professor.
    pub pedido: Option<PedidoDeVolta>,
}

/// Pedido de volta para o painel: a participação foi interrompida e o aluno quer continuar
/// nesta máquina. O professor autoriza ou recusa ([`Central::autorizar_volta`],
/// [`Central::recusar_volta`]).
#[derive(Clone, Debug, PartialEq)]
pub struct PedidoDeVolta {
    pub id: String,
    pub matricula: String,
    /// Nome da lista (ou o último conhecido); vazio sem nome.
    pub nome: String,
    /// Máquina em que a prova estava (id) e os rótulos das duas ("LAB03-PC01").
    pub maquina_anterior: String,
    pub maquina_destino: String,
    pub de: String,
    pub para: String,
    /// Por que a prova foi interrompida, para o professor.
    pub motivo: String,
    /// O professor já autorizou; falta a máquina usar (ela estava fora do ar).
    pub autorizado: bool,
    pub criado: f64,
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
    /// Matrícula aceita nesta máquina e o número da conexão em que foi aceita: a mesma
    /// identificação repetida na mesma conexão só confirma a participação.
    pub vinculo: Option<(String, u64)>,
    /// Ver [`MaquinaPublica::recusada`].
    pub recusada: Option<String>,
    /// Último nome informado no app aceito (mesmo limite das identificações).
    pub ultimo_nome: Option<Instant>,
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
            vinculo: None,
            recusada: None,
            ultimo_nome: None,
        }
    }

    fn zerar_contagem(&mut self) {
        self.alertas_pendentes = 0;
        self.alertas = 0;
        self.avisos = 0;
        self.ultimo_evento = None;
        self.recusada = None;
        self.vinculo = None;
    }

    /// Conectada, ou caída há menos de [`CARENCIA_TROCA_DE_PC`].
    fn ativa(&self) -> bool {
        self.conectada
            || self
                .caiu_em
                .is_some_and(|caiu| agora() - caiu < CARENCIA_TROCA_DE_PC)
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
        let participante = self.sessao.as_ref().and_then(|s| {
            self.banco
                .participante(&s.id, &maquina.salva.id)
                .ok()
                .flatten()
        });
        let janela = maquina.resumo.get("janela").and_then(|j| {
            Some((
                j.get("programa")?.as_str()?.to_string(),
                j.get("titulo")?.as_str()?.to_string(),
            ))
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
            recusada: maquina.recusada.clone(),
            pedido: self.pedido_em(&maquina.salva.id),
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
        let Some(maquina) = self.maquinas.get_mut(&evento.maquina_id) else {
            return;
        };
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
    pub fn registrar(
        &mut self,
        maquina_id: &str,
        tipo: &str,
        gravidade: &str,
        descricao: &str,
        detalhes: Value,
    ) -> Option<Evento> {
        let sessao_id = self.sessao.as_ref()?.id.clone();
        let evento = json!({"id": pareamento::aleatorio_hex(16), "sessao_id": sessao_id, "ts": agora(),
                            "tipo": tipo, "gravidade": gravidade, "descricao": descricao, "detalhes": detalhes});
        self.gravar(&evento, maquina_id)
    }

    fn gravar(&mut self, evento: &Value, maquina_id: &str) -> Option<Evento> {
        let gravado = self
            .banco
            .gravar_evento(evento, maquina_id)
            .ok()
            .flatten()?;
        if self
            .sessao
            .as_ref()
            .is_some_and(|s| s.id == gravado.sessao_id)
        {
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
        let sessao = self
            .banco
            .sessao(sessao_id)
            .ok()
            .flatten()
            .filter(|s| s.fim.is_some())?;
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
            let Some(maquina) = self.maquinas.get_mut(maquina_id) else {
                break;
            };
            if !maquina.balde.tirar() {
                excesso += 1;
                continue;
            }
            // Confirma mesmo o que descartar, para sair da fila do agente.
            let Some(id) = evento["id"]
                .as_str()
                .filter(|id| (1..=64).contains(&id.len()))
            else {
                continue;
            };
            confirmados.push(id.to_string());
            let valido = [INFO, AVISO, ALERTA]
                .contains(&evento["gravidade"].as_str().unwrap_or(""))
                && evento["tipo"].is_string()
                && evento["descricao"].is_string()
                && (evento["detalhes"].is_object() || evento["detalhes"].is_null());
            let ts = evento["ts"].as_f64().filter(|t| t.is_finite());
            let sessao_id = evento["sessao_id"].as_str().unwrap_or("");
            let (true, Some(ts), Some((inicio, fim))) = (valido, ts, self.janela(sessao_id)) else {
                continue;
            };
            if ts < inicio - 5.0 || fim.is_some_and(|fim| ts > fim + TOLERANCIA_FIM) {
                continue; // só vale o que aconteceu dentro da avaliação (privacidade)
            }
            let mut evento = evento.clone();
            if let Some(fim) = fim {
                // Sem isto, quem conhece o id da prova de ontem escreveria nela hoje.
                if agora() > fim + PRAZO_ENTREGA_POS_FIM
                    || !self.banco.participou(sessao_id, maquina_id)
                {
                    continue;
                }
                if !evento["detalhes"].is_object() {
                    evento["detalhes"] = json!({});
                }
                evento["detalhes"]["chegou_apos_fim"] = json!(true);
            }
            evento["ts"] = json!(ts.min(agora() + 5.0)); // relógio adiantado não vai para o futuro
            let tipo = evento["tipo"].as_str().unwrap_or("").to_string();
            // A entrega é final: vale uma por participação, venha de onde vier.
            if tipo == "entrega" {
                match self.conferir_entrega(sessao_id, maquina_id) {
                    Entrega::Vale(matricula) => {
                        let id = evento["id"].as_str().unwrap_or("").to_string();
                        match self.banco.entregar(
                            sessao_id,
                            &matricula,
                            maquina_id,
                            &id,
                            ts.min(agora()),
                        ) {
                            Ok(true) => {}
                            Ok(false) => {
                                self.responder_entrega(sessao_id, maquina_id, &matricula);
                                continue;
                            }
                            Err(_) => {
                                confirmados.pop(); // sem gravar no registro não confirma: volta depois
                                continue;
                            }
                        }
                    }
                    Entrega::Repetida(matricula) => {
                        self.responder_entrega(sessao_id, maquina_id, &matricula);
                        continue;
                    }
                    Entrega::NaoVale => continue,
                    Entrega::Falha => {
                        confirmados.pop();
                        continue;
                    }
                }
            }
            // Reentrega (mesmo id) não repete o efeito: só o que entrou agora no registro age.
            let novo = self.gravar(&evento, maquina_id).is_some();
            if !novo || fim.is_some() {
                continue;
            }
            match tipo.as_str() {
                // Conta do Windows que não é a do estudante (genérica do laboratório): a matrícula
                // vem digitada no app do aluno e é um pedido de identificação.
                "matricula_informada" => {
                    // O agente já espaça a ação do aluno (uma a cada 2 s); como a do login, vale no
                    // máximo uma identificação por máquina a cada `INTERVALO_IDENTIFICACAO`.
                    let matricula = evento["detalhes"]["matricula"]
                        .as_str()
                        .unwrap_or("")
                        .to_string();
                    if parece_matricula(&matricula) && self.pode_identificar(maquina_id) {
                        if let Some(resposta) =
                            self.identificar(maquina_id, &matricula, "", Como::Pedido)
                        {
                            self.enviar(maquina_id, resposta);
                        }
                    }
                }
                // Matrícula fora da lista: o aluno digita o nome no app.
                "nome_informado" => {
                    let nome = evento["detalhes"]["nome"]
                        .as_str()
                        .unwrap_or("")
                        .to_string();
                    if let Some(resposta) = self.informar_nome(maquina_id, &nome) {
                        self.enviar(maquina_id, resposta);
                    }
                }
                "aviso_aceito" => self.confirmar_participacao(maquina_id),
                "nao_sou_eu" => self.negar_participacao(maquina_id),
                _ => {}
            }
        }
        let avisar = excesso > 0
            && self.maquinas.get_mut(maquina_id).is_some_and(|m| {
                let pode = m
                    .ultimo_aviso_excesso
                    .is_none_or(|t| t.elapsed() >= INTERVALO_AVISO_EXCESSO);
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

    /// Uma identificação por máquina a cada [`INTERVALO_IDENTIFICACAO`]: cada uma gera evento
    /// e consulta o banco, e uma recusa vira alerta para o professor.
    pub fn pode_identificar(&mut self, maquina_id: &str) -> bool {
        let Some(maquina) = self.maquinas.get_mut(maquina_id) else {
            return false;
        };
        if maquina
            .ultima_identificacao
            .is_some_and(|t| t.elapsed() < INTERVALO_IDENTIFICACAO)
        {
            return false;
        }
        maquina.ultima_identificacao = Some(Instant::now());
        true
    }

    /// A máquina para o professor e para o aluno: o lugar na planta ("LAB03-PC01") ou, sem ele,
    /// o apelido ou o nome do computador.
    fn rotulo(&self, maquina_id: &str) -> String {
        let Some(maquina) = self.maquinas.get(maquina_id) else {
            return maquina_id.to_string();
        };
        match (&maquina.salva.local, &maquina.salva.apelido) {
            (Some((laboratorio, pc)), _) => format!("{laboratorio}-PC{pc:02}"),
            (None, Some(apelido)) if !apelido.trim().is_empty() => apelido.trim().to_string(),
            _ => maquina.salva.hostname.clone(),
        }
    }

    /// [`Nucleo::rotulo`] com o nome do computador, quando é outro: "LAB03-PC01 (DESKTOP-7Q2)".
    fn rotulo_completo(&self, maquina_id: &str) -> String {
        let rotulo = self.rotulo(maquina_id);
        match self
            .maquinas
            .get(maquina_id)
            .map(|m| m.salva.hostname.as_str())
        {
            Some(hostname) if !hostname.is_empty() && !hostname.eq_ignore_ascii_case(&rotulo) => {
                format!("{rotulo} ({hostname})")
            }
            _ => rotulo,
        }
    }

    /// Nome a mostrar para esta matrícula e de onde veio ([`origem`]): a lista da turma; senão
    /// o `nome` que veio da máquina (o nome completo da conta do Windows); senão o que o aluno já
    /// informou nesta avaliação (reconexão, troca de computador). Vazio: o app pede o nome.
    /// Com `avisar`, a matrícula fora da lista gera o aviso `matricula_desconhecida`.
    pub fn conferir_matricula(
        &mut self,
        maquina_id: &str,
        matricula: &str,
        nome: &str,
        avisar: bool,
    ) -> (String, &'static str) {
        let Some(sessao) = self.sessao.clone() else {
            return (String::new(), "");
        };
        if let Some(da_lista) = sessao.lista.get(matricula) {
            return (da_lista.clone(), origem::LISTA);
        }
        if avisar && !sessao.lista.is_empty() {
            let quem = if matricula.is_empty() {
                "(vazia)"
            } else {
                matricula
            };
            self.registrar(
                maquina_id,
                "matricula_desconhecida",
                AVISO,
                &format!("Matrícula {quem} não consta na lista da turma"),
                json!({}),
            );
        }
        if let Some(nome) = limpar_nome(nome, matricula) {
            return (nome, origem::WINDOWS);
        }
        let mut participantes: Vec<(String, Participante)> = self
            .banco
            .participantes(&sessao.id)
            .unwrap_or_default()
            .into_iter()
            .collect();
        // A própria máquina primeiro: é a reconexão de quem já informou o nome.
        participantes.sort_by_key(|(id, _)| id != maquina_id);
        participantes
            .into_iter()
            .filter(|(_, p)| p.matricula.as_deref() == Some(matricula) && p.nome_nao_conferido())
            .find_map(|(_, p)| {
                let nome = p.nome.filter(|n| !n.is_empty())?;
                Some((
                    nome,
                    if p.nome_origem.as_deref() == Some(origem::ALUNO) {
                        origem::ALUNO
                    } else {
                        origem::WINDOWS
                    },
                ))
            })
            .unwrap_or_default()
    }

    /// O aluno digitou o nome no app (a matrícula não está na lista). Vale só para a máquina
    /// identificada com uma matrícula fora da lista, e fica marcado como informado pelo aluno.
    pub fn informar_nome(&mut self, maquina_id: &str, nome: &str) -> Option<Value> {
        let sessao = self.sessao.clone()?;
        let atual = self
            .banco
            .participante(&sessao.id, maquina_id)
            .ok()
            .flatten()?;
        let matricula = atual.matricula.clone().filter(|m| !m.is_empty())?;
        if sessao.lista.contains_key(&matricula)
            || matches!(
                atual.nome_origem.as_deref(),
                Some(origem::LISTA | origem::PROFESSOR)
            )
        {
            return None;
        }
        let nome = limpar_nome(nome, &matricula)?;
        let maquina = self.maquinas.get_mut(maquina_id)?;
        if maquina
            .ultimo_nome
            .is_some_and(|t| t.elapsed() < INTERVALO_IDENTIFICACAO)
        {
            return None;
        }
        maquina.ultimo_nome = Some(Instant::now());
        let _ = self.banco.identificar(
            &sessao.id,
            maquina_id,
            None,
            Some(&nome),
            None,
            Some(origem::ALUNO),
        );
        self.registrar(
            maquina_id,
            "identificacao",
            INFO,
            &format!(
                "Estudante informou o nome: {nome} (matrícula {matricula}, nome não conferido)"
            ),
            json!({"matricula": matricula, "nome": nome, "nome_origem": origem::ALUNO}),
        );
        self.emitir_maquina(maquina_id);
        Some(json!({"t": "aluno", "matricula": matricula, "nome": nome}))
    }

    pub fn marcar_desconectada(&mut self, id: &str, descricao: &str) {
        let Some(maquina) = self.maquinas.get_mut(id) else {
            return;
        };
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
        self.maquinas
            .get(id)
            .and_then(|m| m.saida.as_ref())
            .is_some_and(|saida| saida.send(mensagem).is_ok())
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
        self.registrar(
            MAQUINA_PAINEL,
            "sessao_encerrada",
            INFO,
            if automatico {
                "Sessão encerrada automaticamente (prazo máximo atingido)"
            } else {
                "Sessão encerrada pelo professor"
            },
            json!({}),
        );
        let mut encerrada = self.sessao.take().expect("conferido acima");
        // Nenhum pedido de volta sobrevive ao fim: a avaliação encerrada não recebe ninguém.
        let _ = self.banco.invalidar_voltas(&encerrada.id);
        encerrada.fim = Some(self.banco.encerrar_sessao(&encerrada.id)?);
        encerrada.pausada_em = None;
        self.janelas.insert(
            encerrada.id.clone(),
            Some((encerrada.inicio, encerrada.fim)),
        );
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

mod participacao;
pub(crate) use participacao::Como;
use participacao::Entrega;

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
        self.nucleo
            .lock()
            .unwrap_or_else(|envenenado| envenenado.into_inner())
    }
}

pub struct Central {
    /// None: uso interno da biblioteca; Some(""): painel bloqueado; outra chave: responsável autenticado.
    responsavel: Mutex<Option<String>>,
    interno: Arc<Interno>,
    novidades: Mutex<Receiver<Novidade>>,
    pasta: PathBuf,
    impressao: String,
    porta: u16,
    farol: Result<(), String>,
}

/// Nome vindo da máquina do aluno (conta do Windows ou digitado no app), que não é confiável:
/// espaços normalizados, até 80 letras, só letras, espaço, hífen, apóstrofo e ponto, e ao menos
/// duas letras. `None` se não sobra um nome, ou se é a própria conta (ou a matrícula).
pub fn limpar_nome(texto: &str, conta: &str) -> Option<String> {
    let nome = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    let permitido = |c: char| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '.' | '’');
    let letras = nome.chars().filter(|c| c.is_alphabetic()).count();
    let valido = nome.chars().count() <= 80
        && letras >= 2
        && nome.chars().all(permitido)
        && !nome.eq_ignore_ascii_case(conta.trim());
    valido.then_some(nome)
}

/// Matrícula do SUAP (só dígitos), não uma conta genérica do laboratório.
pub fn parece_matricula(texto: &str) -> bool {
    (4..=20).contains(&texto.len()) && texto.bytes().all(|b| b.is_ascii_digit())
}

/// Critério de acesso ao painel: matrícula com sete dígitos ASCII.
/// O formato não autentica a conta; aplicar à identidade confirmada pelo SUAP.
pub fn matricula_de_professor(texto: &str) -> bool {
    texto.len() == 7 && texto.bytes().all(|b| b.is_ascii_digit())
}

/// Código de pareamento da central guardada em `pasta`, sem ligá-la (cria o banco e o
/// certificado na primeira vez, como `Central::iniciar`).
pub fn codigo_da_pasta(pasta: &std::path::Path) -> R<String> {
    std::fs::create_dir_all(pasta).map_err(|e| format!("pasta {}: {e}", pasta.display()))?;
    let token = Banco::abrir(&pasta.join("atalaia.db"))?.token()?;
    let certificado = Certificado::garantir(pasta)?;
    Ok(pareamento::montar_codigo(
        &token,
        &certificado.impressao_digital(),
        crate::PORTA_AGENTES,
    ))
}

/// Endereço deste computador na rede (o da placa que sai para a rede local).
pub fn endereco_local() -> Option<String> {
    let soquete = std::net::UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    soquete.connect(("10.255.255.255", 1)).ok()?; // não envia nada: só escolhe a placa de saída
    soquete
        .local_addr()
        .ok()
        .map(|a| a.ip().to_string())
        .filter(|ip| ip != "0.0.0.0")
}

impl Central {
    /// Abre o banco, garante o certificado e liga a escuta dos agentes, o farol e a vigia.
    pub fn iniciar(cfg: Configuracao) -> R<Central> {
        std::fs::create_dir_all(&cfg.pasta)
            .map_err(|e| format!("pasta {}: {e}", cfg.pasta.display()))?;
        let banco = Banco::abrir(&cfg.pasta.join("atalaia.db"))?;
        let token = banco.token()?;
        let certificado = Certificado::garantir(&cfg.pasta)?;
        let escuta = TcpListener::bind(("0.0.0.0", cfg.porta_agentes)).map_err(|e| {
            format!(
                "não consegui escutar os agentes na porta {}: {e}",
                cfg.porta_agentes
            )
        })?;
        let porta = escuta
            .local_addr()
            .map(|a| a.port())
            .unwrap_or(cfg.porta_agentes);

        let (avisar, novidades) = mpsc::channel();
        let maquinas = banco
            .maquinas()?
            .into_iter()
            .map(|m| (m.id.clone(), Maquina::nova(m)))
            .collect();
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
            laboratorio: cfg
                .laboratorio
                .clone()
                .map(|l| l.trim().to_uppercase())
                .filter(|l| !l.is_empty()),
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
            (
                nucleo.maquinas.len(),
                nucleo
                    .sessao
                    .as_ref()
                    .map(|s| s.id.clone())
                    .unwrap_or_else(|| "nenhuma".into()),
            )
        };
        crate::depurar(|| {
            format!(
                "central ligada · pasta {} · agentes na porta TCP {porta} · descoberta {} · laboratório {} · {} máquina(s) cadastrada(s) · sessão {}",
                cfg.pasta.display(),
                match (&farol, cfg.porta_descoberta) {
                    (Ok(()), Some(p)) => format!("na porta UDP {p}"),
                    (Err(e), _) => format!("DESLIGADA ({e})"),
                    _ => "?".into(),
                },
                cfg.laboratorio.as_deref().unwrap_or("qualquer um"),
                cadastradas,
                sessao_ativa,
            )
        });
        Ok(Central {
            responsavel: Mutex::new(None),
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

    /// O painel chama ao abrir e ao sair. Os agentes continuam conectados, sem liberar os registros.
    pub fn bloquear_acesso(&self) {
        *self.responsavel.lock().unwrap() = Some(String::new());
        self.novidades.lock().unwrap().try_iter().for_each(drop);
    }

    /// Chamar somente após autenticação SUAP. A matrícula deve ter sete dígitos.
    /// Não recebe a matrícula digitada na tela: recebe a identidade devolvida pelo SUAP.
    pub fn autorizar_professor(&self, matricula_autenticada: &str) -> R<()> {
        if !matricula_de_professor(matricula_autenticada) {
            return Err("a matrícula autenticada do professor deve ter 7 dígitos".into());
        }
        *self.responsavel.lock().unwrap() = Some(format!("suap:{matricula_autenticada}"));
        Ok(())
    }

    /// Sem SUAP, uma entrada manual não pode assumir a identidade de um professor autenticado.
    pub fn autorizar_entrada_local(&self) {
        *self.responsavel.lock().unwrap() =
            Some(format!("local:{}", pareamento::aleatorio_hex(32)));
    }

    fn conferir_acesso(&self, sessao_id: &str) -> R<()> {
        let responsavel = self.responsavel.lock().unwrap().clone();
        match responsavel {
            None => Ok(()),
            Some(r)
                if !r.is_empty()
                    && self.nucleo().banco.responsavel(sessao_id)?.as_ref() == Some(&r) =>
            {
                Ok(())
            }
            _ => Err(
                "esta avaliação pertence a outro professor ou não possui matrícula vinculada"
                    .into(),
            ),
        }
    }

    fn conferir_acesso_atual(&self) -> R<()> {
        if self
            .responsavel
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(String::is_empty)
        {
            return Err("entre com sua conta para acessar a avaliação".into());
        }
        let sessao = self.nucleo().sessao.as_ref().map(|s| s.id.clone());
        if let Some(id) = sessao {
            self.conferir_acesso(&id)?;
        }
        Ok(())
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
        if self.conferir_acesso_atual().is_err() {
            self.novidades.lock().unwrap().try_iter().for_each(drop);
            return Vec::new();
        }
        self.novidades
            .lock()
            .map(|r| r.try_iter().collect())
            .unwrap_or_default()
    }

    pub fn maquinas(&self) -> Vec<MaquinaPublica> {
        if self.conferir_acesso_atual().is_err() {
            return Vec::new();
        }
        let nucleo = self.nucleo();
        let mut lista: Vec<MaquinaPublica> = nucleo
            .maquinas
            .values()
            .map(|m| nucleo.publica(m))
            .collect();
        lista.sort_by(|a, b| {
            a.local
                .cmp(&b.local)
                .then_with(|| a.hostname.cmp(&b.hostname))
        });
        lista
    }

    pub fn sessao(&self) -> Option<Sessao> {
        if self.conferir_acesso_atual().is_err() {
            return None;
        }
        self.nucleo().sessao.clone()
    }

    /// Avaliação em curso e quanto dela já passou, sem as pausas (a pausa em curso também não
    /// conta). É o relógio de verdade: o das máquinas, que não perde tempo se o painel travar.
    pub fn relogio_da_sessao(&self) -> Option<(String, u64)> {
        if self.conferir_acesso_atual().is_err() {
            return None;
        }
        let nucleo = self.nucleo();
        let sessao = nucleo.sessao.as_ref()?;
        let agora = agora();
        let pausa_em_curso = sessao.pausada_em.map_or(0.0, |p| (agora - p).max(0.0));
        let decorrido =
            (agora - sessao.inicio - sessao.pausas_seg - pausa_em_curso).max(0.0) as u64;
        Some((sessao.id.clone(), decorrido))
    }

    pub fn politica(&self) -> Value {
        let nucleo = self.nucleo();
        nucleo
            .sessao
            .as_ref()
            .map(|s| s.politica.clone())
            .unwrap_or_else(|| nucleo.banco.politica())
    }

    // ------------------------------------------------------------------ sessão
    pub fn iniciar_sessao(&self, nova: NovaSessao) -> R<Sessao> {
        self.conferir_acesso_atual()?;
        let responsavel = self.responsavel.lock().unwrap().clone();
        crate::depurar(|| {
            format!(
                "iniciar avaliação: {} · {} ({} na lista, {} min) · política {}",
                nova.turma,
                nova.nome,
                nova.lista.len(),
                nova.duracao_min,
                nova.politica
            )
        });
        let mut nucleo = self.nucleo();
        if nucleo.sessao.is_some() {
            return Err("já existe uma avaliação em andamento".into());
        }
        let politica = politica::normalizar(&nova.politica);
        let sessao = nucleo.banco.criar_sessao(
            &nova.nome,
            &nova.turma,
            &nova.professor,
            nova.duracao_min,
            politica,
            nova.lista,
        )?;
        if let Some(responsavel) = responsavel {
            nucleo
                .banco
                .atribuir_responsavel(&sessao.id, &responsavel)?;
        }
        nucleo.sessao = Some(sessao.clone());
        let ids: Vec<String> = nucleo.maquinas.keys().cloned().collect();
        for id in &ids {
            let maquina = nucleo.maquinas.get_mut(id).expect("id da lista");
            maquina.zerar_contagem();
            let usuario = maquina.resumo["usuario"]
                .as_str()
                .filter(|u| !u.is_empty())
                .map(str::to_string);
            if let (true, Some(usuario)) = (maquina.conectada, usuario) {
                nucleo
                    .banco
                    .identificar(&sessao.id, id, None, None, Some(&usuario), None)?;
            }
        }
        let conectadas = nucleo.maquinas.values().filter(|m| m.conectada).count();
        nucleo.registrar(
            MAQUINA_PAINEL,
            "sessao_iniciada",
            INFO,
            &format!(
                "Sessão iniciada: {} ({conectadas} máquina(s) conectada(s))",
                sessao.nome
            ),
            json!({}),
        );
        nucleo.enviar_sessao_a_todos();
        for id in &ids {
            nucleo.emitir_maquina(id);
        }
        nucleo.emitir_sessao();
        Ok(sessao)
    }

    /// Congela o cronômetro e cobre as telas; os detectores seguem ligados.
    pub fn pausar(&self) -> R<()> {
        self.conferir_acesso_atual()?;
        crate::depurar(|| "avaliação pausada".into());
        let mut nucleo = self.nucleo();
        let Some(sessao) = nucleo.sessao.as_mut() else {
            return Err("não há avaliação em andamento".into());
        };
        if sessao.pausada_em.is_some() {
            return Ok(());
        }
        sessao.pausada_em = Some(agora());
        nucleo.registrar(
            MAQUINA_PAINEL,
            "sessao_pausada",
            INFO,
            "Avaliação pausada pelo professor",
            json!({}),
        );
        nucleo.sessao_mudou()
    }

    /// Libera as telas e empurra o prazo máximo pelo tempo que ficou pausada.
    pub fn retomar(&self) -> R<()> {
        self.conferir_acesso_atual()?;
        crate::depurar(|| "avaliação retomada".into());
        let mut nucleo = self.nucleo();
        let Some(sessao) = nucleo.sessao.as_mut() else {
            return Err("não há avaliação em andamento".into());
        };
        let Some(desde) = sessao.pausada_em.take() else {
            return Ok(());
        };
        let pausa = (agora() - desde).max(0.0);
        sessao.limite += pausa;
        sessao.pausas_seg += pausa;
        nucleo.registrar(
            MAQUINA_PAINEL,
            "sessao_retomada",
            INFO,
            &format!("Avaliação retomada após {} de pausa", duracao(pausa)),
            json!({"segundos": pausa}),
        );
        nucleo.sessao_mudou()
    }

    pub fn mais_tempo(&self, minutos: u32) -> R<()> {
        self.conferir_acesso_atual()?;
        let mut nucleo = self.nucleo();
        let Some(sessao) = nucleo.sessao.as_mut() else {
            return Err("não há avaliação em andamento".into());
        };
        sessao.duracao_min += minutos;
        sessao.limite += minutos as f64 * 60.0;
        nucleo.registrar(
            MAQUINA_PAINEL,
            "tempo_adicionado",
            INFO,
            &format!("Mais {minutos} min de avaliação"),
            json!({"minutos": minutos}),
        );
        nucleo.sessao_mudou()
    }

    pub fn encerrar_sessao(&self) -> R<Option<Sessao>> {
        self.conferir_acesso_atual()?;
        crate::depurar(|| "encerrar avaliação".into());
        self.nucleo().encerrar_sessao(false)
    }

    /// Troca as regras (da sessão em andamento ou das próximas) e devolve a versão normalizada.
    pub fn atualizar_politica(&self, nova: &Value) -> R<Value> {
        self.conferir_acesso_atual()?;
        let politica = politica::normalizar(nova);
        let mut nucleo = self.nucleo();
        match nucleo.sessao.as_mut() {
            Some(sessao) => {
                sessao.politica = politica.clone();
                nucleo.registrar(
                    MAQUINA_PAINEL,
                    "politica_alterada",
                    INFO,
                    "Regras da sessão alteradas pelo professor",
                    json!({}),
                );
                nucleo.sessao_mudou()?;
            }
            None => nucleo.banco.salvar_config("politica", &politica)?,
        }
        Ok(politica)
    }

    // ------------------------------------------------------------------ comandos
    /// Pede algo ao agente e espera a resposta (bloqueia: chame fora da thread da interface).
    pub fn comando(&self, maquina_id: &str, acao: &str, extra: Value, espera: Duration) -> Value {
        if let Err(erro) = self.conferir_acesso_atual() {
            return json!({"ok": false, "erro": erro});
        }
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
            nucleo
                .pendentes
                .insert(comando_id.clone(), (maquina_id.to_string(), resposta_tx));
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
        crate::depurar(|| {
            format!(
                "comando {acao} para {maquina_id}: ok={} {}",
                resposta["ok"],
                resposta["erro"].as_str().unwrap_or("")
            )
        });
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
            let Some(maquina) = nucleo.maquinas.get(id).filter(|m| m.conectada) else {
                continue;
            };
            if !maquina.recursos.iter().any(|r| r == recurso_de(acao)) {
                continue;
            }
            let mut pedido =
                json!({"t": "comando", "id": pareamento::aleatorio_hex(8), "acao": acao});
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
        self.conferir_acesso_atual()?;
        let sessao_id = {
            let nucleo = self.nucleo();
            let sessao = nucleo
                .sessao
                .as_ref()
                .ok_or("não há avaliação em andamento")?;
            if sessao.politica["permitir_captura"] == false {
                return Err("captura desativada nas regras desta avaliação".into());
            }
            if !nucleo
                .maquinas
                .get(maquina_id)
                .is_some_and(|m| m.recursos.iter().any(|r| r == "captura_consentida"))
            {
                return Err("atualize o agente: a captura exige autorização do aluno".into());
            }
            sessao.id.clone()
        };
        let resposta = self.comando(
            maquina_id,
            "captura",
            json!({"largura_max": 1600}),
            Duration::from_secs(60),
        );
        let mut nucleo = self.nucleo();
        if !nucleo
            .sessao
            .as_ref()
            .is_some_and(|s| s.id == sessao_id && s.politica["permitir_captura"] != false)
        {
            return Err("a avaliação acabou ou a captura foi desativada".into());
        }
        let imagem = resposta["imagem"]
            .as_str()
            .filter(|b| {
                resposta["ok"] == true
                    && resposta["consentida"] == true
                    && b.len() <= LIMITE_CAPTURA * 4 / 3 + 4
            })
            .and_then(|b| {
                use base64::Engine;
                base64::engine::general_purpose::STANDARD.decode(b).ok()
            })
            .filter(|i| i.starts_with(&[0xff, 0xd8, 0xff]) && i.len() <= LIMITE_CAPTURA);
        let Some(imagem) = imagem else {
            let motivo = resposta["erro"]
                .as_str()
                .map(|e| e.chars().take(200).collect())
                .unwrap_or_else(|| "resposta sem imagem JPEG válida".to_string());
            nucleo.registrar(
                maquina_id,
                "captura_tela",
                INFO,
                &format!("Captura de tela pedida pelo professor falhou: {motivo}"),
                json!({}),
            );
            return Err(motivo);
        };
        let pasta = self.pasta.join("capturas").join(&sessao_id);
        std::fs::create_dir_all(&pasta).map_err(|e| format!("pasta das capturas: {e}"))?;
        // Nunca o id vindo do agente no nome do arquivo.
        let arquivo = pasta.join(format!("{}.jpg", pareamento::aleatorio_hex(16)));
        std::fs::write(&arquivo, imagem).map_err(|e| format!("gravar a captura: {e}"))?;
        let captura =
            nucleo
                .banco
                .gravar_captura(&sessao_id, maquina_id, &arquivo.to_string_lossy())?;
        nucleo.registrar(
            maquina_id,
            "captura_tela",
            INFO,
            "Captura de tela feita a pedido do professor",
            json!({"captura": captura}),
        );
        Ok(arquivo)
    }

    pub fn listar_processos(&self, maquina_id: &str) -> Value {
        let resposta = self.comando(maquina_id, "processos", json!({}), Duration::from_secs(12));
        if resposta["ok"] == true {
            self.nucleo().registrar(
                maquina_id,
                "processos_consultados",
                INFO,
                "Lista de programas abertos consultada pelo professor",
                json!({}),
            );
        }
        resposta
    }

    pub fn encerrar_processo(&self, maquina_id: &str, pid: u32) -> Value {
        self.comando(
            maquina_id,
            "encerrar",
            json!({"pid": pid}),
            Duration::from_secs(12),
        )
    }

    pub fn abas(&self, maquina_id: &str) -> Value {
        self.comando(maquina_id, "abas", json!({}), Duration::from_secs(12))
    }

    pub fn fechar_aba(&self, maquina_id: &str, pid: u32, titulo: &str) -> Value {
        self.comando(
            maquina_id,
            "fechar_aba",
            json!({"pid": pid, "titulo": titulo}),
            Duration::from_secs(12),
        )
    }

    /// Mensagem do professor na tela dos alunos. Devolve quantas máquinas receberam.
    pub fn enviar_mensagem(&self, alvos: &[String], texto: &str, de: &str) -> usize {
        if self.conferir_acesso_atual().is_err() {
            return 0;
        }
        let enviados = self.avisar_maquinas(alvos, "mensagem", json!({"texto": texto, "de": de}));
        if enviados > 0 {
            self.nucleo().registrar(
                MAQUINA_PAINEL,
                "mensagem_enviada",
                INFO,
                &format!("Mensagem para {enviados} máquina(s): {texto}"),
                json!({"texto": texto}),
            );
        }
        enviados
    }

    pub fn bloquear_telas(&self, alvos: &[String], bloquear: bool, texto: &str) -> usize {
        if self.conferir_acesso_atual().is_err() {
            return 0;
        }
        let enviados = self.avisar_maquinas(
            alvos,
            "bloquear_tela",
            json!({"bloquear": bloquear, "texto": texto}),
        );
        if enviados > 0 {
            let descricao = if bloquear {
                "Telas bloqueadas"
            } else {
                "Telas liberadas"
            };
            self.nucleo().registrar(
                MAQUINA_PAINEL,
                if bloquear {
                    "telas_bloqueadas"
                } else {
                    "telas_liberadas"
                },
                INFO,
                &format!("{descricao} em {enviados} máquina(s)"),
                json!({}),
            );
        }
        enviados
    }

    /// O professor cancelou a prova deste aluno: a tela da máquina fica bloqueada com o aviso e o
    /// cancelamento entra no registro (e no relatório). Devolve se a máquina recebeu o aviso.
    pub fn cancelar_prova(&self, maquina_id: &str, aluno: &str) -> bool {
        if self.conferir_acesso_atual().is_err() {
            return false;
        }
        let enviados = self.avisar_maquinas(
            &[maquina_id.to_string()],
            "bloquear_tela",
            json!({"bloquear": true, "texto": "Sua prova foi cancelada pelo professor"}),
        );
        self.nucleo().registrar(
            maquina_id,
            "prova_cancelada",
            AVISO,
            &format!("Prova de {aluno} cancelada pelo professor"),
            json!({"aluno": aluno}),
        );
        enviados > 0
    }

    pub fn chamado_atendido(&self, maquina_id: &str) {
        if self.conferir_acesso_atual().is_err() {
            return;
        }
        self.avisar_maquinas(&[maquina_id.to_string()], "chamado_atendido", json!({}));
        self.nucleo().registrar(
            maquina_id,
            "chamado_atendido",
            INFO,
            "Professor atendeu o chamado",
            json!({}),
        );
    }

    // ------------------------------------------------------------------ máquinas
    pub fn marcar_vistos(&self, maquina_id: &str) -> R<()> {
        self.conferir_acesso_atual()?;
        let mut nucleo = self.nucleo();
        let Some(sessao_id) = nucleo.sessao.as_ref().map(|s| s.id.clone()) else {
            return Ok(());
        };
        nucleo.banco.marcar_vistos(&sessao_id, maquina_id)?;
        if let Some(maquina) = nucleo.maquinas.get_mut(maquina_id) {
            maquina.alertas_pendentes = 0;
        }
        nucleo.emitir_maquina(maquina_id);
        Ok(())
    }

    /// O professor diz quem está na máquina. Vale a mesma regra das identificações vindas das
    /// máquinas: uma participação por matrícula. A que já começou em outra máquina não passa
    /// para esta por aqui (nem como autorização implícita): o aluno pede a volta nesta máquina e
    /// o professor autoriza o pedido.
    pub fn identificar(&self, maquina_id: &str, matricula: &str, nome: &str) -> R<()> {
        self.conferir_acesso_atual()?;
        self.nucleo()
            .identificar_pelo_professor(maquina_id, matricula, nome)
    }

    /// Pedidos de volta à espera do professor (ou autorizados e ainda não usados).
    pub fn pedidos_de_volta(&self) -> Vec<PedidoDeVolta> {
        if self.conferir_acesso_atual().is_err() {
            return Vec::new();
        }
        self.nucleo().pedidos_de_volta()
    }

    /// O professor autoriza o pedido: vale uma vez, para a máquina que pediu. Se ela está
    /// conectada, a prova passa para ela na hora; senão, quando ela voltar e pedir de novo.
    pub fn autorizar_volta(&self, pedido_id: &str) -> R<()> {
        self.conferir_acesso_atual()?;
        crate::depurar(|| format!("autorizar volta {pedido_id}"));
        self.nucleo().autorizar_volta(pedido_id)
    }

    /// O professor recusa o pedido: a máquina que pediu fica sem o aluno.
    pub fn recusar_volta(&self, pedido_id: &str) -> R<()> {
        self.conferir_acesso_atual()?;
        crate::depurar(|| format!("recusar volta {pedido_id}"));
        self.nucleo().recusar_volta(pedido_id)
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
        let sessoes = self.nucleo().banco.sessoes()?;
        Ok(sessoes
            .into_iter()
            .filter(|r| self.conferir_acesso(&r.sessao.id).is_ok())
            .collect())
    }

    /// Apaga de vez uma avaliação encerrada, com os eventos e as capturas (ver
    /// [`Banco::apagar_sessao`]). Entrega atrasada para ela, depois disso, é descartada.
    pub fn apagar_sessao(&self, sessao_id: &str) -> R<()> {
        self.conferir_acesso(sessao_id)?;
        crate::depurar(|| format!("apagar avaliação {sessao_id}"));
        let arquivos = {
            let mut nucleo = self.nucleo();
            let arquivos = nucleo.banco.apagar_sessao(sessao_id)?;
            nucleo.janelas.insert(sessao_id.to_string(), None);
            arquivos
        };
        for arquivo in arquivos {
            let _ = std::fs::remove_file(arquivo);
        }
        if formato_sessao(sessao_id) {
            let _ = std::fs::remove_dir_all(self.pasta.join("capturas").join(sessao_id));
        }
        Ok(())
    }

    /// Prazo de guarda: apaga as avaliações encerradas há mais de `dias` dias. Devolve quantas.
    pub fn apagar_vencidas(&self, dias: u32) -> R<usize> {
        let antes = agora() - dias as f64 * 86_400.0;
        let vencidas = self.nucleo().banco.encerradas_antes(antes)?;
        let vencidas: Vec<_> = vencidas
            .into_iter()
            .filter(|id| self.conferir_acesso(id).is_ok())
            .collect();
        for id in &vencidas {
            self.apagar_sessao(id)?;
        }
        Ok(vencidas.len())
    }

    /// Participações de uma avaliação: quem entrou, em que máquina está a prova e em que estado.
    pub fn participacoes(&self, sessao_id: &str) -> R<Vec<crate::banco::Participacao>> {
        self.conferir_acesso(sessao_id)?;
        self.nucleo().banco.participacoes(sessao_id)
    }

    pub fn eventos(&self, sessao_id: &str) -> R<Vec<Evento>> {
        self.conferir_acesso(sessao_id)?;
        self.nucleo().banco.eventos(sessao_id, None)
    }

    pub fn participantes(&self, sessao_id: &str) -> R<HashMap<String, Participante>> {
        self.conferir_acesso(sessao_id)?;
        self.nucleo().banco.participantes(sessao_id)
    }

    pub fn eventos_da_maquina(&self, sessao_id: &str, maquina_id: &str) -> R<Vec<Evento>> {
        self.conferir_acesso(sessao_id)?;
        self.nucleo().banco.eventos(sessao_id, Some(maquina_id))
    }

    pub fn verificar_integridade(&self, sessao_id: &str) -> R<Integridade> {
        self.conferir_acesso(sessao_id)?;
        self.nucleo().banco.verificar_integridade(sessao_id)
    }

    pub fn captura(&self, captura_id: &str) -> R<Option<PathBuf>> {
        let sessao = self.nucleo().banco.sessao_da_captura(captura_id)?;
        let Some(sessao) = sessao else {
            return Ok(None);
        };
        self.conferir_acesso(&sessao)?;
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

fn duracao(segundos: f64) -> String {
    let segundos = segundos.round() as u64;
    if segundos < 60 {
        format!("{segundos} s")
    } else {
        format!("{} min {:02} s", segundos / 60, segundos % 60)
    }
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
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100))
            }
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
        let vencida = nucleo
            .sessao
            .as_ref()
            .is_some_and(|s| s.pausada_em.is_none() && agora() > s.limite);
        if vencida {
            let _ = nucleo.encerrar_sessao(true);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::banco::estado_participacao;

    #[test]
    fn painel_aceita_apenas_matricula_de_sete_digitos() {
        for matricula in ["1234567", "0123456"] {
            assert!(matricula_de_professor(matricula));
        }
        for matricula in [
            "",
            "123456",
            "12345678",
            "20251094040004",
            "123456a",
            "123 567",
            " 1234567",
            "１２３４５６７",
        ] {
            assert!(!matricula_de_professor(matricula), "{matricula}");
        }
    }

    /// Núcleo com uma avaliação aberta e duas máquinas conectadas no LAB03 (PC 1 e PC 2).
    fn nucleo(nome: &str) -> (Nucleo, PathBuf) {
        let pasta =
            std::env::temp_dir().join(format!("atalaia-nucleo-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        std::fs::create_dir_all(&pasta).unwrap();
        let banco = Banco::abrir(&pasta.join("atalaia.db")).unwrap();
        for (id, pc) in [("pc1", 1), ("pc2", 2)] {
            banco
                .registrar_maquina(
                    id,
                    &format!("DESKTOP-{pc}"),
                    "Windows",
                    "0.4.2",
                    Some(&("LAB03".into(), pc)),
                )
                .unwrap();
        }
        let lista = [("20231234".to_string(), "Ana Lima".to_string())].into();
        let sessao = banco
            .criar_sessao("Prova", "TADS", "Prof", 60, json!({}), lista)
            .unwrap();
        let maquinas = banco
            .maquinas()
            .unwrap()
            .into_iter()
            .map(|m| {
                let mut maquina = Maquina::nova(m.clone());
                maquina.conectada = true;
                (m.id, maquina)
            })
            .collect();
        let (avisar, _) = mpsc::channel();
        let nucleo = Nucleo {
            banco,
            maquinas,
            sessao: Some(sessao),
            pendentes: HashMap::new(),
            janelas: HashMap::new(),
            proxima_conexao: 1,
            avisar,
        };
        (nucleo, pasta)
    }

    fn eventos(nucleo: &Nucleo) -> Vec<Evento> {
        let id = nucleo.sessao.as_ref().unwrap().id.clone();
        nucleo.banco.eventos(&id, None).unwrap()
    }

    #[test]
    fn maquina_caida_ha_pouco_ainda_guarda_a_matricula() {
        let (mut nucleo, pasta) = nucleo("carencia");
        nucleo
            .identificar("pc1", "20231234", "", Como::Pedido)
            .unwrap();
        let pc1 = nucleo.maquinas.get_mut("pc1").unwrap();
        pc1.conectada = false;
        pc1.caiu_em = Some(agora() - 30.0);
        let resposta = nucleo
            .identificar("pc2", "20231234", "", Como::Pedido)
            .unwrap();
        assert_eq!(resposta["recusado"], true);
        assert!(resposta.get("aguardando").is_none());
        assert!(
            eventos(&nucleo)
                .iter()
                .any(|e| e.tipo == "matricula_em_uso" && e.gravidade == ALERTA)
        );
        assert!(nucleo.pedidos_de_volta().is_empty());
        let _ = std::fs::remove_dir_all(pasta);
    }

    /// Passada a carência, a outra máquina não fica com a prova sozinha: vira pedido de volta, e
    /// só a autorização do professor (usada pela máquina que pediu) muda a prova de lugar.
    #[test]
    fn maquina_caida_alem_da_carencia_vira_pedido_de_volta() {
        let (mut nucleo, pasta) = nucleo("troca");
        let sessao = nucleo.sessao.clone().unwrap().id;
        nucleo
            .identificar("pc1", "20231234", "", Como::Pedido)
            .unwrap();
        let pc1 = nucleo.maquinas.get_mut("pc1").unwrap();
        pc1.conectada = false;
        pc1.caiu_em = Some(agora() - CARENCIA_TROCA_DE_PC - 60.0);
        let resposta = nucleo
            .identificar("pc2", "20231234", "", Como::Pedido)
            .unwrap();
        assert_eq!(
            (
                resposta["aguardando"].as_bool(),
                resposta["matricula_pedida"].as_str()
            ),
            (Some(true), Some("20231234"))
        );
        assert_eq!(resposta["motivo"], "Sua avaliação começou no LAB03-PC01.");
        let pedido = eventos(&nucleo)
            .into_iter()
            .find(|e| e.tipo == "volta_pedida")
            .unwrap();
        assert_eq!(
            (pedido.gravidade.as_str(), pedido.maquina_id.as_str()),
            (ALERTA, "pc2")
        );
        assert!(
            pedido.descricao.contains("Ana Lima")
                && pedido.descricao.contains("LAB03-PC01")
                && pedido.descricao.contains("desconectada há 3 min"),
            "{}",
            pedido.descricao
        );
        assert!(
            !eventos(&nucleo)
                .iter()
                .any(|e| e.tipo == "troca_de_computador")
        );
        assert_ne!(
            nucleo
                .banco
                .participante(&sessao, "pc2")
                .unwrap()
                .unwrap_or_default()
                .matricula
                .as_deref(),
            Some("20231234")
        );
        let p = nucleo
            .banco
            .participacao(&sessao, "20231234")
            .unwrap()
            .unwrap();
        assert_eq!(
            (p.estado.as_str(), p.maquina_id.as_str()),
            (estado_participacao::AGUARDANDO, "pc1")
        );
        let pedidos = nucleo.pedidos_de_volta();
        assert_eq!(pedidos.len(), 1);
        assert_eq!(
            (
                pedidos[0].de.as_str(),
                pedidos[0].para.as_str(),
                pedidos[0].nome.as_str()
            ),
            ("LAB03-PC01", "LAB03-PC02", "Ana Lima")
        );
        assert_eq!(
            nucleo.publica(&nucleo.maquinas["pc2"]).pedido.map(|p| p.id),
            Some(pedidos[0].id.clone())
        );

        // A mesma máquina pedindo de novo (antes do professor): mesmo pedido, sem outro alerta.
        nucleo
            .identificar("pc2", "20231234", "", Como::Pedido)
            .unwrap();
        assert_eq!(
            eventos(&nucleo)
                .iter()
                .filter(|e| e.tipo == "volta_pedida")
                .count(),
            1
        );

        // Autorizado com o PC 2 fora do ar: fica guardado até ele pedir de novo.
        nucleo.autorizar_volta(&pedidos[0].id).unwrap();
        assert!(nucleo.pedidos_de_volta()[0].autorizado);
        assert!(
            nucleo.autorizar_volta(&pedidos[0].id).is_err(),
            "autorização decidida duas vezes"
        );
        let aceita = nucleo
            .identificar("pc2", "20231234", "", Como::Pedido)
            .unwrap();
        assert_eq!(
            (aceita["nome"].as_str(), aceita["aceito"].as_bool()),
            (Some("Ana Lima"), Some(true))
        );
        let troca = eventos(&nucleo)
            .into_iter()
            .find(|e| e.tipo == "troca_de_computador")
            .unwrap();
        assert!(
            troca.descricao.contains("autorização do professor"),
            "{}",
            troca.descricao
        );
        let p = nucleo
            .banco
            .participacao(&sessao, "20231234")
            .unwrap()
            .unwrap();
        assert_eq!(
            (p.estado.as_str(), p.maquina_id.as_str()),
            (estado_participacao::EM_ANDAMENTO, "pc2")
        );
        assert_eq!(
            nucleo
                .banco
                .participante(&sessao, "pc1")
                .unwrap()
                .unwrap()
                .matricula
                .as_deref(),
            Some("")
        );
        assert_eq!(nucleo.maquinas["pc1"].recusada.as_deref(), Some("20231234"));
        assert!(nucleo.pedidos_de_volta().is_empty());
        let _ = std::fs::remove_dir_all(pasta);
    }

    /// Erro ao ler o registro das participações nunca deixa entrar.
    #[test]
    fn erro_no_banco_nao_deixa_entrar() {
        let (mut nucleo, pasta) = nucleo("erro-banco");
        let outra = rusqlite::Connection::open(pasta.join("atalaia.db")).unwrap();
        outra.execute_batch("DROP TABLE participacoes").unwrap();
        let resposta = nucleo
            .identificar("pc1", "20231234", "", Como::Pedido)
            .unwrap();
        assert_eq!(resposta["recusado"], true);
        assert!(resposta.get("aceito").is_none());
        assert_eq!(
            resposta["motivo"],
            "Não foi possível conferir sua matrícula agora. Chame o professor."
        );
        let sessao = nucleo.sessao.clone().unwrap().id;
        assert!(
            nucleo
                .banco
                .participante(&sessao, "pc1")
                .unwrap()
                .is_none_or(|p| p.matricula.is_none())
        );
        assert!(
            nucleo
                .identificar_pelo_professor("pc2", "20231234", "")
                .is_err()
        );
        let _ = std::fs::remove_dir_all(pasta);
    }
}
