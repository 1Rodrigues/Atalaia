// Janela de aviso ao aluno em egui/eframe: desenhada pelo próprio programa, sem navegador.
use eframe::egui;

fn main() -> eframe::Result {
    let opcoes = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Avaliação monitorada — Atalaia")
            .with_inner_size([520.0, 260.0])
            .with_always_on_top(),
        ..Default::default()
    };
    let mut avisou = false;
    eframe::run_ui_native("Atalaia", opcoes, move |ui, _frame| {
        ui.heading("Este computador está sendo monitorado");
        ui.add_space(8.0);
        ui.label("Olá, Ana Beatriz · 20231094040");
        ui.label("Programação Web · Prof.ª Marta Lima · até 14:30");
        ui.add_space(12.0);
        if ui.button("Estou ciente").clicked() {
            std::process::exit(0);
        }
        if !avisou {
            avisou = true;
            println!("pronto");
        }
    })
}
