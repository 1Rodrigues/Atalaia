//! Controles da janela sem moldura (arrastar, minimizar, maximizar, fechar).
//! Incluído pelos dois apps com `#[path = "../../../ui/janela.rs"] mod janela;`.

use slint::winit_030::WinitWindowAccessor;

pub fn arrastar(w: &slint::Window) {
    w.with_winit_window(|win| {
        let _ = win.drag_window();
    });
}

pub fn minimizar(w: &slint::Window) {
    w.set_minimized(true);
}

pub fn alternar_maximizar(w: &slint::Window) {
    w.set_maximized(!w.is_maximized());
}

pub fn fechar(w: &slint::Window) {
    let _ = w.hide();
}

/// Converte a matiz (0–360) do avatar simulado em uma cor.
pub fn cor_avatar(matiz: u16) -> slint::Color {
    let h = matiz as f32 / 60.0;
    let (s, v) = (0.55f32, 0.78f32);
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let f = |u: f32| ((u + m) * 255.0) as u8;
    slint::Color::from_rgb_u8(f(r), f(g), f(b))
}
