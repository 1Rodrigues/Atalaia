//! Janela vazia para medir o piso do Slint no mesmo backend e perfil dos aplicativos.
#![cfg_attr(windows, windows_subsystem = "windows")]
use slint::ComponentHandle;
slint::slint! {
    export component Piso inherits Window {
        title: "Atalaia · piso do Slint";
        width: 340px;
        height: 60px;
        no-frame: true;
        background: transparent;
    }
}
fn main() -> Result<(), slint::PlatformError> {
    if std::env::var_os("SLINT_BACKEND").is_none() {
        slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into()).select()?;
    }
    Piso::new()?.run()
}
