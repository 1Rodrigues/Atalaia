//! Detectores: cada um vigia um assunto (processos, rede, extensões...) e só existe durante a
//! avaliação. São criados no início da sessão e destruídos no fim; fora dela nada é observado.

pub mod extensoes;
pub mod processos;

use crate::fila::Fila;
use crate::politica::Politica;
use crate::protocolo::{novo_evento, relogio};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

/// Por onde os detectores registram o que viram. Cada evento vai direto para a fila em disco.
#[derive(Clone)]
pub struct Emissor {
    fila: Arc<Fila>,
    sessao_id: Arc<str>,
    desvio: Arc<AtomicU64>,
    recentes: Arc<Mutex<HashMap<String, Instant>>>,
    /// Política da sessão: o que os interruptores de "Detecções" desligam não é registrado.
    politica: Option<Arc<RwLock<Arc<Politica>>>>,
}

impl Emissor {
    pub fn novo(fila: Arc<Fila>, sessao_id: &str, desvio: Arc<AtomicU64>) -> Emissor {
        Emissor { fila, sessao_id: sessao_id.into(), desvio, recentes: Arc::new(Mutex::new(HashMap::new())), politica: None }
    }

    /// Passa a respeitar os interruptores de "Detecções" da política (que pode mudar na sessão).
    pub fn com_politica(mut self, politica: Arc<RwLock<Arc<Politica>>>) -> Emissor {
        self.politica = Some(politica);
        self
    }

    fn permite(&self, tipo: &str, detalhes: &Value) -> bool {
        self.politica.as_ref().map_or(true, |p| p.read().unwrap().permite(tipo, detalhes))
    }

    /// Hora acertada pelo relógio do painel (todas as máquinas na mesma régua).
    pub fn agora(&self) -> f64 {
        relogio() + f64::from_bits(self.desvio.load(Ordering::Relaxed))
    }

    pub fn emitir(&self, tipo: &str, gravidade: &str, descricao: &str, detalhes: Value) {
        self.emitir_em(self.agora(), tipo, gravidade, descricao, detalhes);
    }

    pub fn emitir_em(&self, ts: f64, tipo: &str, gravidade: &str, descricao: &str, detalhes: Value) {
        if !self.permite(tipo, &detalhes) {
            return;
        }
        self.fila.adicionar(&novo_evento(&self.sessao_id, ts, tipo, gravidade, descricao, detalhes));
    }

    /// Emite no máximo uma vez a cada `intervalo` para a mesma chave (evita enxurrada quando um
    /// navegador abre dez processos ou repete a mesma consulta). Devolve se emitiu.
    pub fn emitir_espacado(&self, chave: &str, intervalo: Duration, tipo: &str, gravidade: &str,
                           descricao: &str, detalhes: Value) -> bool {
        if !self.permite(tipo, &detalhes) {
            return false;
        }
        {
            let mut recentes = self.recentes.lock().unwrap();
            if let Some(quando) = recentes.get(chave) {
                if quando.elapsed() < intervalo {
                    return false;
                }
            }
            if recentes.len() > 4000 {
                recentes.retain(|_, quando| quando.elapsed() < Duration::from_secs(600));
            }
            recentes.insert(chave.to_string(), Instant::now());
        }
        self.emitir(tipo, gravidade, descricao, detalhes);
        true
    }
}

/// O que um detector recebe ao ser ligado.
#[derive(Clone)]
pub struct Contexto {
    pub emissor: Emissor,
    /// Regras da sessão; o professor pode trocá-las no meio da avaliação.
    pub politica: Arc<RwLock<Arc<Politica>>>,
    /// Levantada no fim da sessão: as threads do detector devem sair.
    pub parar: Arc<AtomicBool>,
    /// Verdadeiro quando o agente caiu e voltou no meio da avaliação (reconferência, não início).
    pub retomada: bool,
}

impl Contexto {
    pub fn politica(&self) -> Arc<Politica> {
        self.politica.read().unwrap().clone()
    }

    pub fn parando(&self) -> bool {
        self.parar.load(Ordering::Acquire)
    }

    /// Dorme em passos curtos; devolve falso se a sessão acabou no meio.
    pub fn dormir(&self, tempo: Duration) -> bool {
        let fim = Instant::now() + tempo;
        while Instant::now() < fim {
            if self.parando() {
                return false;
            }
            std::thread::sleep(Duration::from_millis(100).min(fim.saturating_duration_since(Instant::now())));
        }
        !self.parando()
    }
}

pub trait Detector: Send {
    fn nome(&self) -> &'static str;
    /// Liga o detector. Erro = indisponível nesta máquina (os outros seguem).
    fn iniciar(&mut self, contexto: Contexto) -> Result<(), String>;
    /// Fim da sessão: solta recursos e esquece o que viu.
    fn parar(&mut self);
}

/// Detector que é só uma thread com um laço (a maioria).
pub struct EmThread {
    nome: &'static str,
    corpo: Option<Box<dyn FnOnce(Contexto) + Send>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl EmThread {
    pub fn novo(nome: &'static str, corpo: impl FnOnce(Contexto) + Send + 'static) -> Box<dyn Detector> {
        Box::new(EmThread { nome, corpo: Some(Box::new(corpo)), thread: None })
    }
}

impl Detector for EmThread {
    fn nome(&self) -> &'static str {
        self.nome
    }

    fn iniciar(&mut self, contexto: Contexto) -> Result<(), String> {
        let corpo = self.corpo.take().ok_or("detector já iniciado")?;
        self.thread = Some(std::thread::Builder::new().name(self.nome.into()).stack_size(256 * 1024)
            .spawn(move || corpo(contexto)).map_err(|e| e.to_string())?);
        Ok(())
    }

    fn parar(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
