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

/// Cor do avatar simulado (no lugar da foto do SUAP): só duas cores lisas, verde e azul.
pub fn cor_avatar(matiz: u16) -> slint::Color {
    if matiz % 2 == 0 {
        slint::Color::from_rgb_u8(0x3a, 0x9d, 0x5b) // verde
    } else {
        slint::Color::from_rgb_u8(0x3b, 0x7d, 0xd8) // azul
    }
}
