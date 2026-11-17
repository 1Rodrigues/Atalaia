#[path = "../../../ui/janela.rs"]
#[allow(dead_code)]
mod janela;
slint::include_modules!();

fn main() {
    App::new().unwrap().run().unwrap();
}
