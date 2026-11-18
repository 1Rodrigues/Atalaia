//! Atalaia — painel do professor (protótipo de interface).
//! Tudo é simulado: cada ação só altera a `Sala` em memória e mostra um toast.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[path = "../../../ui/janela.rs"]
mod janela;
mod cenas;
mod visao;

slint::include_modules!();

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use atalaia_core::{Demo, FaseSessao, ModoTransmissao, Sala, Severidade, Turma, suap};
use chrono::{Datelike, Local, Timelike};
use slint::{ComponentHandle, Model, ModelRc, Timer, TimerMode, VecModel};

use visao::{Modelos, Visao, alvos, atualizar, cod_severidade, turma_ui};

const TOAST_MS: i32 = 4000;
const TOAST_CRITICO_MS: i32 = 7000;
const TOAST_SAIDA_MS: i32 = 400;
const TOAST_PASSO_MS: i32 = 100;
const MAX_TOASTS: usize = 5;

struct Torrada {
    id: i32,
    restante_ms: i32,
    /// `Some` enquanto a animação de saída roda; depois o toast sai da lista.
    saindo_ms: Option<i32>,
}

/// O que um "Desfazer" restaura. A ação já aconteceu; desfazer só a reverte.
enum Desfazer {
    /// Site removido da lista de permitidos, com a posição em que estava.
    Site { pos: usize, dominio: String },
    /// Seleção da grade que foi limpa.
    Selecao(std::collections::BTreeSet<usize>),
}

pub struct Estado {
    turmas: Vec<Turma>,
    sala: Option<Sala>,
    v: Visao,
    m: Modelos,
    toasts: Vec<Torrada>, // mais recente primeiro, espelha `m.toasts`
    prox_toast: i32,
    /// Ações que ainda podem ser desfeitas, pelo id do toast que as oferece.
    desfazer: Vec<(i32, Desfazer)>,
}

impl Estado {
    /// Empilha um toast (0 info, 1 alerta, 2 crítico).
    fn toast(&mut self, severidade: i32, icone: &str, titulo: &str, corpo: &str) -> i32 {
        self.toast_com_acao(severidade, icone, titulo, corpo, "")
    }

    /// Toast de uma ação que pode ser desfeita: oferece "Desfazer" enquanto estiver na tela.
    fn feito(&mut self, icone: &str, titulo: &str, corpo: &str, desfazer: Desfazer) {
        let id = self.toast_com_acao(0, icone, titulo, corpo, "Desfazer");
        self.desfazer.push((id, desfazer));
    }

    fn toast_com_acao(&mut self, severidade: i32, icone: &str, titulo: &str, corpo: &str, acao: &str) -> i32 {
        let id = self.prox_toast;
        self.prox_toast += 1;
        let vida = if severidade >= 2 { TOAST_CRITICO_MS } else { TOAST_MS };
        self.toasts.insert(0, Torrada { id, restante_ms: vida, saindo_ms: None });
        self.m.toasts.insert(
            0,
            ToastData {
                id,
                title: titulo.into(),
                body: corpo.into(),
                severity: severidade,
                icon: icone.into(),
                leaving: false,
                action: acao.into(),
            },
        );
        let ativos: Vec<i32> = self.toasts.iter().filter(|t| t.saindo_ms.is_none()).map(|t| t.id).collect();
        for id in ativos.into_iter().skip(MAX_TOASTS) {
            self.dispensar(id);
        }
        id
    }

    /// Reverte a ação ligada ao toast `id` (ou a mais recente, com `None`) e tira o toast.
    fn desfazer(&mut self, id: Option<i32>) {
        let pos = match id {
            Some(id) => self.desfazer.iter().position(|(t, _)| *t == id),
            None => self.desfazer.len().checked_sub(1),
        };
        let Some(pos) = pos else { return };
        let (toast, acao) = self.desfazer.remove(pos);
        self.dispensar(toast);
        match acao {
            Desfazer::Site { pos, dominio } => {
                if let Some(sala) = &mut self.sala {
                    if !sala.sites_permitidos.contains(&dominio) {
                        let pos = pos.min(sala.sites_permitidos.len());
                        sala.sites_permitidos.insert(pos, dominio);
                    }
                }
            }
            Desfazer::Selecao(sel) => self.v.selecao = sel,
        }
    }

    fn info(&mut self, icone: &str, titulo: &str, corpo: &str) {
        self.toast(0, icone, titulo, corpo);
    }

    fn dispensar(&mut self, id: i32) {
        if let Some(i) = self.toasts.iter().position(|t| t.id == id) {
            if self.toasts[i].saindo_ms.is_none() {
                self.toasts[i].saindo_ms = Some(TOAST_SAIDA_MS);
                if let Some(mut d) = self.m.toasts.row_data(i) {
                    d.leaving = true;
                    self.m.toasts.set_row_data(i, d);
                }
            }
        }
    }

    /// Avança o tempo de vida dos toasts; parado enquanto o cursor está sobre a pilha.
    fn passo_toasts(&mut self, pausado: bool) {
        let mut vencidos = Vec::new();
        for t in &mut self.toasts {
            match &mut t.saindo_ms {
                Some(ms) => *ms -= TOAST_PASSO_MS,
                None if !pausado => {
                    t.restante_ms -= TOAST_PASSO_MS;
                    if t.restante_ms <= 0 {
                        vencidos.push(t.id);
                    }
                }
                None => {}
            }
        }
        for id in vencidos {
            self.dispensar(id);
        }
        for i in (0..self.toasts.len()).rev() {
            if self.toasts[i].saindo_ms.is_some_and(|ms| ms <= 0) {
                let id = self.toasts[i].id;
                self.toasts.remove(i);
                self.m.toasts.remove(i);
                // Passou a chance de desfazer: a ação fica valendo.
                self.desfazer.retain(|(t, _)| *t != id);
            }
        }
    }

    /// Toasts para as ocorrências novas (alerta/crítico) vindas do simulador.
    fn avisar_eventos(&mut self, ids: &[u64]) {
        let Some(sala) = &self.sala else { return };
        let novos: Vec<(i32, String, String, String)> = ids
            .iter()
            .filter_map(|id| sala.evento(*id))
            .filter(|e| e.severidade > Severidade::Info)
            .map(|e| (cod_severidade(e.severidade), e.tipo.icone().to_string(), e.titulo.clone(), e.detalhe.clone()))
            .collect();
        let pular = novos.len().saturating_sub(3);
        for (sev, icone, titulo, detalhe) in novos.into_iter().skip(pular) {
            self.toast(sev, &icone, &titulo, &detalhe);
        }
    }

    fn redesenhar(&mut self, ui: &App) {
        if let Some(sala) = &self.sala {
            atualizar(ui, sala, &mut self.v, &self.m);
        }
    }

    pub fn abrir_turma(&mut self, ui: &App, indice: usize) {
        let Some(turma) = self.turmas.get(indice) else { return };
        self.sala = Some(Sala::nova(turma.clone()));
        self.v = Visao::nova();
        let s = ui.global::<Sessao>();
        s.set_busca("".into());
        s.set_filtro_feed(0);
        s.set_modal(0);
        s.set_tela(1);
    }

    pub fn abrir_detalhes(&mut self, ui: &App, assento: usize, aba: i32) {
        let ocupado = self.sala.as_ref().is_some_and(|s| assento < s.maquinas.len() && s.maquinas[assento].aluno.is_some());
        if ocupado {
            self.v.detalhe = Some(assento);
            let s = ui.global::<Sessao>();
            s.set_detalhe_aba(aba);
            s.set_modal(1);
        }
    }

    pub fn abrir_modal(&mut self, ui: &App, modal: i32) {
        let s = ui.global::<Sessao>();
        if matches!(modal, 4 | 5 | 6) {
            self.v.msg_unico = None;
            s.set_alvo(if self.v.selecao.is_empty() { 0 } else { 1 });
        }
        if modal == 5 {
            s.set_msg_texto("".into());
        }
        s.set_modal(modal);
    }
}

fn saudacao() -> &'static str {
    match Local::now().hour() {
        5..=11 => "Bom dia",
        12..=17 => "Boa tarde",
        _ => "Boa noite",
    }
}

fn data_de_hoje() -> String {
    let agora = Local::now();
    let dia = ["Segunda-feira", "Terça-feira", "Quarta-feira", "Quinta-feira", "Sexta-feira", "Sábado", "Domingo"]
        [agora.weekday().num_days_from_monday() as usize];
    let mes = [
        "janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro",
        "dezembro",
    ][agora.month0() as usize];
    format!("{dia}, {} de {mes}", agora.day())
}

fn plural(n: usize, um: &str, varios: &str) -> String {
    if n == 1 { format!("1 {um}") } else { format!("{n} {varios}") }
}

fn normalizar_dominio(texto: &str) -> String {
    let t = texto.trim().to_lowercase();
    let t = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://")).unwrap_or(&t);
    t.trim_start_matches("www.").trim_end_matches('/').to_string()
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = App::new()?;
    let s = ui.global::<Sessao>();

    match std::env::var("ATALAIA_TEMA").as_deref() {
        Ok("claro") => ui.global::<Theme>().set_dark(false),
        Ok("escuro") => ui.global::<Theme>().set_dark(true),
        _ => {}
    }

    let turmas = suap::turmas_de_hoje();
    let primeiro_nome = suap::PROFESSOR.split_whitespace().next().unwrap_or(suap::PROFESSOR);
    s.set_saudacao(saudacao().into());
    s.set_professor(format!("Prof. {primeiro_nome}").into());
    s.set_data_hoje(data_de_hoje().into());
    s.set_turmas(ModelRc::new(VecModel::from(turmas.iter().map(turma_ui).collect::<Vec<_>>())));

    let estado = Rc::new(RefCell::new(Estado {
        turmas,
        sala: None,
        v: Visao::nova(),
        m: Modelos::novo(&ui),
        toasts: Vec::new(),
        prox_toast: 1,
        desfazer: Vec::new(),
    }));

    // ---- janela sem moldura
    {
        let f = ui.as_weak();
        ui.on_janela_arrastar(move || { if let Some(u) = f.upgrade() { janela::arrastar(u.window()); } });
        let f = ui.as_weak();
        ui.on_janela_minimizar(move || { if let Some(u) = f.upgrade() { janela::minimizar(u.window()); } });
        let f = ui.as_weak();
        ui.on_janela_maximizar(move || { if let Some(u) = f.upgrade() { janela::alternar_maximizar(u.window()); } });
        let f = ui.as_weak();
        ui.on_janela_fechar(move || { if let Some(u) = f.upgrade() { janela::fechar(u.window()); } });
    }

    // ---- modalidade da última entrada: ações de teclado (Esc, Ctrl+Shift+D, Enter) não animam modais
    {
        use slint::winit_030::winit::event::{ElementState, WindowEvent};
        use slint::winit_030::{EventResult, WinitWindowAccessor};
        let fraco = ui.as_weak();
        ui.window().on_winit_window_event(move |_, evento| {
            let teclado = match evento {
                WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => Some(true),
                WindowEvent::MouseInput { state: ElementState::Pressed, .. } | WindowEvent::Touch(_) => Some(false),
                _ => None,
            };
            if let (Some(teclado), Some(u)) = (teclado, fraco.upgrade()) {
                let s = u.global::<Sessao>();
                if s.get_via_teclado() != teclado {
                    s.set_via_teclado(teclado);
                }
            }
            EventResult::Propagate
        });
    }

    // Liga um callback da interface: `e` é o estado, `u` a janela; redesenha ao final.
    macro_rules! ligar {
        ($metodo:ident, |$e:ident, $u:ident $(, $arg:ident)*| $corpo:block) => {{
            let fraco = ui.as_weak();
            let estado = estado.clone();
            s.$metodo(move |$($arg),*| {
                let Some($u) = fraco.upgrade() else { return };
                let mut guarda = estado.borrow_mut();
                let $e = &mut *guarda;
                $corpo
                $e.redesenhar(&$u);
            });
        }};
    }

    // ---- navegação
    ligar!(on_escolher_turma, |e, u, i| { e.abrir_turma(&u, i as usize); });
    ligar!(on_trocar_turma, |e, u| {
        let ativa = e.sala.as_ref().is_some_and(|s| matches!(s.fase, FaseSessao::EmAndamento | FaseSessao::Pausada));
        if ativa {
            e.info("info", "Avaliação em andamento", "Encerre a avaliação antes de trocar de turma");
        } else {
            e.sala = None;
            let s = u.global::<Sessao>();
            s.set_modal(0);
            s.set_tela(0);
        }
    });
    ligar!(on_abrir_modal, |e, u, n| { e.abrir_modal(&u, n); });
    ligar!(on_fechar_modal, |e, u| {
        let s = u.global::<Sessao>();
        // Mensagem aberta a partir dos detalhes volta para os detalhes.
        if s.get_modal() == 5 && e.v.msg_unico.take().is_some() {
            s.set_modal(1);
        } else {
            s.set_modal(0);
        }
    });

    // ---- sessão
    ligar!(on_iniciar, |e, _u| {
        if let Some(sala) = &mut e.sala {
            sala.iniciar();
            e.info("play", "Avaliação iniciada", "Monitoramento ativo em todas as máquinas");
        }
    });
    ligar!(on_pausar, |e, _u| {
        if let Some(sala) = &mut e.sala {
            sala.pausar();
            e.info("pause", "Avaliação pausada", "O cronômetro parou; o monitoramento continua");
        }
    });
    ligar!(on_retomar, |e, _u| {
        if let Some(sala) = &mut e.sala {
            sala.retomar();
            e.info("play", "Avaliação retomada", "");
        }
    });
    ligar!(on_encerrar, |e, _u| {
        if let Some(sala) = &mut e.sala {
            sala.encerrar();
            e.info("circle-stop", "Avaliação encerrada", "Monitoramento desligado nas máquinas dos alunos");
        }
    });
    ligar!(on_mais_tempo, |e, _u| {
        if let Some(sala) = &mut e.sala {
            sala.adicionar_tempo(10);
            e.info("clock-plus", "+10 minutos", "Tempo de avaliação estendido");
        }
    });

    // ---- grade
    ligar!(on_assento_clicado, |e, u, id, multi| {
        let a = id as usize;
        if multi {
            if !e.v.selecao.remove(&a) {
                e.v.selecao.insert(a);
            }
        } else {
            e.abrir_detalhes(&u, a, 0);
        }
    });
    ligar!(on_limpar_selecao, |e, _u| {
        if !e.v.selecao.is_empty() {
            let antes = std::mem::take(&mut e.v.selecao);
            let n = antes.len();
            e.feito("x", "Seleção limpa", &plural(n, "aluno", "alunos"), Desfazer::Selecao(antes));
        }
    });
    ligar!(on_busca_editada, |e, _u, texto| { e.v.busca = texto.to_string(); });

    // ---- feed
    ligar!(on_filtro_feed_mudou, |_e, _u, _i| {});
    ligar!(on_abrir_detalhes, |e, u, a| {
        if a >= 0 {
            e.abrir_detalhes(&u, a as usize, 0);
        }
    });

    // ---- detalhes do aluno
    ligar!(on_marcar_visto, |e, _u| {
        if let (Some(sala), Some(a)) = (&mut e.sala, e.v.detalhe) {
            sala.marcar_visto(a);
            let nome = sala.aluno_do_assento(a).map(|x| x.nome_curto()).unwrap_or_default();
            e.info("check", "Ocorrência marcada como vista", &nome);
        }
    });
    ligar!(on_encerrar_processo, |e, _u, pid| {
        if let (Some(sala), Some(a)) = (&mut e.sala, e.v.detalhe) {
            let nome = sala.maquinas[a].processos.iter().find(|p| p.pid == pid as u32).map(|p| p.nome.clone());
            if let Some(nome) = nome {
                sala.encerrar_processo(a, pid as u32);
                let pc = sala.assentos[a].pc.clone();
                e.info("circle-x", &format!("{nome} encerrado"), &format!("{pc} · simulação"));
            }
        }
    });
    ligar!(on_capturar_tela, |e, _u| {
        if let (Some(sala), Some(a)) = (&mut e.sala, e.v.detalhe) {
            // Sob demanda e só durante a avaliação (edital, 3.3 b).
            if !matches!(sala.fase, FaseSessao::EmAndamento | FaseSessao::Pausada) {
                return;
            }
            sala.capturar_tela(a);
            let (tipo, texto) = visao::tela_atual(sala, a);
            let hora = Local::now().format("%H:%M:%S").to_string();
            e.v.capturas.insert(a, (tipo, texto, hora));
            let pc = sala.assentos[a].pc.clone();
            e.info("camera", "Captura salva no histórico", &pc);
        }
    });
    ligar!(on_mensagem_para_detalhe, |e, u| {
        if let Some(a) = e.v.detalhe {
            e.abrir_modal(&u, 5);
            e.v.msg_unico = Some(a);
        }
    });
    ligar!(on_alternar_bloqueio_detalhe, |e, _u| {
        if let (Some(sala), Some(a)) = (&mut e.sala, e.v.detalhe) {
            let bloquear = !sala.maquinas[a].bloqueada;
            sala.bloquear_telas(&[a], bloquear);
            let nome = sala.aluno_do_assento(a).map(|x| x.nome_curto()).unwrap_or_default();
            if bloquear {
                e.info("lock", "Tela bloqueada", &nome);
            } else {
                e.info("lock-open", "Tela desbloqueada", &nome);
            }
        }
    });

    // ---- sites permitidos
    ligar!(on_adicionar_site, |e, _u, texto| {
        let dominio = normalizar_dominio(&texto);
        if let Some(sala) = &mut e.sala {
            if dominio.is_empty() {
            } else if sala.sites_permitidos.contains(&dominio) {
                e.info("info", "Esse site já está na lista", &dominio);
            } else {
                sala.sites_permitidos.push(dominio.clone());
                e.info("globe", "Site permitido", &dominio);
            }
        }
    });
    ligar!(on_remover_site, |e, _u, dominio| {
        if let Some(sala) = &mut e.sala {
            if let Some(pos) = sala.sites_permitidos.iter().position(|d| d.as_str() == dominio.as_str()) {
                sala.sites_permitidos.remove(pos);
                e.feito("globe", "Site removido da lista", &dominio, Desfazer::Site { pos, dominio: dominio.to_string() });
            }
        }
    });

    // ---- programas bloqueados
    ligar!(on_alternar_programa, |e, _u, i, ativo| {
        if let Some(p) = e.sala.as_mut().and_then(|s| s.programas.get_mut(i as usize)) {
            p.ativo = ativo;
            let nome = p.nome.clone();
            e.info("ban", &nome, if ativo { "Bloqueio ativado" } else { "Bloqueio desativado" });
        }
    });
    ligar!(on_bloqueio_ativo_mudou, |e, _u, ativo| {
        if let Some(sala) = &mut e.sala {
            sala.bloqueio_ativo = ativo;
            if ativo {
                e.info("zap", "Bloqueio ativo", "Processos da lista são encerrados automaticamente");
            } else {
                e.info("zap", "Bloqueio desativado", "As ocorrências são apenas registradas");
            }
        }
    });

    // ---- transmissão
    ligar!(on_iniciar_transmissao, |e, u| {
        let s = u.global::<Sessao>();
        if let Some(sala) = &mut e.sala {
            let lista = alvos(sala, &e.v, s.get_alvo() == 1);
            if lista.is_empty() {
                e.info("info", "Nenhum aluno para receber a transmissão", "Selecione alunos na grade ou aguarde as entradas");
            } else {
                let modo = if s.get_tx_modo() == 0 { ModoTransmissao::TelaCheia } else { ModoTransmissao::Janela };
                sala.encerrar_transmissao();
                sala.iniciar_transmissao(&lista, modo);
                s.set_modal(0);
                e.info("screen-share", "Transmissão iniciada", &format!("Para {}", plural(lista.len(), "aluno", "alunos")));
            }
        }
    });
    ligar!(on_encerrar_transmissao, |e, _u| {
        if let Some(sala) = &mut e.sala {
            sala.encerrar_transmissao();
            e.info("screen-share-off", "Transmissão encerrada", "");
        }
    });

    // ---- mensagem / bloqueio
    ligar!(on_enviar_mensagem, |e, u, texto| {
        let s = u.global::<Sessao>();
        let texto = texto.trim().to_string();
        if let Some(sala) = &mut e.sala {
            let lista = match e.v.msg_unico {
                Some(a) => vec![a],
                None => alvos(sala, &e.v, s.get_alvo() == 1),
            };
            if texto.is_empty() {
            } else if lista.is_empty() {
                e.info("info", "Nenhum aluno para receber a mensagem", "Selecione alunos na grade ou aguarde as entradas");
            } else {
                sala.enviar_mensagem(&lista, &texto);
                s.set_modal(if e.v.msg_unico.take().is_some() { 1 } else { 0 });
                s.set_msg_texto("".into());
                e.info("send", "Mensagem enviada", &format!("Para {}", plural(lista.len(), "aluno", "alunos")));
            }
        }
    });
    ligar!(on_bloquear_telas, |e, u, bloquear| {
        let s = u.global::<Sessao>();
        if let Some(sala) = &mut e.sala {
            let lista = alvos(sala, &e.v, s.get_alvo() == 1);
            if lista.is_empty() {
                e.info("info", "Nenhum aluno para bloquear", "Selecione alunos na grade ou aguarde as entradas");
            } else {
                sala.bloquear_telas(&lista, bloquear);
                s.set_modal(0);
                let quantos = plural(lista.len(), "aluno", "alunos");
                if bloquear {
                    e.info("lock", "Telas bloqueadas", &quantos);
                } else {
                    e.info("lock-open", "Telas desbloqueadas", &quantos);
                }
            }
        }
    });

    // ---- relatório
    ligar!(on_relatorio_agrupar, |_e, _u, _i| {});
    ligar!(on_exportar, |e, _u, formato| {
        e.info("file-down", "Relatório exportado (simulação)", &format!("Formato {formato} · nenhum arquivo foi gravado"));
    });

    // ---- demonstração
    ligar!(on_demo, |e, _u, i| {
        let alvo = e.v.selecao.iter().next().copied();
        if let (Some(sala), Some(tipo)) = (&mut e.sala, Demo::TODOS.get(i as usize)) {
            match sala.demo(*tipo, alvo) {
                Some(id) => e.avisar_eventos(&[id]),
                None => e.info("info", "Nenhum aluno na sala", "Inicie a avaliação e aguarde as entradas"),
            }
        }
    });
    ligar!(on_avancar_60, |e, _u| {
        if let Some(sala) = &mut e.sala {
            let ids: Vec<u64> = (0..60).flat_map(|_| sala.passo()).collect();
            e.avisar_eventos(&ids);
            e.info("timer", "Simulação avançada em 60 s", "");
        }
    });

    // ---- toasts
    ligar!(on_dispensar_toast, |e, _u, id| { e.dispensar(id); });
    ligar!(on_acao_toast, |e, _u, id| { e.desfazer(Some(id)); });
    ligar!(on_desfazer, |e, _u| { e.desfazer(None); });

    // ---- cena inicial (capturas de tela) ou boas-vindas
    if let Ok(cena) = std::env::var("ATALAIA_CENA") {
        let mut e = estado.borrow_mut();
        cenas::montar(&ui, &mut e, &cena);
        e.redesenhar(&ui);
    }

    // ---- simulação: um passo por segundo
    let simulador = Timer::default();
    {
        let fraco = ui.as_weak();
        let estado = estado.clone();
        simulador.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            let Some(u) = fraco.upgrade() else { return };
            let mut e = estado.borrow_mut();
            let Some(sala) = &mut e.sala else { return };
            let ids = sala.passo();
            e.avisar_eventos(&ids);
            e.redesenhar(&u);
        });
    }

    // ---- tempo de vida dos toasts
    let relogio_toasts = Timer::default();
    {
        let fraco = ui.as_weak();
        let estado = estado.clone();
        relogio_toasts.start(TimerMode::Repeated, Duration::from_millis(TOAST_PASSO_MS as u64), move || {
            let Some(u) = fraco.upgrade() else { return };
            let mut e = estado.borrow_mut();
            if !e.toasts.is_empty() {
                e.passo_toasts(u.global::<Sessao>().get_toasts_hover());
            }
        });
    }

    ui.run()
}
