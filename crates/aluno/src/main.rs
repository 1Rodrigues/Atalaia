//! App do aluno do Atalaia. Nada aqui monitora, bloqueia ou acessa a rede: quem faz isso é o
//! agente. Aberto pelo agente (`--agente`) na sessão do estudante, o app se liga a ele pela `atalaia-sessao`
//! (ao vivo): mostra quem está na máquina, o aviso de monitoramento, a pílula, as mensagens, o
//! bloqueio e a pausa, e manda ao agente o que o aluno faz (ciente, chamar, terminei). Sem o
//! agente, o app só diz que o Atalaia não está ativo nesta máquina.
//!
//! Na versão de demonstração (`--features demonstracao`), sem o agente o app abre a demonstração,
//! com os estados disparados pelo painel (Ctrl+Shift+D); `ATALAIA_SESSAO_SIMULADA=1` liga o modo
//! ao vivo a uma sessão de exemplo, sem o agente.
//!
//! Cenas para inspeção visual (só na demonstração): `ATALAIA_CENA=<nome>` (ver `cena.rs`), `ATALAIA_TEMA=claro|escuro`
//! e `ATALAIA_MATRICULA=<matrícula>` para trocar o aluno usado nas cenas. Para testar dados extremos:
//! `ATALAIA_SITE`, `ATALAIA_MENSAGEM` e `ATALAIA_DECORRIDO=<segundos>`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(feature = "demonstracao")]
mod cena;
mod geometria;
#[path = "../../../ui/janela.rs"]
#[allow(dead_code)]
mod janela;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use atalaia_core::{Aluno, Turma, suap};
use atalaia_sessao::{DoAluno, ParaTela};
use chrono::Local;
use slint::{ComponentHandle, Model, Timer, TimerMode};

#[path = "../../../ui/renderizador.rs"]
mod renderizador;

slint::include_modules!();

/// Ao vivo, sem o nome do aluno nesse tempo, o app pede a matrícula.
const ESPERA_IDENTIFICACAO: Duration = Duration::from_secs(20);

/// Versão de demonstração: sem o agente, o app abre a demonstração em vez de dizer que o Atalaia
/// não está ativo.
const DEMONSTRACAO: bool = cfg!(feature = "demonstracao");

/// Matrícula do SUAP (só dígitos), não uma conta genérica do laboratório.
fn parece_matricula(texto: &str) -> bool {
    (8..=20).contains(&texto.len()) && texto.bytes().all(|b| b.is_ascii_digit())
}

fn serde_nome(texto: &str) -> Option<DoAluno> {
    let nome = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    (nome.chars().count() <= 80
        && nome.chars().filter(|c| c.is_alphabetic()).count() >= 2
        && nome
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '.' | '’')))
    .then_some(DoAluno::InformarNome { nome })
}

/// Aviso da entrada quando a matrícula não serve (o padrão do `aviso` em `entrada.slint`).
const AVISO_NAO_ENCONTRADA: &str = "Matrícula não encontrada na turma de hoje";

/// Tamanho de uma matrícula do SUAP (simulado).
const DIGITOS_MATRICULA: usize = 14;
const PC: &str = "LAB03-PC14";
const SITE_BLOQUEADO: &str = "chatgpt.com";
const MENSAGEM: &str =
    "Faltam 15 minutos. Salvem o projeto e confiram o nome do pacote antes de enviar.";
/// Maior domínio mostrado por inteiro no aviso de site bloqueado (cabe em uma linha do cartão).
const MAX_SITE: usize = 34;
/// Tempo da animação de recolher a pílula (`pilula.slint`) mais uma folga: só então a janela encolhe.
const RECOLHER_MS: u64 = 340;

/// Abrevia no meio ("aluno.portal…exemplo.com.br"): domínios diferem no começo e no fim.
fn abreviar_meio(texto: &str, max: usize) -> String {
    let letras: Vec<char> = texto.chars().collect();
    if letras.len() <= max {
        return texto.to_string();
    }
    let fim = (max - 1) / 2;
    let inicio = max - 1 - fim;
    let cauda: String = letras[letras.len() - fim..].iter().collect();
    format!("{}…{}", letras[..inicio].iter().collect::<String>(), cauda)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modo {
    Entrada,
    Pilula,
    Bloqueada,
    TransmissaoCheia,
    TransmissaoJanela,
    Encerrada,
    /// O navegador mostrando a página do Atalaia no lugar de um site fora da lista.
    PaginaBloqueio,
}

impl Modo {
    fn nome(self) -> &'static str {
        match self {
            Modo::Entrada => "entrada",
            Modo::Pilula => "pilula",
            Modo::Bloqueada => "bloqueada",
            Modo::TransmissaoCheia => "transmissao-cheia",
            Modo::TransmissaoJanela => "transmissao-janela",
            Modo::Encerrada => "encerrada",
            Modo::PaginaBloqueio => "pagina-bloqueio",
        }
    }

    pub fn tela_cheia(self) -> bool {
        matches!(self, Modo::Bloqueada | Modo::TransmissaoCheia)
    }
}

/// Estado do app. Tudo em memória.
pub struct Ctx {
    app: slint::Weak<App>,
    modo: Cell<Modo>,
    /// Aluno encontrado pela matrícula (ainda não necessariamente confirmado).
    achado: RefCell<Option<(Aluno, Turma)>>,
    /// Início da avaliação e segundos já decorridos antes dele (usado pelas cenas).
    inicio: Cell<Option<Instant>>,
    decorrido_base: Cell<u64>,
    expandida: Cell<bool>,
    /// Expansão presa por um aviso/mensagem: o hover não recolhe.
    fixada: Cell<bool>,
    demo: Cell<bool>,
    maximizada: Cell<bool>,
    /// Chamado ao professor aberto.
    chamado: Cell<bool>,
    /// Ligação com o agente. `None` = demonstração.
    ligacao: Option<atalaia_sessao::Sessao>,
    /// Ao vivo: início da avaliação (segundos desde 1970), pausa e bloqueio pedidos pelo professor.
    inicio_real: Cell<Option<f64>>,
    pausada: Cell<bool>,
    bloqueio: Cell<bool>,
    /// A cobertura pode chegar antes da identificação/ciência; retomar preserva esse fluxo.
    entrada_coberta: Cell<bool>,
    #[cfg(windows)]
    ultimo_erro_area: Cell<Option<Instant>>,
    /// Mensagem do professor que chegou quando a pílula não estava na tela.
    mensagem_pendente: RefCell<Option<String>>,
    captura_pendente: RefCell<Option<(String, PedidoCaptura)>>,
    /// Ao vivo: matrícula que o aluno digitou (conta do Windows que não é a dele).
    digitada: RefCell<Option<String>>,
    /// Quando o app abriu: sem resposta do agente em [`ESPERA_IDENTIFICACAO`], pede a matrícula.
    aberto_em: Instant,
    t_relogio: Timer,
    t_expandir: Timer,
    t_recolher: Timer,
    t_encolher: Timer,
    t_aviso: Timer,
    t_acao: Timer,
    t_geometria: Timer,
    /// Passos adiados de `geometria::aplicar` (tela cheia, tamanho inicial).
    pub(crate) t_janela: Timer,
}

impl Ctx {
    fn fechar_captura(&self, id: Option<&str>) {
        if self.captura_pendente.borrow().as_ref().is_some_and(|(atual, _)| id.is_none_or(|id| id == atual)) {
            if let Some((_, janela)) = self.captura_pendente.borrow_mut().take() {
                let _ = janela.hide();
                janela.set_previa(slint::Image::default());
            }
        }
    }

    fn pedir_captura(self: &Rc<Self>, id: String, imagem: &[u8]) {
        self.fechar_captura(None);
        let janela = PedidoCaptura::new().ok();
        let previa = slint::Image::load_from_data(imagem, Some("jpeg")).ok();
        let (Some(janela), Some(previa)) = (janela, previa) else {
            self.enviar(DoAluno::AutorizarCaptura { id, permitir: false });
            return;
        };
        janela.set_previa(previa);
        janela.on_responder({
            let ctx = Rc::downgrade(self);
            let id = id.clone();
            move |permitir| {
                if let Some(ctx) = ctx.upgrade() {
                    ctx.fechar_captura(Some(&id));
                    ctx.enviar(DoAluno::AutorizarCaptura { id: id.clone(), permitir });
                }
            }
        });
        janela.window().on_close_requested({
            let ctx = Rc::downgrade(self);
            let id = id.clone();
            move || {
                if let Some(ctx) = ctx.upgrade() {
                    ctx.fechar_captura(Some(&id));
                    ctx.enviar(DoAluno::AutorizarCaptura { id: id.clone(), permitir: false });
                }
                slint::CloseRequestResponse::HideWindow
            }
        });
        if janela.show().is_err() {
            self.enviar(DoAluno::AutorizarCaptura { id, permitir: false });
            return;
        }
        *self.captura_pendente.borrow_mut() = Some((id, janela));
    }

    fn app(&self) -> App {
        self.app.unwrap()
    }

    // ------------------------------------------------------------ Entrada

    /// Valida enquanto o aluno digita: só consulta quando a matrícula está completa.
    fn validar(&self, texto: &str) {
        let app = self.app();
        // Aceita a matrícula como o aluno a escreve (espaços, pontos, traços) e usa só os dígitos.
        let limpo: String = texto
            .chars()
            .filter(|c| !c.is_whitespace() && !matches!(c, '.' | '-' | '/'))
            .collect();
        let texto = limpo.as_str();
        let so_digitos = texto.chars().all(|c| c.is_ascii_digit());
        if so_digitos && texto.len() < DIGITOS_MATRICULA {
            app.set_busca(0);
            return;
        }
        match suap::buscar_aluno(texto) {
            Some((aluno, turma)) => {
                self.preencher_aluno(&aluno, &turma);
                *self.achado.borrow_mut() = Some((aluno, turma));
                app.set_busca(1);
            }
            None => app.set_busca(2),
        }
    }

    fn preencher_aluno(&self, aluno: &Aluno, turma: &Turma) {
        let app = self.app();
        app.set_nome(aluno.nome.as_str().into());
        app.set_nome_curto(aluno.nome_curto().into());
        app.set_iniciais(aluno.iniciais().into());
        app.set_cor_avatar(janela::cor_avatar(aluno.matiz));
        app.set_matricula_aluno(aluno.matricula.as_str().into());
        app.set_disciplina(turma.disciplina.as_str().into());
        app.set_sigla(turma.sigla.as_str().into());
        app.set_curso_turma(format!("{} · {}", aluno.curso, turma.codigo).into());
        let primeiro = turma
            .professor
            .split_whitespace()
            .next()
            .unwrap_or_default();
        app.set_professor(format!("Prof. {primeiro}").into());
    }

    /// Garante que existe um aluno e uma avaliação em andamento (o painel de demonstração
    /// pode ser aberto antes da entrada).
    fn garantir_sessao(&self) {
        if self.achado.borrow().is_none() {
            let turma = suap::turmas_de_hoje().remove(0);
            let aluno = turma.alunos[0].clone();
            self.preencher_aluno(&aluno, &turma);
            *self.achado.borrow_mut() = Some((aluno, turma));
        }
        if self.inicio.get().is_none() {
            self.iniciar_sessao(0);
        }
    }

    /// Começa a contar a avaliação. `ja_decorrido` simula uma sessão em andamento (cenas).
    pub fn iniciar_sessao(&self, ja_decorrido: u64) {
        let app = self.app();
        self.inicio.set(Some(Instant::now()));
        self.decorrido_base.set(ja_decorrido);
        let comecou = Local::now() - chrono::Duration::seconds(ja_decorrido as i64);
        app.set_inicio(comecou.format("%H:%M").to_string().into());
        app.set_segundos(ja_decorrido as i32);
    }

    fn segundos(&self) -> u64 {
        self.decorrido_base.get() + self.inicio.get().map_or(0, |i| i.elapsed().as_secs())
    }

    fn tique(self: &Rc<Self>) {
        self.receber();
        #[cfg(windows)]
        if self.ligacao.is_some() && self.modo.get() != Modo::Encerrada {
            use slint::winit_030::{
                WinitWindowAccessor,
                winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
            };
            self.app().window().with_winit_window(|w| {
                if let Ok(handle) = w.window_handle() {
                    if let RawWindowHandle::Win32(h) = handle.as_raw() {
                        if let Err(erro) = atalaia_sessao::seguir_area_virtual(
                            h.hwnd.get(),
                            self.modo.get().tela_cheia(),
                        ) {
                            if self
                                .ultimo_erro_area
                                .get()
                                .is_none_or(|t| t.elapsed() >= Duration::from_secs(10))
                            {
                                atalaia_core::depuracao::anotar("aluno", &erro);
                                self.ultimo_erro_area.set(Some(Instant::now()));
                            }
                        }
                    }
                }
            });
            if self.modo.get().tela_cheia() {
                geometria::cobrir_monitor(&self.app());
            }
        }
        // Ubuntu (X11): em todas as áreas de trabalho, e a pílula fora da barra de tarefas.
        #[cfg(target_os = "linux")]
        if self.ligacao.is_some() && self.modo.get() != Modo::Encerrada {
            use slint::winit_030::{
                WinitWindowAccessor,
                winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
            };
            let pilula = self.modo.get() == Modo::Pilula;
            self.app().window().with_winit_window(|w| {
                if let Ok(handle) = w.window_handle() {
                    let janela = match handle.as_raw() {
                        RawWindowHandle::Xlib(h) => Some(h.window as u32),
                        RawWindowHandle::Xcb(h) => Some(h.window.get()),
                        _ => None,
                    };
                    if let Some(janela) = janela {
                        if let Err(erro) = atalaia_sessao::fixar_janela(janela, pilula) {
                            atalaia_core::depuracao::anotar("aluno", &erro);
                        }
                    }
                }
            });
        }
        if self.ligacao.is_some()
            && self.na_entrada()
            && self.achado.borrow().is_none()
            && !self.app().get_pedir_matricula()
            && self.app().get_busca() != 3
            && self.aberto_em.elapsed() > ESPERA_IDENTIFICACAO
        {
            self.pedir_matricula();
        }
        if self.modo.get() != Modo::Encerrada && self.inicio.get().is_some() {
            self.app().set_segundos(self.segundos() as i32);
        }
    }

    // ------------------------------------------------------------ Modos de janela

    pub fn mudar_modo(self: &Rc<Self>, modo: Modo) {
        let app = self.app();
        let anterior = self.modo.replace(modo);
        if modo == Modo::Encerrada {
            self.entrada_coberta.set(false);
        }
        for t in [
            &self.t_expandir,
            &self.t_recolher,
            &self.t_encolher,
            &self.t_aviso,
            &self.t_geometria,
        ] {
            t.stop();
        }
        self.expandida.set(false);
        self.fixada.set(false);
        self.demo.set(false);
        // Sai de tela cheia/maximizada pelo nosso próprio estado: em Wayland o compositor
        // pode reportar "maximizada" para janelas flutuantes e desfazer isso alterna o estado.
        if anterior.tela_cheia() && !modo.tela_cheia() {
            app.window().set_fullscreen(false);
        }
        if self.maximizada.replace(false) {
            app.window().set_maximized(false);
        }
        app.set_demo_aberto(false);
        app.set_maximizada(false);
        app.set_pilula_expandida(false);
        app.set_pilula_alerta(false);
        app.set_pilula_visao(0);
        if !modo.tela_cheia() {
            // Em tela cheia, a troca de tela acontece junto com a janela (ver `geometria`).
            app.set_tela(modo.nome().into());
        }
        geometria::aplicar(self, true);
        if anterior.tela_cheia() && !modo.tela_cheia() {
            // Alguns gerenciadores restauram o tamanho antigo ao sair da tela cheia: reaplica.
            let ctx = self.clone();
            self.t_geometria.start(
                TimerMode::SingleShot,
                Duration::from_millis(160),
                move || {
                    geometria::aplicar(&ctx, true);
                },
            );
        }
        app.invoke_focar();
    }

    // ------------------------------------------------------------ Pílula

    /// Expande o cartão: primeiro a janela cresce, depois o conteúdo anima dentro dela.
    fn expandir(self: &Rc<Self>, fixar: bool) {
        self.t_recolher.stop();
        self.t_encolher.stop();
        if fixar {
            self.fixada.set(true);
        }
        let ja_expandida = self.expandida.replace(true);
        geometria::aplicar(self, false);
        if !ja_expandida {
            let ctx = self.clone();
            self.t_expandir.start(
                TimerMode::SingleShot,
                Duration::from_millis(30),
                move || {
                    if ctx.expandida.get() {
                        ctx.app().set_pilula_expandida(true);
                    }
                },
            );
        }
    }

    /// Recolhe: o conteúdo anima de volta e só então a janela encolhe.
    fn recolher(self: &Rc<Self>) {
        self.t_expandir.stop();
        self.t_aviso.stop();
        self.fixada.set(false);
        self.expandida.set(false);
        let app = self.app();
        app.set_pilula_expandida(false);
        app.set_pilula_alerta(false);
        let ctx = self.clone();
        self.t_encolher.start(
            TimerMode::SingleShot,
            Duration::from_millis(RECOLHER_MS),
            move || {
                if !ctx.expandida.get() && ctx.modo.get() == Modo::Pilula {
                    ctx.app().set_pilula_visao(0);
                    geometria::aplicar(&ctx, false);
                }
            },
        );
    }

    fn hover(self: &Rc<Self>, dentro: bool) {
        if self.modo.get() != Modo::Pilula || self.demo.get() || self.fixada.get() {
            return;
        }
        if dentro {
            if !self.expandida.get() {
                self.app().set_pilula_visao(0);
            }
            self.expandir(false);
        } else if self.expandida.get() {
            // Pequena folga para o ponteiro sair e voltar sem o cartão piscar.
            let ctx = self.clone();
            self.t_recolher.start(
                TimerMode::SingleShot,
                Duration::from_millis(220),
                move || {
                    if !ctx.fixada.get() {
                        ctx.recolher();
                    }
                },
            );
        }
    }

    fn site_bloqueado(self: &Rc<Self>, site: &str) {
        let app = self.app();
        app.set_site(abreviar_meio(site.trim(), MAX_SITE).into());
        app.set_pilula_visao(1);
        app.set_pilula_alerta(true);
        self.expandir(true);
        let ctx = self.clone();
        self.t_aviso
            .start(TimerMode::SingleShot, Duration::from_secs(5), move || {
                ctx.recolher()
            });
    }

    /// Os sites permitidos nesta prova, no cartão da pílula (no início e a pedido do aluno).
    pub fn ver_sites(self: &Rc<Self>) {
        if self.modo.get() != Modo::Pilula || self.app().get_permitidos().row_count() == 0 {
            return;
        }
        self.t_aviso.stop();
        let app = self.app();
        app.set_pilula_alerta(false);
        app.set_pilula_visao(5);
        self.expandir(true);
        geometria::aplicar(self, false);
        // Abrir a lista inteira cria as linhas no quadro seguinte: a altura certa vem depois.
        let ctx = self.clone();
        self.t_geometria.start(
            TimerMode::SingleShot,
            Duration::from_millis(40),
            move || {
                if ctx.modo.get() == Modo::Pilula && ctx.expandida.get() {
                    geometria::aplicar(&ctx, false);
                }
            },
        );
    }

    fn mensagem(self: &Rc<Self>, mensagem: &str) {
        let app = self.app();
        self.t_aviso.stop();
        app.set_pilula_alerta(false);
        app.set_mensagem(mensagem.trim().into());
        app.set_pilula_visao(2);
        self.expandir(true);
    }

    // ------------------------------------------------------------ Chamado e término

    /// Chamar o professor (ou desistir do chamado). O cartão continua aberto para mostrar o estado.
    fn alternar_chamado(&self) {
        let chamado = !self.chamado.get();
        self.enviar(if chamado {
            DoAluno::Chamar
        } else {
            DoAluno::CancelarChamado
        });
        self.chamado.set(chamado);
        self.app().set_chamado(chamado);
    }

    /// O professor atendeu: um aviso curto e o chamado fecha.
    fn chamado_atendido(self: &Rc<Self>) {
        self.chamado.set(false);
        let app = self.app();
        app.set_chamado(false);
        app.set_pilula_alerta(false);
        app.set_pilula_visao(4);
        self.expandir(true);
        geometria::aplicar(self, false);
        let ctx = self.clone();
        self.t_aviso
            .start(TimerMode::SingleShot, Duration::from_secs(5), move || {
                ctx.recolher()
            });
    }

    /// "Terminei": confirma dentro do próprio cartão antes de desligar o monitoramento.
    fn pedir_termino(self: &Rc<Self>) {
        self.app().set_pilula_visao(3);
        self.expandir(true);
        geometria::aplicar(self, false);
    }

    fn cancelar_termino(self: &Rc<Self>) {
        self.fixada.set(false);
        self.app().set_pilula_visao(0);
        geometria::aplicar(self, false);
    }

    fn terminar(self: &Rc<Self>) {
        self.enviar(DoAluno::Terminei);
        let app = self.app();
        self.chamado.set(false);
        app.set_chamado(false);
        app.set_segundos(self.segundos() as i32);
        app.set_fim(Local::now().format("%H:%M").to_string().into());
        app.set_terminou(true);
        self.mudar_modo(Modo::Encerrada);
    }

    // ------------------------------------------------------------ Demonstração

    fn alternar_demo(self: &Rc<Self>) {
        if self.ligacao.is_some() || !DEMONSTRACAO {
            return; // ligado ao agente, quem manda é o professor
        }
        let abrir = !self.demo.get();
        self.demo.set(abrir);
        let app = self.app();
        if self.modo.get() == Modo::Pilula {
            self.t_recolher.stop();
            self.t_encolher.stop();
            if abrir {
                // O painel abre abaixo da pílula recolhida.
                self.t_expandir.stop();
                self.t_aviso.stop();
                self.fixada.set(false);
                self.expandida.set(false);
                app.set_pilula_expandida(false);
                app.set_pilula_alerta(false);
                geometria::aplicar(self, false);
                app.set_demo_aberto(true);
            } else {
                // Atalho de teclado: abre e fecha sem animação, a janela encolhe na hora.
                app.set_demo_aberto(false);
                app.set_pilula_visao(0);
                geometria::aplicar(self, false);
            }
        } else {
            app.set_demo_aberto(abrir);
        }
        app.invoke_focar();
    }

    /// Dispara um estado "vindo do professor".
    pub fn acionar(self: &Rc<Self>, acao: &str) {
        self.garantir_sessao();
        self.demo.set(false);
        self.app().set_demo_aberto(false);
        // Fora da pilha do callback do Slint: a ação pode trocar a tela que disparou o clique.
        let ctx = self.clone();
        let acao = acao.to_string();
        self.t_acao
            .start(TimerMode::SingleShot, Duration::ZERO, move || {
                ctx.executar(&acao)
            });
    }

    fn executar(self: &Rc<Self>, acao: &str) {
        match acao {
            "site" | "mensagem" => {
                if self.modo.get() != Modo::Pilula {
                    self.mudar_modo(Modo::Pilula);
                }
                if acao == "site" {
                    let site =
                        std::env::var("ATALAIA_SITE").unwrap_or_else(|_| SITE_BLOQUEADO.into());
                    self.site_bloqueado(&site)
                } else {
                    let mensagem =
                        std::env::var("ATALAIA_MENSAGEM").unwrap_or_else(|_| MENSAGEM.into());
                    self.mensagem(&mensagem)
                }
            }
            "bloqueada" => self.mudar_modo(Modo::Bloqueada),
            "pagina-bloqueio" => {
                let site = std::env::var("ATALAIA_SITE").unwrap_or_else(|_| SITE_BLOQUEADO.into());
                self.app()
                    .set_site(abreviar_meio(site.trim(), MAX_SITE).into());
                self.mudar_modo(Modo::PaginaBloqueio);
            }
            "transmissao-cheia" => self.mudar_modo(Modo::TransmissaoCheia),
            "transmissao-janela" => self.mudar_modo(Modo::TransmissaoJanela),
            "atendido" => {
                if self.modo.get() != Modo::Pilula {
                    self.mudar_modo(Modo::Pilula);
                }
                self.chamado_atendido();
            }
            "encerrada" => {
                let app = self.app();
                app.set_terminou(false);
                self.chamado.set(false);
                app.set_chamado(false);
                app.set_segundos(self.segundos() as i32);
                app.set_fim(Local::now().format("%H:%M").to_string().into());
                self.mudar_modo(Modo::Encerrada);
            }
            _ => {
                if self.modo.get() == Modo::Encerrada {
                    // "Voltar ao normal" depois de encerrar recomeça a avaliação simulada.
                    self.iniciar_sessao(0);
                    self.app().set_terminou(false);
                }
                self.mudar_modo(Modo::Pilula);
            }
        }
    }

    // ------------------------------------------------------------ Ao vivo (agente)

    fn na_entrada(&self) -> bool {
        self.modo.get() == Modo::Entrada || self.entrada_coberta.get()
    }

    /// A prova deixou de ser desta máquina (continua em outra, ou o professor não autorizou a
    /// volta): sai da pílula para a entrada, sem o aluno. Coberta pela pausa, a entrada aparece
    /// quando a cobertura sair.
    fn sair_da_avaliacao(self: &Rc<Self>) {
        let app = self.app();
        self.chamado.set(false);
        app.set_chamado(false);
        self.inicio.set(None);
        self.decorrido_base.set(0);
        *self.mensagem_pendente.borrow_mut() = None;
        if self.modo.get() == Modo::Bloqueada {
            self.entrada_coberta.set(true);
        } else {
            self.mudar_modo(Modo::Entrada);
        }
    }

    fn cobrir(self: &Rc<Self>) {
        if self.modo.get() == Modo::Encerrada {
            return;
        }
        if self.modo.get() == Modo::Entrada {
            self.entrada_coberta.set(true);
        }
        if self.modo.get() != Modo::Bloqueada {
            self.mudar_modo(Modo::Bloqueada);
        }
    }

    fn descobrir(self: &Rc<Self>) {
        if self.modo.get() != Modo::Bloqueada || self.pausada.get() || self.bloqueio.get() {
            return;
        }
        if self.entrada_coberta.replace(false) {
            self.mudar_modo(Modo::Entrada);
        } else {
            self.mudar_modo(Modo::Pilula);
            self.mostrar_pendente();
        }
    }

    fn enviar(&self, acao: DoAluno) {
        atalaia_core::depuracao::anotar_com("aluno", || format!("para o agente: {acao:?}"));
        if let Some(ligacao) = &self.ligacao {
            ligacao.enviar(acao);
        }
    }

    /// Segundos de avaliação já passados, pela hora de início que veio do agente.
    fn decorrido_real(&self) -> u64 {
        let agora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        self.inicio_real
            .get()
            .map_or(0.0, |inicio| (agora - inicio).max(0.0)) as u64
    }

    /// A mensagem que chegou fora da pílula aparece quando ela volta.
    fn mostrar_pendente(self: &Rc<Self>) {
        let pendente = self.mensagem_pendente.borrow_mut().take();
        if let Some(texto) = pendente {
            self.mensagem(&texto);
        }
    }

    /// Recolhe o que o agente mandou e mostra.
    /// Ao vivo: mostra o campo da matrícula (conta do laboratório, "Não sou eu" ou sem resposta).
    fn pedir_matricula(&self) {
        let app = self.app();
        *self.achado.borrow_mut() = None;
        *self.digitada.borrow_mut() = None;
        app.set_matricula("".into());
        app.set_pedir_matricula(true);
        app.set_pedir_nome(false);
        app.set_busca(0);
        app.set_aviso_entrada(AVISO_NAO_ENCONTRADA.into());
        app.set_passo(0);
        app.invoke_focar();
    }

    /// Ao vivo: o aluno digitou a matrícula e teclou Enter. O agente leva à central, que responde
    /// com o nome da lista (`ParaTela::Aluno`).
    fn informar_matricula(&self, texto: &str) {
        if self.app().get_pedir_nome() {
            let valor = serde_nome(texto);
            if let Some(acao) = valor {
                self.app().set_busca(0);
                self.enviar(acao);
            } else {
                self.app()
                    .set_aviso_entrada("Informe um nome com 2 a 80 letras, sem números.".into());
                self.app().set_busca(2);
            }
            return;
        }
        let matricula: String = texto.chars().filter(|c| c.is_ascii_digit()).collect();
        if !(4..=20).contains(&matricula.len()) {
            self.app().set_aviso_entrada(AVISO_NAO_ENCONTRADA.into());
            self.app().set_busca(2);
            return;
        }
        *self.digitada.borrow_mut() = Some(matricula.clone());
        self.app().set_busca(0);
        self.enviar(DoAluno::Identificar { matricula });
    }

    fn receber(self: &Rc<Self>) {
        let Some(ligacao) = &self.ligacao else { return };
        let novidades: Vec<ParaTela> = std::iter::from_fn(|| ligacao.proxima()).collect();
        for novidade in novidades {
            self.aplicar(novidade);
        }
    }

    fn aplicar(self: &Rc<Self>, novidade: ParaTela) {
        atalaia_core::depuracao::anotar_com("aluno", || format!("do agente: {novidade:?}"));
        let app = self.app();
        let modo = self.modo.get();
        match novidade {
            ParaTela::Sessao {
                estado,
                disciplina,
                turma,
                professor,
                inicio,
                permitidos,
                ..
            } => {
                let sites: Vec<slint::SharedString> =
                    permitidos.iter().map(|s| s.as_str().into()).collect();
                app.set_permitidos(slint::ModelRc::new(slint::VecModel::from(sites)));
                let sigla = turma
                    .split(" · ")
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&disciplina)
                    .to_string();
                app.set_sigla(sigla.into());
                app.set_disciplina(disciplina.as_str().into());
                if !professor.is_empty() {
                    app.set_professor(professor.into());
                }
                if inicio > 0.0 {
                    self.inicio_real.set(Some(inicio));
                }
                match estado.as_str() {
                    "pausada" if !self.pausada.get() => {
                        // O tempo para: guarda o que já passou e para de contar.
                        self.pausada.set(true);
                        app.set_pausada(true);
                        if self.inicio.get().is_some() {
                            self.decorrido_base.set(self.segundos());
                            self.inicio.set(None);
                        }
                        self.cobrir();
                    }
                    "iniciada" if self.pausada.get() => {
                        self.pausada.set(false);
                        app.set_pausada(false);
                        if !self.na_entrada() {
                            self.iniciar_sessao(self.decorrido_base.get());
                        }
                        self.descobrir();
                    }
                    "encerrada" if modo != Modo::Encerrada => { self.fechar_captura(None); self.executar("encerrada"); },
                    _ => {}
                }
            }
            ParaTela::Aluno { matricula, nome } => {
                let digitada = self.digitada.borrow().clone();
                match digitada {
                    // Resposta atrasada ao login do Windows: vale a matrícula digitada.
                    Some(d) if d != matricula => return,
                    Some(_) => {}
                    // Conta do laboratório (como "aluno"), não a matrícula: o aluno digita a dele.
                    None if !parece_matricula(&matricula) => {
                        if self.na_entrada() {
                            self.pedir_matricula();
                        }
                        return;
                    }
                    None => {}
                }
                if nome.trim().is_empty() {
                    *self.digitada.borrow_mut() = Some(matricula);
                    app.set_pedir_matricula(true);
                    app.set_pedir_nome(true);
                    app.set_matricula("".into());
                    app.set_busca(0);
                    app.set_passo(0);
                    app.invoke_focar();
                    return;
                }
                app.set_pedir_nome(false);
                app.set_matricula(matricula.as_str().into());
                let turma = Turma {
                    lista_simulada: false,
                    alunos_esperados: None,
                    disciplina: app.get_disciplina().to_string(),
                    sigla: app.get_sigla().to_string(),
                    professor: app.get_professor().to_string(),
                    codigo: String::new(),
                    curso: String::new(),
                    horario: String::new(),
                    laboratorio: app.get_laboratorio().to_string(),
                    duracao_min: 0,
                    alunos: Vec::new(),
                };
                let matiz = matricula
                    .bytes()
                    .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32))
                    % 360;
                let aluno = Aluno {
                    nome: if nome.is_empty() {
                        matricula.clone()
                    } else {
                        nome
                    },
                    matricula,
                    curso: String::new(),
                    matiz: matiz as u16,
                };
                self.preencher_aluno(&aluno, &turma);
                // O professor já vem do agente; `preencher_aluno` abrevia o da turma simulada.
                app.set_professor(turma.professor.as_str().into());
                app.set_curso_turma(turma.sigla.as_str().into());
                *self.achado.borrow_mut() = Some((aluno, turma));
                if self.na_entrada() {
                    app.set_busca(1);
                }
            }
            // Matrícula em uso em outra máquina, já entregue, ou volta não autorizada: o aluno vê
            // o motivo e digita de novo. Já identificado, só chega quando a prova deixou de ser
            // desta máquina (o professor autorizou a volta em outra): volta à entrada com o motivo.
            ParaTela::AlunoRecusado { motivo } => {
                if !self.na_entrada() {
                    if matches!(modo, Modo::Encerrada | Modo::PaginaBloqueio) {
                        return;
                    }
                    self.sair_da_avaliacao();
                }
                self.pedir_matricula();
                app.set_aviso_entrada(motivo.into());
                app.set_busca(2);
            }
            // A prova já tinha começado: só continua quando o professor autorizar. A resposta
            // (aceita ou recusada) chega como `Aluno` ou `AlunoRecusado`.
            ParaTela::AlunoAguardando { motivo } => {
                if !self.na_entrada() {
                    if matches!(modo, Modo::Encerrada | Modo::PaginaBloqueio) {
                        return;
                    }
                    self.sair_da_avaliacao();
                }
                *self.achado.borrow_mut() = None;
                app.set_pedir_nome(false);
                app.set_passo(0);
                app.set_aviso_entrada(motivo.into());
                app.set_busca(3);
                app.invoke_focar();
            }
            ParaTela::PedirCaptura { id, imagem } => self.pedir_captura(id, &imagem),
            ParaTela::CancelarCaptura { id } => self.fechar_captura(Some(&id)),
            ParaTela::Mensagem { texto, .. } => {
                if modo == Modo::Pilula {
                    self.mensagem(&texto);
                } else {
                    *self.mensagem_pendente.borrow_mut() = Some(texto);
                }
            }
            ParaTela::BloquearTela { bloquear, .. } => {
                self.bloqueio.set(bloquear);
                if bloquear {
                    self.cobrir();
                } else {
                    self.descobrir();
                }
            }
            ParaTela::ChamadoAtendido => {
                if modo == Modo::Pilula && self.chamado.get() {
                    self.chamado_atendido();
                }
            }
            ParaTela::SiteBloqueado { dominio } => {
                if modo == Modo::Pilula {
                    self.site_bloqueado(&dominio);
                }
            }
            ParaTela::Monitorado => {
                if self.achado.borrow().is_some() && self.na_entrada() {
                    self.entrada_coberta.set(false);
                    let decorrido = self.decorrido_real();
                    self.iniciar_sessao(decorrido);
                    if self.pausada.get() {
                        self.decorrido_base.set(decorrido);
                        self.inicio.set(None);
                    }
                    self.mudar_modo(if self.pausada.get() || self.bloqueio.get() {
                        Modo::Bloqueada
                    } else {
                        Modo::Pilula
                    });
                }
            }
            ParaTela::Encerrar => {
                self.fechar_captura(None);
                let _ = slint::quit_event_loop();
            }
        }
    }

    // ------------------------------------------------------------ Janela

    /// Fechar: a pílula e as telas bloqueadas não fecham; a janela de transmissão volta à pílula.
    fn fechar(self: &Rc<Self>) {
        match self.modo.get() {
            Modo::Entrada | Modo::Encerrada => janela::fechar(self.app().window()),
            Modo::TransmissaoJanela | Modo::PaginaBloqueio => self.mudar_modo(Modo::Pilula),
            Modo::Pilula | Modo::Bloqueada | Modo::TransmissaoCheia => {}
        }
    }
}

fn main() -> Result<(), slint::PlatformError> {
    atalaia_core::depuracao::anotar_partida("aluno", env!("CARGO_PKG_VERSION"));
    renderizador::configurar()?;
    let app = App::new()?;

    match std::env::var("ATALAIA_TEMA").as_deref() {
        Ok("claro") => app.global::<Theme>().set_modo(0),
        Ok("escuro") => app.global::<Theme>().set_modo(1),
        _ => {}
    }
    // Ligado ao agente quando ele abriu o app (ou com ATALAIA_SESSAO_SIMULADA=1); sem ele, é a
    // demonstração de sempre. As cenas de captura são sempre a demonstração.
    // O agente abre o app com `--agente`; aberto à mão, nem espera o núcleo (até 10 s).
    let pelo_agente = std::env::args().any(|a| a == "--agente")
        || (DEMONSTRACAO && std::env::var("ATALAIA_SESSAO_SIMULADA").is_ok_and(|v| v == "1"));
    let cena = if DEMONSTRACAO {
        std::env::var("ATALAIA_CENA").ok()
    } else {
        None
    };
    let ligacao = if cena.is_some() || !pelo_agente {
        None
    } else {
        match atalaia_sessao::conectar() {
            Ok(ligacao) => {
                atalaia_core::depuracao::anotar("aluno", "ligado ao agente");
                Some(ligacao)
            }
            Err(motivo) => {
                let depois = if DEMONSTRACAO {
                    "abrindo a demonstração"
                } else {
                    "o Atalaia não está ativo"
                };
                atalaia_core::depuracao::anotar(
                    "aluno",
                    &format!("sem agente ({motivo}); {depois}"),
                );
                eprintln!("atalaia-aluno: sem agente ({motivo}); {depois}");
                None
            }
        }
    };
    if ligacao.is_some() {
        let maquina = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .or_else(|_| std::fs::read_to_string("/etc/hostname").map(|h| h.trim().to_string()))
            .unwrap_or_default();
        app.set_ao_vivo(true);
        app.set_laboratorio("IFRN".into());
        app.set_pc(maquina.into());
    } else if DEMONSTRACAO {
        app.set_laboratorio(suap::LABORATORIO.into());
        app.set_pc(PC.into());
        // Os sites liberados de uma avaliação de exemplo, mais um endereço grande.
        let sites: Vec<slint::SharedString> = suap::sites_permitidos_padrao()
            .into_iter()
            .chain([
                "docs.python.org".into(),
                "developer.mozilla.org".into(),
                "docs.oracle.com".into(),
                "moodle.pfe.ifrn.edu.br/course/view.php?id=4821-programacao-orientada-a-objetos"
                    .into(),
            ])
            .map(Into::into)
            .collect();
        app.set_permitidos(slint::ModelRc::new(slint::VecModel::from(sites)));
    } else {
        // Nada de aluno, turma ou laboratório inventados: só o aviso de que não há agente.
        app.set_inativo(true);
    }
    app.set_demonstracao(DEMONSTRACAO);
    app.set_fonte_mono(
        if cfg!(windows) {
            "Consolas"
        } else {
            "monospace"
        }
        .into(),
    );

    let ctx = Rc::new(Ctx {
        app: app.as_weak(),
        modo: Cell::new(Modo::Entrada),
        achado: RefCell::new(None),
        inicio: Cell::new(None),
        decorrido_base: Cell::new(0),
        expandida: Cell::new(false),
        fixada: Cell::new(false),
        demo: Cell::new(false),
        maximizada: Cell::new(false),
        chamado: Cell::new(false),
        ligacao,
        inicio_real: Cell::new(None),
        pausada: Cell::new(false),
        bloqueio: Cell::new(false),
        entrada_coberta: Cell::new(false),
        #[cfg(windows)]
        ultimo_erro_area: Cell::new(None),
        mensagem_pendente: RefCell::new(None),
        captura_pendente: RefCell::new(None),
        digitada: RefCell::new(None),
        aberto_em: Instant::now(),
        t_relogio: Timer::default(),
        t_expandir: Timer::default(),
        t_recolher: Timer::default(),
        t_encolher: Timer::default(),
        t_aviso: Timer::default(),
        t_acao: Timer::default(),
        t_geometria: Timer::default(),
        t_janela: Timer::default(),
    });

    // Entrada
    app.on_matricula_editada({
        let ctx = ctx.clone();
        move |t| {
            if ctx.ligacao.is_none() && DEMONSTRACAO {
                ctx.validar(&t)
            }
        }
    });
    app.on_matricula_informada({
        let ctx = ctx.clone();
        move |t| ctx.informar_matricula(&t)
    });
    app.on_sou_eu({
        let ctx = ctx.clone();
        move || {
            ctx.app().set_passo(1);
            ctx.app().invoke_focar();
        }
    });
    app.on_nao_sou_eu({
        let ctx = ctx.clone();
        move || {
            let app = ctx.app();
            if ctx.ligacao.is_some() {
                // O professor é avisado; o aluno digita a própria matrícula.
                ctx.enviar(DoAluno::NaoSouEu);
                ctx.pedir_matricula();
                return;
            }
            app.set_matricula("".into());
            app.set_busca(0);
            app.invoke_focar();
        }
    });
    app.on_outra_matricula({
        let ctx = ctx.clone();
        move || ctx.pedir_matricula()
    });
    app.on_voltar({
        let ctx = ctx.clone();
        move || {
            ctx.app().set_passo(0);
            ctx.app().invoke_focar();
        }
    });
    app.on_ciente({
        let ctx = ctx.clone();
        move || {
            ctx.enviar(DoAluno::Ciente);
            let decorrido = if ctx.ligacao.is_some() {
                ctx.decorrido_real()
            } else {
                0
            };
            ctx.iniciar_sessao(decorrido);
            if ctx.pausada.get() {
                ctx.decorrido_base.set(decorrido);
                ctx.inicio.set(None);
            }
            if ctx.pausada.get() || ctx.bloqueio.get() {
                ctx.mudar_modo(Modo::Bloqueada);
            } else {
                ctx.mudar_modo(Modo::Pilula);
                // A prova começou: primeiro os sites que pode abrir (uma mensagem pendente vem por cima).
                ctx.ver_sites();
                ctx.mostrar_pendente();
            }
        }
    });
    app.on_ver_sites({
        let ctx = ctx.clone();
        move || ctx.ver_sites()
    });

    // Pílula e demonstração
    app.on_pilula_hover({
        let ctx = ctx.clone();
        move |h| ctx.hover(h)
    });
    app.on_mensagem_ok({
        let ctx = ctx.clone();
        move || ctx.recolher()
    });
    app.on_chamar({
        let ctx = ctx.clone();
        move || ctx.alternar_chamado()
    });
    app.on_sair_bloqueio({
        let ctx = ctx.clone();
        move || ctx.mudar_modo(Modo::Pilula)
    });
    app.on_terminar({
        let ctx = ctx.clone();
        move || ctx.pedir_termino()
    });
    app.on_cancelar_termino({
        let ctx = ctx.clone();
        move || ctx.cancelar_termino()
    });
    app.on_confirmar_termino({
        // Fora da pilha do clique: a tela que disparou o callback deixa de existir.
        let ctx = ctx.clone();
        move || {
            let c = ctx.clone();
            ctx.t_acao
                .start(TimerMode::SingleShot, Duration::ZERO, move || c.terminar());
        }
    });
    app.on_alternar_demo({
        let ctx = ctx.clone();
        move || ctx.alternar_demo()
    });
    app.on_demo({
        let ctx = ctx.clone();
        move |a| ctx.acionar(&a)
    });

    // Janela sem moldura
    app.on_arrastar({
        let ctx = ctx.clone();
        move || janela::arrastar(ctx.app().window())
    });
    app.on_minimizar({
        let ctx = ctx.clone();
        move || janela::minimizar(ctx.app().window())
    });
    app.on_maximizar({
        let ctx = ctx.clone();
        move || {
            let app = ctx.app();
            janela::alternar_maximizar(app.window());
            let max = !ctx.maximizada.get();
            ctx.maximizada.set(max);
            app.set_maximizada(max);
        }
    });
    app.on_fechar({
        let ctx = ctx.clone();
        move || ctx.fechar()
    });
    app.on_redimensionar({
        let ctx = ctx.clone();
        move |d| geometria::redimensionar(ctx.app().window(), &d)
    });
    app.window().on_close_requested({
        let ctx = ctx.clone();
        move || match ctx.modo.get() {
            Modo::Entrada | Modo::Encerrada => slint::CloseRequestResponse::HideWindow,
            Modo::TransmissaoJanela => {
                ctx.mudar_modo(Modo::Pilula);
                slint::CloseRequestResponse::KeepWindowShown
            }
            _ => slint::CloseRequestResponse::KeepWindowShown,
        }
    });

    // Cronômetro: recalcula a partir do relógio monotônico (não acumula atraso).
    ctx.t_relogio
        .start(TimerMode::Repeated, Duration::from_millis(250), {
            let ctx = ctx.clone();
            move || ctx.tique()
        });

    app.show()?;
    geometria::aplicar(&ctx, true);
    app.invoke_focar();
    #[cfg(feature = "demonstracao")]
    if let Some(nome) = cena {
        // Depois do primeiro quadro, para a janela já existir quando a cena a redimensiona.
        let ctx = ctx.clone();
        Timer::single_shot(Duration::from_millis(200), move || {
            cena::aplicar(&ctx, &nome)
        });
    }
    let fim = slint::run_event_loop();
    if ctx.ligacao.is_some() {
        atalaia_sessao::encerrar();
    }
    fim
}
