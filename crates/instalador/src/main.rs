//! Instalador do agente do Atalaia num PC do laboratório.
//!
//! O técnico cola o código de pareamento (ou abre o `atalaia-pareamento.txt` salvo no painel do
//! professor, que também traz os laboratórios cadastrados), escolhe o laboratório e clica no PC
//! na planta. O instalador chama, ao lado dele, `atalaia-agente instalar --codigo … --laboratorio
//! … --pc …` — no Windows com elevação (UAC), porque o agente instala dois serviços.
//! Fora do Windows (desenvolvimento), chama `atalaia-agente configurar` com as mesmas opções.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use atalaia_core::lab::{self, Laboratorio};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

slint::include_modules!();

/// Linha que separa, no arquivo de pareamento, os laboratórios do resto do texto.
const MARCA_LABS: &str = "--- laboratórios";

/// Procura o código `ATL1-…` num texto (colado ou lido do arquivo).
fn achar_codigo(texto: &str) -> Option<String> {
    texto.split_whitespace().find(|p| p.starts_with("ATL1-")).map(|p| p.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_').to_string())
}

/// O código tem o formato que o agente aceita: `ATL1-` + base64url de `{"t","f","p"}`.
fn codigo_valido(codigo: &str) -> bool {
    let Some(corpo) = codigo.strip_prefix("ATL1-") else { return false };
    let Some(bytes) = base64url(corpo) else { return false };
    let texto = String::from_utf8_lossy(&bytes);
    texto.starts_with('{') && texto.contains("\"t\"") && texto.contains("\"f\"") && texto.contains("\"p\"")
}

fn base64url(texto: &str) -> Option<Vec<u8>> {
    let mut saida = Vec::new();
    let (mut acumulado, mut bits) = (0u32, 0u32);
    for c in texto.bytes() {
        let valor = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' => continue,
            _ => return None,
        } as u32;
        acumulado = (acumulado << 6) | valor;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            saida.push((acumulado >> bits) as u8);
            acumulado &= (1 << bits) - 1;
        }
    }
    Some(saida)
}

/// Laboratórios que vêm depois da marca no arquivo de pareamento.
fn labs_do_arquivo(texto: &str) -> Option<Vec<Laboratorio>> {
    let (_, depois) = texto.split_once(MARCA_LABS)?;
    let corpo: String = depois.lines().skip(1).map(|l| format!("{}\n", l.trim())).collect();
    let labs = lab::ler(&corpo);
    (!corpo.trim().is_empty()).then_some(labs)
}

/// Executável do agente: ao lado do instalador ou no PATH.
fn agente() -> PathBuf {
    let nome = if cfg!(windows) { "atalaia-agente.exe" } else { "atalaia-agente" };
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join(nome)))
        .filter(|c| c.exists())
        .unwrap_or_else(|| PathBuf::from(nome))
}

/// Laboratório no formato que o agente aceita: 1 a 32 letras, números, espaço, `-` ou `_`.
fn laboratorio_aceito(prefixo: &str) -> bool {
    (1..=32).contains(&prefixo.chars().count())
        && prefixo.chars().all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
}

/// Chama o agente. `Ok` com o que mostrar ao técnico.
fn instalar(codigo: &str, laboratorio: &str, pc: u32) -> Result<String, String> {
    let exe = agente();
    let pc = pc.to_string();
    if cfg!(windows) {
        // Elevação pelo PowerShell: o UAC pergunta uma vez. Os valores já foram conferidos
        // (código em base64url, laboratório só com letras, números, espaço, - e _).
        let argumentos = format!("instalar --codigo {codigo} --laboratorio \"{laboratorio}\" --pc {pc}");
        let script = format!(
            "$p = Start-Process -FilePath '{}' -ArgumentList '{}' -Verb RunAs -Wait -PassThru -WindowStyle Hidden; exit $p.ExitCode",
            exe.display().to_string().replace('\'', "''"),
            argumentos.replace('\'', "''"),
        );
        let saida = std::process::Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()
            .map_err(|e| format!("não consegui chamar o PowerShell: {e}"))?;
        if saida.status.success() {
            Ok(format!("Agente instalado em {laboratorio}, PC {pc}. A máquina aparece no painel do professor em alguns segundos."))
        } else {
            let erro = String::from_utf8_lossy(&saida.stderr);
            Err(if erro.contains("canceled") || erro.contains("cancelada") {
                "A instalação foi cancelada na pergunta do Windows (é preciso ser administrador).".into()
            } else {
                format!("O agente não instalou (código {}). Confira se este instalador está na mesma pasta do atalaia-agente.exe.",
                        saida.status.code().unwrap_or(-1))
            })
        }
    } else {
        let saida = std::process::Command::new(&exe)
            .args(["configurar", "--codigo", codigo, "--laboratorio", laboratorio, "--pc", &pc])
            .output()
            .map_err(|e| format!("não consegui chamar {}: {e}", exe.display()))?;
        let texto = format!("{}{}", String::from_utf8_lossy(&saida.stdout), String::from_utf8_lossy(&saida.stderr));
        if saida.status.success() {
            Ok(format!("Agente configurado em {laboratorio}, PC {pc} (fora do Windows, só a configuração)."))
        } else {
            Err(texto.trim().to_string())
        }
    }
}

struct Estado {
    labs: Vec<Laboratorio>,
}

fn mostrar_lab(app: &App, estado: &Estado, i: usize) {
    let Some(l) = estado.labs.get(i) else { return };
    app.set_lab(i as i32);
    app.set_lab_nome(l.nome.as_str().into());
    app.set_prefixo(l.prefixo.as_str().into());
    app.set_fileiras(l.fileiras as i32);
    app.set_esquerda(l.esquerda as i32);
    app.set_direita(l.direita as i32);
    app.set_celulas(ModelRc::new(VecModel::from(l.celulas())));
    app.set_escolhido(-1);
    app.set_resultado(0);
    app.set_mensagem("".into());
}

/// Lê o código e os laboratórios do arquivo salvo pelo painel.
fn abrir_pareamento(app: &App, estado: &Rc<RefCell<Estado>>, caminho: &std::path::Path) {
    let Ok(texto) = std::fs::read_to_string(caminho) else {
        app.set_codigo_estado(2);
        return;
    };
    match achar_codigo(&texto) {
        Some(codigo) if codigo_valido(&codigo) => {
            app.set_codigo(codigo.into());
            app.set_codigo_estado(1);
        }
        _ => app.set_codigo_estado(2),
    }
    if let Some(labs) = labs_do_arquivo(&texto) {
        estado.borrow_mut().labs = labs;
        app.set_origem_labs("Laboratórios do painel do professor".into());
        mostrar_labs(app, &estado.borrow());
    }
}

fn mostrar_labs(app: &App, estado: &Estado) {
    let nomes: Vec<SharedString> = estado.labs.iter().map(|l| format!("{} · {}", l.nome, l.prefixo).into()).collect();
    app.set_labs(ModelRc::new(VecModel::from(nomes)));
    mostrar_lab(app, estado, 0);
}

fn main() -> Result<(), slint::PlatformError> {
    let app = App::new()?;
    match std::env::var("ATALAIA_TEMA").as_deref() {
        Ok("claro") => app.global::<Theme>().set_modo(0),
        Ok("escuro") => app.global::<Theme>().set_modo(1),
        _ => {}
    }
    let estado = Rc::new(RefCell::new(Estado { labs: lab::padrao() }));
    mostrar_labs(&app, &estado.borrow());

    app.on_codigo_editado({
        let fraco = app.as_weak();
        move |texto| {
            let Some(app) = fraco.upgrade() else { return };
            let estado_codigo = match achar_codigo(&texto) {
                Some(c) if codigo_valido(&c) => 1,
                _ if texto.trim().is_empty() => 0,
                _ => 2,
            };
            app.set_codigo_estado(estado_codigo);
        }
    });

    app.on_abrir_arquivo({
        let fraco = app.as_weak();
        let estado = estado.clone();
        move || {
            let Some(app) = fraco.upgrade() else { return };
            if let Some(caminho) = rfd::FileDialog::new()
                .set_title("Abrir o código de pareamento")
                .add_filter("Texto", &["txt"])
                .pick_file()
            {
                abrir_pareamento(&app, &estado, &caminho);
            }
        }
    });

    // O arquivo vem pela linha de comando (arrastado sobre o instalador, "Abrir com") ou está na
    // mesma pasta (o pendrive do técnico com o instalador, o agente e o código).
    let ao_lado = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.join("atalaia-pareamento.txt")));
    if let Some(caminho) = std::env::args_os().nth(1).map(PathBuf::from).or(ao_lado).filter(|c| c.exists()) {
        abrir_pareamento(&app, &estado, &caminho);
    }

    app.on_escolher_lab({
        let fraco = app.as_weak();
        let estado = estado.clone();
        move |i| {
            if let Some(app) = fraco.upgrade() {
                mostrar_lab(&app, &estado.borrow(), i as usize);
            }
        }
    });

    app.on_instalar({
        let fraco = app.as_weak();
        let estado = estado.clone();
        move || {
            let Some(app) = fraco.upgrade() else { return };
            let Some(codigo) = achar_codigo(&app.get_codigo()).filter(|c| codigo_valido(c)) else { return };
            let Some(l) = estado.borrow().labs.get(app.get_lab() as usize).cloned() else { return };
            if !laboratorio_aceito(&l.prefixo) {
                app.set_resultado(3);
                app.set_mensagem(format!("O prefixo \"{}\" tem caracteres que o agente não aceita.", l.prefixo).into());
                return;
            }
            let pc = app.get_escolhido() as u32 + 1;
            app.set_resultado(1);
            app.set_mensagem("Instalando… confirme a pergunta do Windows.".into());
            let fraco = app.as_weak();
            std::thread::spawn(move || {
                let resultado = instalar(&codigo, &l.prefixo, pc);
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(app) = fraco.upgrade() else { return };
                    match resultado {
                        Ok(texto) => {
                            app.set_resultado(2);
                            app.set_mensagem(texto.into());
                        }
                        Err(texto) => {
                            app.set_resultado(3);
                            app.set_mensagem(texto.into());
                        }
                    }
                });
            });
        }
    });

    // Em 1280x800 e 1366x768 o botão "Instalar" ficava abaixo da tela: maximiza.
    {
        let fraco = app.as_weak();
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            if let Some(app) = fraco.upgrade() {
                maximizar(&app, 20);
            }
        });
    }
    app.run()
}

/// Maximiza quando a janela do sistema já existe. No primeiro quadro ela ainda não existe, e
/// maximizar cedo demais deixava a janela "maximizada" pela metade no Windows.
fn maximizar(app: &App, tentativas: u32) {
    use slint::winit_030::WinitWindowAccessor;
    if app.window().with_winit_window(|_| ()).is_some() {
        app.window().set_maximized(true);
    } else if tentativas > 0 {
        let fraco = app.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_millis(100), move || {
            if let Some(app) = fraco.upgrade() {
                maximizar(&app, tentativas - 1);
            }
        });
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn acha_o_codigo_e_os_laboratorios_no_arquivo_do_painel() {
        // Código de verdade: base64url de {"t":"abc","f":"…","p":8443}.
        let corpo = "eyJ0IjoiYWJjIiwiZiI6IjAxMjMiLCJwIjo4NDQzfQ";
        let labs = lab::escrever(&lab::padrao()[..2]);
        let texto = format!("Código de pareamento do Atalaia\r\n\r\nATL1-{corpo}\r\n\r\n{MARCA_LABS} (para o instalador) ---\r\n{labs}");
        let codigo = achar_codigo(&texto).unwrap();
        assert_eq!(codigo, format!("ATL1-{corpo}"));
        assert!(codigo_valido(&codigo));
        assert!(!codigo_valido("ATL1-isto-nao-e-json"));
        assert!(!codigo_valido("XYZ"));
        let lidos = labs_do_arquivo(&texto).unwrap();
        assert_eq!(lidos.len(), 2);
        assert_eq!(lidos[0].prefixo, lab::padrao()[0].prefixo);
        assert!(labs_do_arquivo("sem marca").is_none());
    }

    #[test]
    fn laboratorio_so_com_o_que_o_agente_aceita() {
        assert!(laboratorio_aceito("LAB03"));
        assert!(laboratorio_aceito("Lab Redes_2"));
        assert!(!laboratorio_aceito("LAB\"; rm"));
        assert!(!laboratorio_aceito(""));
    }
}
