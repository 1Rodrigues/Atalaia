//! Núcleo do agente: mantém a linha com o painel e, SOMENTE enquanto houver avaliação em
//! andamento, liga os detectores. Fora de uma avaliação nada é observado: só a conexão fica de pé.

use crate::canal::{Canal, Ouvinte};
use crate::detectores::processos::InfoProcesso;
use crate::detectores::{Contexto, Detector, Emissor};
use crate::estado::{self, Config};
use crate::fila::Fila;
use crate::plataforma;
use crate::politica::Politica;
use crate::protocolo::{relogio, ALERTA, AVISO, INFO};
use atalaia_sessao::ParaTela;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

pub const VERSAO: &str = env!("CARGO_PKG_VERSION");

struct Ativa {
    id: String,
    limite: f64,
    /// Desde quando (na régua do painel) a avaliação está pausada. Pausada, o prazo não corre
    /// e os detectores seguem ligados.
    pausada_desde: Option<f64>,
    bruta: Value,
    politica: Arc<RwLock<Arc<Politica>>>,
    emissor: Emissor,
    detectores: Vec<Box<dyn Detector>>,
    parar: Arc<AtomicBool>,
    usuario_informado: Option<String>,
}

pub struct Nucleo {
    pub cfg: Config,
    pub fila: Arc<Fila>,
    pub parar: Arc<AtomicBool>,
    sessao: Mutex<Option<Ativa>>,
    desvio: Arc<AtomicU64>,
    motivo_parada: Mutex<String>,
    pendentes: Arc<Mutex<Vec<Value>>>,
    /// Texto da tela bloqueada pelo professor (`bloquear_tela`), se estiver bloqueada.
    tela_bloqueada: Mutex<Option<String>>,
    sem_painel_desde: Mutex<Option<Instant>>,
    conectado: AtomicBool,
}

impl Nucleo {
    pub fn novo(cfg: Config) -> Arc<Nucleo> {
        let fila = Arc::new(Fila::abrir(estado::pasta().join("fila")));
        Arc::new(Nucleo {
            cfg, fila, parar: Arc::new(AtomicBool::new(false)), sessao: Mutex::new(None),
            desvio: Arc::new(AtomicU64::new(0f64.to_bits())), motivo_parada: Mutex::new(String::new()),
            pendentes: Arc::new(Mutex::new(Vec::new())), tela_bloqueada: Mutex::new(None), sem_painel_desde: Mutex::new(None), conectado: AtomicBool::new(false),
        })
    }

    fn desvio(&self) -> f64 {
        f64::from_bits(self.desvio.load(Ordering::Relaxed))
    }

    /// Hora de agora na régua do painel.
    fn agora(&self) -> f64 {
        relogio() + self.desvio()
    }

    fn emissor(&self) -> Option<Emissor> {
        self.sessao.lock().unwrap().as_ref().map(|s| s.emissor.clone())
    }

    /// Anota uma ocorrência do próprio núcleo. Fora de avaliação, não anota nada.
    pub fn emitir(&self, tipo: &str, gravidade: &str, descricao: &str, detalhes: Value) {
        if let Some(emissor) = self.emissor() {
            emissor.emitir(tipo, gravidade, descricao, detalhes);
        }
    }

    pub fn em_sessao(&self) -> bool {
        self.sessao.lock().unwrap().is_some()
    }

    /// Pede a parada do agente, guardando o motivo para a despedida e para a retomada.
    pub fn pedir_parada(&self, motivo: &str) {
        *self.motivo_parada.lock().unwrap() = motivo.to_string();
        self.parar.store(true, Ordering::Release);
    }

    // ---------------------------------------------------------------- sessão
    fn aplicar_sessao(&self, sessao: Option<&Value>) {
        let mut atual = self.sessao.lock().unwrap();
        match sessao {
            Some(nova) => {
                let id = nova["id"].as_str().unwrap_or("").to_string();
                if id.is_empty() {
                    return;
                }
                if let Some(ativa) = atual.as_mut() {
                    if ativa.id == id {
                        // Mesma sessão: as regras, o prazo ou a pausa podem ter mudado.
                        if ativa.bruta != *nova {
                            let pausa = pausa_apos(ativa.pausada_desde, nova, self.agora());
                            match (ativa.pausada_desde.is_some(), pausa.is_some()) {
                                (false, true) => estado::registrar(&format!("sessão {id} pausada pelo professor")),
                                (true, false) => estado::registrar(&format!("sessão {id} retomada pelo professor")),
                                _ => {}
                            }
                            if ativa.bruta["politica"] != nova["politica"] {
                                *ativa.politica.write().unwrap() = Arc::new(Politica::do_painel(&nova["politica"]));
                            }
                            ativa.pausada_desde = pausa;
                            ativa.limite = nova["limite"].as_f64().unwrap_or(ativa.limite);
                            ativa.bruta = nova.clone();
                            estado::gravar_sessao(nova, self.desvio(), pausa);
                            self.mostrar_na_tela(ativa);
                        }
                        return;
                    }
                    Self::encerrar(atual.take());
                }
                let pausa = pausa_apos(None, nova, self.agora());
                *self.tela_bloqueada.lock().unwrap() = None;
                let ativa = self.iniciar(nova, false, pausa);
                self.mostrar_na_tela(&ativa);
                *atual = Some(ativa);
            }
            None => Self::encerrar(atual.take()),
        }
    }

    fn iniciar(&self, sessao: &Value, retomada: bool, pausada_desde: Option<f64>) -> Ativa {
        let id = sessao["id"].as_str().unwrap_or("").to_string();
        estado::gravar_sessao(sessao, self.desvio(), pausada_desde);
        let politica = Arc::new(RwLock::new(Arc::new(Politica::do_painel(&sessao["politica"]))));
        let emissor = Emissor::novo(self.fila.clone(), &id, self.desvio.clone()).com_politica(politica.clone());
        let parar = Arc::new(AtomicBool::new(false));
        if !retomada {
            emissor.emitir("monitoramento_iniciado", INFO,
                &format!("Monitoramento iniciado ({}, agente {VERSAO})", plataforma::descricao_do_sistema()),
                json!({"usuario": plataforma::usuario_logado(), "agente": VERSAO}));
        }
        estado::registrar(&format!("sessão {id} {} nesta máquina", if retomada { "retomada" } else { "iniciada" }));
        let mut detectores = plataforma::detectores();
        let mut ligados = Vec::new();
        for mut detector in detectores.drain(..) {
            let contexto = Contexto { emissor: emissor.clone(), politica: politica.clone(), parar: parar.clone(), retomada };
            estado::registrar(&format!("ligando o detector de {}", detector.nome()));
            match detector.iniciar(contexto) {
                Ok(()) => ligados.push(detector),
                // Um detector com defeito não derruba os outros.
                Err(erro) => emissor.emitir("detector_indisponivel", AVISO,
                    &format!("Detector de {} indisponível nesta máquina: {erro}", detector.nome()),
                    json!({"detector": detector.nome()})),
            }
        }
        Ativa { id, limite: sessao["limite"].as_f64().unwrap_or(f64::MAX), pausada_desde, bruta: sessao.clone(), politica, emissor,
                detectores: ligados, parar, usuario_informado: None }
    }

    /// O app do aluno mostra a sessão e cobre a tela na pausa ou no bloqueio do professor.
    fn mostrar_na_tela(&self, ativa: &Ativa) {
        let pausada = ativa.pausada_desde.is_some();
        plataforma::para_tela(&tela_da_sessao(&ativa.bruta, if pausada { "pausada" } else { "iniciada" }));
        let professor = self.tela_bloqueada.lock().unwrap().clone();
        plataforma::para_tela(&match (pausada, professor) {
            (true, _) => ParaTela::BloquearTela { bloquear: true, texto: "Avaliação pausada".into() },
            (false, Some(texto)) => ParaTela::BloquearTela { bloquear: true, texto },
            (false, None) => ParaTela::BloquearTela { bloquear: false, texto: String::new() },
        });
    }

    fn encerrar(ativa: Option<Ativa>) {
        let Some(mut ativa) = ativa else { return };
        plataforma::para_tela(&tela_da_sessao(&ativa.bruta, "encerrada"));
        ativa.emissor.emitir("monitoramento_encerrado", INFO, "Monitoramento encerrado nesta máquina", json!({}));
        ativa.parar.store(true, Ordering::Release);
        for detector in ativa.detectores.iter_mut() {
            detector.parar();
        }
        estado::limpar_sessao();
    }

    /// Ao ligar: havia avaliação em curso? Então o agente esteve fora — por quanto tempo e por quê.
    fn conferir_retomada(&self) {
        let Some((sessao, desvio, pausada_desde)) = estado::ler_sessao() else { return };
        self.desvio.store(desvio.to_bits(), Ordering::Relaxed);
        let pulso = estado::ler_pulso("nucleo");
        let pausa = pausa_apos(pausada_desde, &sessao, self.agora());
        let ativa = self.iniciar(&sessao, true, pausa);
        self.mostrar_na_tela(&ativa);
        if let Some(pulso) = pulso {
            let parado = relogio() - pulso["ts"].as_f64().unwrap_or_else(relogio);
            // Qualquer partida do núcleo com avaliação em curso quer dizer que ele esteve fora,
            // mesmo que o Windows o tenha reerguido em menos de um segundo.
            if parado > 0.0 {
                let reiniciou = (plataforma::ligado_em() - pulso["ligado_em"].as_f64().unwrap_or(0.0)).abs() > 30.0;
                let ordem = pulso["motivo"].as_str().unwrap_or("");
                let (motivo, frase) = match (reiniciou, ordem) {
                    (true, "desligando") => ("reinicio", "Computador foi desligado ou reiniciado durante a avaliação"),
                    (true, _) => ("energia", "Computador desligou de repente durante a avaliação (queda de energia, botão ou reinício forçado)"),
                    (false, "parada") => ("parada", "Serviço do agente foi parado por um administrador"),
                    (false, "desligando") => ("reinicio", "Computador começou a desligar e o agente foi reiniciado"),
                    (false, _) => ("encerrado", "Agente foi encerrado à força"),
                };
                ativa.emissor.emitir("agente_retomado", ALERTA,
                    &format!("{frase}: ficou fora do ar por {} s", parado.ceil() as i64),
                    json!({"segundos": parado.ceil() as i64, "motivo": motivo,
                           "desde": pulso["ts"].as_f64().map(|t| t + desvio)}));
            }
        }
        *self.sessao.lock().unwrap() = Some(ativa);
    }

    // ---------------------------------------------------------------- ronda
    fn ronda(&self) {
        let mut ultimo_pulso = Instant::now() - Duration::from_secs(5);
        let mut relogio_antes = relogio();
        let mut acordado_antes = plataforma::tempo_acordado_ms();
        let mut total_antes = plataforma::tempo_total_ms();
        while !self.parar.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(500));
            let (agora, acordado, total) = (relogio(), plataforma::tempo_acordado_ms(), plataforma::tempo_total_ms());
            let passou_acordado = acordado.saturating_sub(acordado_antes) as f64 / 1000.0;
            let passou_total = total.saturating_sub(total_antes) as f64 / 1000.0;
            let passou_relogio = agora - relogio_antes;
            (relogio_antes, acordado_antes, total_antes) = (agora, acordado, total);

            if passou_total - passou_acordado > 5.0 {
                self.emitir("maquina_suspensa", ALERTA,
                    &format!("Computador ficou em suspensão ou hibernação por {} s", (passou_total - passou_acordado).round() as i64),
                    json!({"segundos": (passou_total - passou_acordado).round() as i64}));
            } else if passou_acordado > 4.0 {
                // O laço roda a cada 0,5 s. Um intervalo de vários segundos com a máquina acordada
                // significa que o processo ficou congelado (suspenso por outro programa).
                self.emitir("agente_suspenso", ALERTA,
                    &format!("Agente ficou congelado por {} s (processo suspenso)", passou_acordado.round() as i64),
                    json!({"segundos": passou_acordado.round() as i64}));
            }
            let salto = passou_relogio - passou_total;
            if salto.abs() > 3.0 {
                // O relógio do sistema foi mexido. Corrige o desvio para que as horas dos eventos
                // continuem na régua do painel, e registra.
                let corrigido = self.desvio() - salto;
                self.desvio.store(corrigido.to_bits(), Ordering::Relaxed);
                self.emitir("relogio_alterado", ALERTA,
                    &format!("Relógio do computador foi {} em {} s", if salto > 0.0 { "adiantado" } else { "atrasado" }, salto.abs().round() as i64),
                    json!({"segundos": salto.round() as i64}));
                if let Some(ativa) = self.sessao.lock().unwrap().as_ref() {
                    estado::gravar_sessao(&ativa.bruta, corrigido, ativa.pausada_desde);
                }
            }

            if ultimo_pulso.elapsed() >= Duration::from_secs(1) {
                ultimo_pulso = Instant::now();
                estado::carimbar_pulso("nucleo", None);
                if estado::em_manutencao() {
                    self.emitir("agente_interrompido", ALERTA,
                        "Agente em manutenção ou desinstalação pelo administrador", json!({}));
                    self.pedir_parada("manutenção ou desinstalação pelo administrador");
                    break;
                }
                self.conferir_prazo_e_usuario();
                if let Some(emissor) = self.emissor() {
                    plataforma::conferir_parceiro("vigia", Some(&emissor));
                } else {
                    plataforma::conferir_parceiro("vigia", None);
                }
            }
        }
    }

    fn conferir_prazo_e_usuario(&self) {
        let mut atual = self.sessao.lock().unwrap();
        let Some(ativa) = atual.as_mut() else { return };
        let agora = self.agora();
        if agora > estado::prazo_efetivo(ativa.limite, ativa.pausada_desde, agora) {
            // Fusível de privacidade: sem painel para encerrar, o agente para sozinho no prazo.
            // Pausada, a avaliação não gasta tempo (até `estado::TETO_PAUSA`).
            Self::encerrar(atual.take());
            return;
        }
        // O usuário logado é a matrícula do estudante, a menos que o agente já esteja com um
        // aluno identificado neste login (reconexão, núcleo reiniciado): aí continua com ele.
        let usuario = plataforma::usuario_logado();
        if let (true, Some(login)) = (usuario != ativa.usuario_informado, usuario.as_deref()) {
            ativa.usuario_informado = usuario.clone();
            let guardado = estado::ler_aluno();
            let mensagem = estado::identificacao(guardado.as_ref(), &ativa.id, login, &plataforma::momento_da_sessao());
            if mensagem["retomada"] == false && mensagem["matricula"] == login && parece_matricula(login) {
                estado::guardar_aluno(login, estado::situacao::ENVIADA);
            }
            self.pendentes.lock().unwrap().push(mensagem);
        }
    }

    /// Roda até mandarem parar. `apos_iniciar` é chamado quando o agente está pronto (o serviço
    /// do Windows usa isso para avisar o gerenciador de serviços).
    pub fn rodar(self: &Arc<Nucleo>) -> Result<(), String> {
        let canal = Canal::novo(self.cfg.clone(), self.fila.clone(), self.parar.clone())?;
        estado::registrar(&format!("núcleo {VERSAO} no ar ({})", plataforma::descricao_do_sistema()));
        self.conferir_retomada();
        // Sem avaliação em curso, nenhuma política de navegador pode ter ficado para trás.
        if self.sessao.lock().unwrap().is_none() {
            crate::navegadores::desfazer_restos();
        }
        estado::carimbar_pulso("nucleo", None);
        let eu = self.clone();
        let linha = std::thread::Builder::new().name("canal".into())
            .spawn(move || canal.rodar(&*eu)).map_err(|e| e.to_string())?;
        self.ronda();
        // Parada ordenada: registra o motivo, dá ao canal a chance de entregar e se despedir.
        let motivo = self.motivo_parada.lock().unwrap().clone();
        estado::registrar(&format!("núcleo parando: {motivo}"));
        self.emitir("agente_parando", ALERTA, &format!("Agente está saindo do ar: {}",
            if motivo.is_empty() { "parada pedida" } else { &motivo }), json!({}));
        let _ = linha.join();
        let ordem = if motivo.contains("deslig") { "desligando" } else if motivo.contains("manuten") { "manutencao" } else { "parada" };
        estado::carimbar_pulso("nucleo", Some(ordem));
        if let Some(ativa) = self.sessao.lock().unwrap().as_mut() {
            ativa.parar.store(true, Ordering::Release);
            for detector in ativa.detectores.iter_mut() {
                detector.parar();
            }
        }
        Ok(())
    }
}

impl Nucleo {
    fn app_aberto(&self) -> Value {
        if plataforma::auxiliar_presente() {
            json!({"ok": true})
        } else {
            json!({"ok": false, "erro": "o app do aluno não está aberto nesta máquina"})
        }
    }

    fn para_o_app(&self, novidade: ParaTela) -> Value {
        plataforma::para_tela(&novidade);
        self.app_aberto()
    }

    /// Comando `encerrar` do professor: só um programa do estudante logado.
    fn encerrar_programa(&self, pedido: &Value) -> Value {
        let falha = |erro: &str| json!({"ok": false, "erro": erro});
        let Some(pid) = pedido["pid"].as_u64().and_then(|p| u32::try_from(p).ok()).filter(|p| *p > 0) else {
            return falha("pid inválido");
        };
        let Some(programa) = plataforma::info_processo(pid) else {
            return falha("programa não encontrado (já foi fechado?)");
        };
        let proprio = std::env::current_exe().ok();
        if let Err(erro) = pode_encerrar(&programa, plataforma::usuario_logado().as_deref(), proprio.as_deref()) {
            return falha(erro);
        }
        if !plataforma::encerrar_processo(pid) {
            return falha("o sistema não deixou encerrar o programa");
        }
        estado::registrar(&format!("programa {} (pid {pid}) encerrado a pedido do professor", programa.nome));
        self.emitir("processo_encerrado", INFO, &format!("Programa encerrado pelo professor: {}", programa.nome),
                    json!({"programa": programa.nome, "pid": pid, "motivo": "professor"}));
        json!({"ok": true})
    }
}

/// Matrícula do SUAP (só dígitos), não uma conta genérica do laboratório.
fn parece_matricula(texto: &str) -> bool {
    (4..=20).contains(&texto.len()) && texto.bytes().all(|b| b.is_ascii_digit())
}

/// O que o app do aluno mostra da sessão. A central manda o nome da avaliação em `nome`.
fn tela_da_sessao(bruta: &Value, estado: &str) -> ParaTela {
    let texto = |campo: &str| bruta[campo].as_str().unwrap_or("").to_string();
    ParaTela::Sessao { estado: estado.to_string(), disciplina: texto("nome"), turma: texto("turma"), professor: texto("professor"),
                       inicio: bruta["inicio"].as_f64().unwrap_or_default(), limite: bruta["limite"].as_f64(),
                       permitidos: atalaia_sessao::mensagens::sites_permitidos(&bruta["politica"]["sites_permitidos"]) }
}

/// O professor só encerra programa do estudante: nada do sistema, de outra conta ou do agente.
fn pode_encerrar(p: &InfoProcesso, logado: Option<&str>, proprio: Option<&std::path::Path>) -> Result<(), &'static str> {
    let do_agente = p.pid == std::process::id()
        || proprio.zip(p.caminho.as_deref()).is_some_and(|(eu, caminho)| std::path::Path::new(caminho) == eu);
    if do_agente {
        return Err("o Atalaia não pode ser encerrado pelo painel");
    }
    if p.de_sistema {
        return Err("programa do sistema: só programas do estudante podem ser encerrados");
    }
    let sem_dominio = |u: &str| u.rsplit('\\').next().unwrap_or(u).to_lowercase();
    match (p.usuario.as_deref(), logado) {
        (Some(dono), Some(logado)) if sem_dominio(dono) == sem_dominio(logado) => Ok(()),
        _ => Err("o programa não é do estudante logado"),
    }
}

/// Desde quando a sessão está pausada depois de receber `sessao`. A central manda
/// `pausada: true` com o `estado` ainda `iniciada`; um painel que não conhece o campo nunca pausa.
/// Uma pausa já em curso mantém o início, para o prazo não andar de novo a cada reenvio.
fn pausa_apos(anterior: Option<f64>, sessao: &Value, agora: f64) -> Option<f64> {
    if sessao["pausada"].as_bool() == Some(true) { Some(anterior.unwrap_or(agora)) } else { None }
}

impl Ouvinte for Nucleo {
    fn bemvindo(&self, hora_painel: f64, sessao: Option<&Value>) {
        self.desvio.store((hora_painel - relogio()).to_bits(), Ordering::Relaxed);
        self.conectado.store(true, Ordering::Release);
        self.aplicar_sessao(sessao);
        if let Some(desde) = self.sem_painel_desde.lock().unwrap().take() {
            self.emitir("painel_reencontrado", INFO,
                &format!("Contato com o painel restabelecido após {} s", desde.elapsed().as_secs()),
                json!({"segundos": desde.elapsed().as_secs()}));
        }
        if let Some(ativa) = self.sessao.lock().unwrap().as_mut() {
            ativa.usuario_informado = None;          // reapresenta o estudante ao painel
        }
    }

    fn sessao(&self, sessao: Option<&Value>) {
        self.aplicar_sessao(sessao);
    }

    fn comando(&self, pedido: &Value) -> Option<Value> {
        if !self.em_sessao() {
            return Some(json!({"ok": false, "erro": "não há avaliação em andamento nesta máquina"}));
        }
        Some(match pedido["acao"].as_str() {
            Some("processos") => {
                let lista: Vec<Value> = plataforma::listar_processos().into_iter()
                    .filter(|p| !p.de_sistema)
                    .map(|p| json!({"pid": p.pid, "nome": p.nome, "usuario": p.usuario,
                                    "memoria_mb": plataforma::memoria_mb(p.pid)})).collect();
                json!({"ok": true, "processos": lista})
            }
            Some("encerrar") => self.encerrar_programa(pedido),
            Some("mensagem") => {
                let texto: String = pedido["texto"].as_str().unwrap_or("").trim().chars().take(2000).collect();
                if texto.is_empty() {
                    return Some(json!({"ok": false, "erro": "mensagem vazia"}));
                }
                let de: String = pedido["de"].as_str().unwrap_or("").chars().take(120).collect();
                self.para_o_app(ParaTela::Mensagem { texto, de })
            }
            Some("bloquear_tela") => {
                let bloquear = pedido["bloquear"].as_bool().unwrap_or(true);
                let texto: String = pedido["texto"].as_str().unwrap_or("").chars().take(500).collect();
                *self.tela_bloqueada.lock().unwrap() = bloquear.then_some(texto);
                if let Some(ativa) = self.sessao.lock().unwrap().as_ref() {
                    self.mostrar_na_tela(ativa);
                }
                self.app_aberto()
            }
            Some("chamado_atendido") => self.para_o_app(ParaTela::ChamadoAtendido),
            Some("captura") if self.sessao.lock().unwrap().as_ref()
                .is_some_and(|s| s.bruta["politica"]["permitir_captura"] == false) => {
                json!({"ok": false, "erro": "captura desativada nas regras desta avaliação"})
            }
            Some(acao @ ("captura" | "abas" | "fechar_aba")) => {
                // Precisa da sessão do aluno: a resposta vem depois, sem segurar a conversa com a central.
                let mut pedido_app = json!({"acao": acao});
                match acao {
                    "captura" => pedido_app["largura_max"] = json!(pedido["largura_max"].as_u64().unwrap_or(1600)),
                    "fechar_aba" => {
                        pedido_app["pid"] = pedido["pid"].clone();
                        pedido_app["titulo"] = pedido["titulo"].clone();
                    }
                    _ => {}
                }
                let (pendentes, id, emissor) = (self.pendentes.clone(), pedido["id"].clone(), self.emissor());
                let acao = acao.to_string();
                let espera = Duration::from_secs(if acao == "captura" { 55 } else { 10 });
                plataforma::pedir_a_sessao(pedido_app, espera, Box::new(move |mut resposta| {
                    if acao == "fechar_aba" && resposta["ok"] == true {
                        if let Some(emissor) = emissor {
                            let dominio = resposta["dominio"].as_str().map(str::to_string);
                            let programa = resposta["programa"].as_str().unwrap_or("navegador").to_string();
                            emissor.emitir("aba_fechada", ALERTA,
                                &format!("Aba fechada pelo professor: {} ({programa})", dominio.as_deref().unwrap_or("site")),
                                json!({"dominio": dominio, "programa": programa, "pid": resposta["pid"], "motivo": "professor"}));
                        }
                    }
                    if let Some(objeto) = resposta.as_object_mut() {
                        objeto.remove("id");
                    }
                    resposta["t"] = json!("resposta");
                    resposta["id"] = id;
                    pendentes.lock().unwrap().push(resposta);
                }));
                return None;
            }
            _ => json!({"ok": false, "erro": "comando desconhecido"}),
        })
    }

    fn caiu(&self, tentou_conectar: bool) {
        self.conectado.store(false, Ordering::Release);
        let mut desde = self.sem_painel_desde.lock().unwrap();
        if desde.is_none() {
            *desde = Some(Instant::now());
            let rede = if plataforma::rede_ativa() { "com rede ativa" } else { "sem rede" };
            self.emitir("painel_inacessivel", AVISO, &format!("Perdeu contato com o painel (máquina {rede})"),
                        json!({"rede": plataforma::rede_ativa(), "chegou_a_conectar": tentou_conectar}));
        }
    }

    fn painel_falso(&self, endereco: &str) {
        if let Some(emissor) = self.emissor() {
            emissor.emitir_espacado("painel_falso", Duration::from_secs(60), "painel_falso", AVISO,
                &format!("Um computador em {endereco} tentou se passar pelo painel (certificado diferente)"),
                json!({"endereco": endereco}));
        }
    }

    fn aluno(&self, dados: &Value) {
        if !self.em_sessao() {
            return;
        }
        match estado::aluno_da_resposta(dados) {
            estado::Guardar::Aluno(matricula, situacao) => estado::guardar_aluno(&matricula, situacao),
            estado::Guardar::Esquecer => estado::esquecer_aluno(),
            estado::Guardar::Manter => {}
        }
        // Resposta à identificação (aceita, recusada ou à espera do professor): o mesmo formato
        // vai para o app.
        if let Some(novidade @ (ParaTela::Aluno { .. } | ParaTela::AlunoRecusado { .. } | ParaTela::AlunoAguardando { .. }))
            = ParaTela::de_json(dados) {
            plataforma::para_tela(&novidade);
        }
    }

    fn resumo(&self) -> Value {
        // Segura o estado até terminar a leitura: o encerramento não pode atravessar a coleta.
        let sessao = self.sessao.lock().unwrap();
        let em_sessao = sessao.is_some();
        let usuario = em_sessao.then(plataforma::usuario_logado).flatten();
        let janela = em_sessao.then(plataforma::janela_em_foco).flatten();
        json!({"usuario": usuario, "em_sessao": em_sessao,
               "auxiliar": plataforma::auxiliar_presente(), "fila": self.fila.tamanho(), "agente": VERSAO,
               "janela": janela})
    }

    fn pendentes(&self) -> Vec<Value> {
        std::mem::take(&mut *self.pendentes.lock().unwrap())
    }

    fn apresentacao(&self) -> Value {
        json!({"hostname": plataforma::nome_do_computador(), "so": plataforma::descricao_do_sistema(),
               "versao": VERSAO,
               // O aperto de mão só identifica a máquina. A identificação do aluno vai após a sessão.
               "usuario": Value::Null,
               "local": self.cfg.local_valor(), "recursos": crate::protocolo::recursos()})
    }

    fn despedida(&self) -> String {
        self.motivo_parada.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn pausa_pelo_campo_da_central() {
        let pausada = json!({"id": "s1", "limite": 1000.0, "pausada": true});
        let rodando = json!({"id": "s1", "limite": 1600.0, "pausada": false});
        let antiga = json!({"id": "s1", "limite": 1000.0});          // painel Python
        assert_eq!(pausa_apos(None, &pausada, 900.0), Some(900.0));
        // Reenvio da sessão pausada (reconexão, regras novas) não reinicia a contagem.
        assert_eq!(pausa_apos(Some(900.0), &pausada, 1200.0), Some(900.0));
        assert_eq!(pausa_apos(Some(900.0), &rodando, 1500.0), None);
        assert_eq!(pausa_apos(None, &antiga, 900.0), None);
        assert_eq!(pausa_apos(Some(900.0), &antiga, 900.0), None);
    }

    #[test]
    fn pausa_que_atravessa_o_limite_nao_encerra() {
        // Faltavam 100 s; a pausa durou 20 min. Na retomada, a central soma a pausa ao limite.
        let sessao = json!({"id": "s1", "limite": 1000.0, "pausada": true});
        let desde = pausa_apos(None, &sessao, 900.0);
        let agora = 900.0 + 1200.0;
        assert!(agora <= estado::prazo_efetivo(1000.0, desde, agora));
        let retomada = json!({"id": "s1", "limite": 1000.0 + 1200.0, "pausada": false});
        let desde = pausa_apos(desde, &retomada, agora);
        assert!(agora <= estado::prazo_efetivo(2200.0, desde, agora));
        assert!(agora + 101.0 > estado::prazo_efetivo(2200.0, desde, agora + 101.0));
    }

    fn programa(pid: u32, usuario: Option<&str>, de_sistema: bool, caminho: Option<&str>) -> InfoProcesso {
        InfoProcesso { pid, nome: "x".into(), usuario: usuario.map(str::to_string), de_sistema,
                       caminho: caminho.map(str::to_string), ..Default::default() }
    }

    #[test]
    fn professor_so_encerra_programa_do_estudante() {
        let eu = std::path::Path::new(r"C:\Program Files\Atalaia\atalaia-agente.exe");
        assert!(pode_encerrar(&programa(4242, Some("20231234"), false, None), Some("20231234"), Some(eu)).is_ok());
        // Nome com domínio e caixa diferente é a mesma conta.
        assert!(pode_encerrar(&programa(4242, Some("ALUNO"), false, None), Some(r"IFRN\aluno"), Some(eu)).is_ok());
        assert!(pode_encerrar(&programa(4242, Some("outro"), false, None), Some("20231234"), Some(eu)).is_err());
        assert!(pode_encerrar(&programa(4242, None, false, None), Some("20231234"), Some(eu)).is_err());
        assert!(pode_encerrar(&programa(4242, Some("20231234"), false, None), None, Some(eu)).is_err());
        assert!(pode_encerrar(&programa(4, Some("SYSTEM"), true, None), Some("SYSTEM"), Some(eu)).is_err());
        // O auxiliar roda com a conta do estudante, mas é o próprio agente.
        let auxiliar = programa(4243, Some("20231234"), false, Some(r"C:\Program Files\Atalaia\atalaia-agente.exe"));
        assert!(pode_encerrar(&auxiliar, Some("20231234"), Some(eu)).is_err());
        assert!(pode_encerrar(&programa(std::process::id(), Some("20231234"), false, None), Some("20231234"), None).is_err());
    }
}
