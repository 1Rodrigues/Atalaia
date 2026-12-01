//! Tamanho, posição e nível da janela para cada modo do app do aluno.
//!
//! O tamanho é dirigido pelas restrições (mín./máx.) da janela no Slint: quando mudam, o Slint
//! redimensiona a janela. Janelas de tamanho fixo (mín. = máx.) também ficam flutuantes em
//! gerenciadores em mosaico. Em Wayland, posição e "sempre no topo" não existem no protocolo e
//! alguns compositores recusam o redimensionamento pelo cliente; o alvo é o Windows.

use std::rc::Rc;
use std::time::Duration;

use slint::winit_030::{WinitWindowAccessor, winit};
use slint::{ComponentHandle, LogicalSize, PhysicalPosition, TimerMode};
use winit::window::ResizeDirection;

use crate::{Ctx, Modo};

/// Largura fixa da janela da pílula: o cartão cresce para a esquerda e para baixo dentro dela,
/// então só a altura muda e o canto superior direito nunca se move.
const LARGURA_PILULA: f32 = 316.0;
const ALTURA_PILULA: f32 = 36.0;
/// Distância da pílula até as bordas do monitor.
const FOLGA_CANTO: f32 = 12.0;
const SEM_LIMITE: f32 = 100_000.0;

enum Ancora {
    Centro,
    CantoSuperiorDireito,
}

/// Aplica tamanho/nível da janela para o estado atual. `troca_de_modo` também reposiciona.
pub fn aplicar(ctx: &Rc<Ctx>, troca_de_modo: bool) {
    let app = ctx.app();
    let modo = ctx.modo.get();
    ctx.t_janela.stop();

    // A identificação também fica na frente: atrás de um navegador em tela cheia, o aluno não a vê
    // e segue sem confirmar (e sem ser acompanhado) a avaliação inteira.
    app.set_no_topo(matches!(
        modo,
        Modo::Entrada | Modo::Pilula | Modo::Bloqueada | Modo::TransmissaoCheia
    ));
    // A pílula é um indicador, não uma janela de trabalho: fica fora da barra de tarefas.
    #[cfg(windows)]
    {
        use winit::platform::windows::WindowExtWindows;
        let fora_da_barra = modo == Modo::Pilula;
        app.window()
            .with_winit_window(|w| w.set_skip_taskbar(fora_da_barra));
    }

    if modo.tela_cheia() {
        // Primeiro solta as restrições de tamanho; a tela cheia entra no quadro seguinte
        // (o Slint não atualiza restrições enquanto a janela está em tela cheia).
        app.set_jan_min_w(1.0);
        app.set_jan_min_h(1.0);
        app.set_jan_max_w(SEM_LIMITE);
        app.set_jan_max_h(SEM_LIMITE);
        let ctx2 = ctx.clone();
        ctx.t_janela.start(
            TimerMode::SingleShot,
            Duration::from_millis(40),
            move || {
                let app = ctx2.app();
                app.set_tela(ctx2.modo.get().nome().into());
                // No Windows, mantém a mesma janela sem moldura cobrindo o monitor. Alternar
                // o fullscreen nativo de uma janela transparente pode deixar uma faixa de título
                // e danificar a transparência ao voltar à pílula (winit 0.30, issue #4733).
                #[cfg(windows)]
                cobrir_monitor(&app);
                #[cfg(not(windows))]
                app.window().set_fullscreen(true);
                app.invoke_focar();
            },
        );
        return;
    }

    let margem = app.get_pilula_margem();
    let (tamanho, fixa, ancora) = match modo {
        Modo::Entrada => (LogicalSize::new(420.0, 560.0), true, Ancora::Centro),
        Modo::Encerrada => (LogicalSize::new(420.0, 520.0), true, Ancora::Centro),
        Modo::TransmissaoJanela => (LogicalSize::new(960.0, 600.0), false, Ancora::Centro),
        Modo::PaginaBloqueio => (LogicalSize::new(900.0, 600.0), false, Ancora::Centro),
        _ => {
            let conteudo = if ctx.demo.get() {
                ALTURA_PILULA + 8.0 + app.get_demo_altura()
            } else if ctx.expandida.get() {
                app.get_pilula_altura()
            } else {
                ALTURA_PILULA
            };
            (
                LogicalSize::new(
                    LARGURA_PILULA + 2.0 * margem,
                    conteudo.ceil() + 2.0 * margem,
                ),
                true,
                Ancora::CantoSuperiorDireito,
            )
        }
    };

    if fixa || troca_de_modo {
        app.set_jan_min_w(tamanho.width);
        app.set_jan_min_h(tamanho.height);
        app.set_jan_max_w(tamanho.width);
        app.set_jan_max_h(tamanho.height);
    }
    if !fixa && troca_de_modo {
        // Redimensionável: entra no tamanho inicial (como janela fixa) e, no quadro seguinte,
        // as restrições relaxam para um mínimo confortável sem máximo.
        let ctx2 = ctx.clone();
        ctx.t_janela.start(
            TimerMode::SingleShot,
            Duration::from_millis(60),
            move || {
                let app = ctx2.app();
                app.set_jan_min_w(640.0);
                app.set_jan_min_h(400.0);
                app.set_jan_max_w(SEM_LIMITE);
                app.set_jan_max_h(SEM_LIMITE);
                // Reforça o tamanho inicial: há gerenciadores que ainda não aplicaram o tamanho fixo.
                app.window().set_size(tamanho);
            },
        );
    }

    if troca_de_modo {
        posicionar(&app, tamanho, &ancora);
    }
}

/// Cobertura sem mudar estilos nativos. Também acompanha mudanças de resolução/DPI.
#[cfg(windows)]
pub fn cobrir_monitor(app: &crate::App) {
    let janela = app.window();
    let area = janela
        .with_winit_window(|w| {
            w.current_monitor()
                .or_else(|| w.primary_monitor())
                .map(|m| (m.position(), m.size()))
        })
        .flatten();
    let Some((origem, tamanho)) = area else {
        return;
    };
    let posicao = PhysicalPosition::new(origem.x, origem.y);
    let tamanho = slint::PhysicalSize::new(tamanho.width, tamanho.height);
    if janela.position() != posicao {
        janela.set_position(posicao);
    }
    if janela.size() != tamanho {
        janela.set_size(tamanho);
    }
}

fn posicionar(app: &crate::App, tamanho: LogicalSize, ancora: &Ancora) {
    let janela = app.window();
    let monitor = janela
        .with_winit_window(|w| {
            w.current_monitor()
                .or_else(|| w.primary_monitor())
                .map(|m| (m.position(), m.size()))
        })
        .flatten();
    let Some((origem, area)) = monitor else {
        return;
    };
    let escala = janela.scale_factor();
    let (larg, alt) = (tamanho.width * escala, tamanho.height * escala);
    let (x, y) = match ancora {
        Ancora::Centro => (
            (area.width as f32 - larg) / 2.0,
            (area.height as f32 - alt) / 2.0,
        ),
        Ancora::CantoSuperiorDireito => {
            let recuo = (FOLGA_CANTO - app.get_pilula_margem()) * escala;
            (area.width as f32 - larg - recuo, recuo)
        }
    };
    janela.set_position(PhysicalPosition::new(
        origem.x + x.round() as i32,
        origem.y + y.round() as i32,
    ));
}

/// Redimensiona a janela sem moldura a partir de uma alça ("n", "se", ...).
pub fn redimensionar(janela: &slint::Window, direcao: &str) {
    let direcao = match direcao {
        "n" => ResizeDirection::North,
        "s" => ResizeDirection::South,
        "w" => ResizeDirection::West,
        "e" => ResizeDirection::East,
        "nw" => ResizeDirection::NorthWest,
        "ne" => ResizeDirection::NorthEast,
        "sw" => ResizeDirection::SouthWest,
        _ => ResizeDirection::SouthEast,
    };
    janela.with_winit_window(|w| {
        let _ = w.drag_resize_window(direcao);
    });
}
