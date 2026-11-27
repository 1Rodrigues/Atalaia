//! Instalador do Atalaia num computador de aluno: a última etapa do `Atalaia-Setup.exe`.
//!
//! A chave de instalação (`atalaia-chave.atalaia`, gerada na instalação do PC da mesa do
//! professor) fica ao lado do Setup; o instalador acha sozinho. Ela traz o código de pareamento
//! e os laboratórios. O técnico escolhe o laboratório e clica no PC na planta, e o instalador
//! chama, ao lado dele, `atalaia-agente instalar --codigo … --laboratorio … --pc …`.
//!
//!   atalaia-instalador [ARQUIVO | --chave ARQUIVO] [--procurar-em PASTA] [--direto]
//!                      [--laboratorio LAB03 --pc 7 | --manter-lugar]
//!
//! `--direto`: já roda como administrador (pelo Setup), chama o agente sem pedir o UAC de novo.
//! Com `--laboratorio` e `--pc`, instala sem abrir a janela (instalação silenciosa do Setup).
//! Com `--manter-lugar`, também sem janela: liga o agente já instalado à mesa da chave, no mesmo
//! lugar da planta (atualização com uma chave nova ao lado do Setup, depois de "Gerar nova chave").
//! Ainda aceita o `atalaia-pareamento.txt` das versões anteriores.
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

/// O que sai de um arquivo de chave (ou do pareamento antigo): o código para o agente, os
/// laboratórios (quando vêm) e uma frase para o técnico conferir de onde a chave veio.
struct Chave {
    codigo: String,
    labs: Option<Vec<Laboratorio>>,
    origem: String,
}

fn ler_chave(caminho: &std::path::Path) -> Result<Chave, String> {
    let bytes = std::fs::read(caminho).map_err(|e| format!("não consegui ler {}: {e}", caminho.display()))?;
    let texto = String::from_utf8_lossy(&bytes);
    if texto.contains(atalaia_central::chave::PREFIXO) {
        let chave = atalaia_central::chave::decifrar(&texto)?;
        let labs = (!chave.labs.trim().is_empty()).then(|| lab::ler(&chave.labs)).filter(|l| !l.is_empty());
        return Ok(Chave {
            codigo: chave.codigo,
            labs,
            origem: format!("Da mesa {}, gerada em {}.", chave.computador, chave.criada),
        });
    }
    match achar_codigo(&texto) {
        Some(codigo) if codigo_valido(&codigo) => Ok(Chave {
            codigo,
            labs: labs_do_arquivo(&texto),
            origem: "Código de pareamento de uma versão anterior.".into(),
        }),
        _ => Err("este arquivo não é uma chave de instalação do Atalaia".into()),
    }
}

/// Onde procurar a chave quando ninguém disse qual: a pasta do Setup (`--procurar-em`) e a
/// pasta deste programa. Também vale o pareamento antigo ao lado.
fn chave_ao_lado(pastas: &[PathBuf]) -> Option<PathBuf> {
    pastas.iter().find_map(|p| {
        atalaia_central::chave::procurar(p).or_else(|| Some(p.join("atalaia-pareamento.txt")).filter(|a| a.is_file()))
    })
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
fn instalar(codigo: &str, laboratorio: &str, pc: u32, direto: bool) -> Result<String, String> {
    let exe = agente();
    let pc = pc.to_string();
    if cfg!(windows) && direto {
        let saida = std::process::Command::new(&exe)
            .args(["instalar", "--codigo", codigo, "--laboratorio", laboratorio, "--pc", &pc])
            .output()
            .map_err(|e| format!("não consegui chamar {}: {e}", exe.display()))?;
        return if saida.status.success() {
            Ok(format!("Pronto: {laboratorio}, PC {pc}. A máquina aparece no painel do professor em alguns segundos."))
        } else {
            let texto = format!("{}{}", String::from_utf8_lossy(&saida.stderr), String::from_utf8_lossy(&saida.stdout));
            Err(format!("O agente não instalou: {}", texto.trim()))
        };
    }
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

/// O agente instalou: a janela fecha com código 0 e o Setup mostra sucesso; senão, código 2.
static INSTALADO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct Estado {
    labs: Vec<Laboratorio>,
    direto: bool,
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

/// Lê a chave e mostra de onde ela veio; os laboratórios dela substituem os de fábrica.
fn abrir_chave(app: &App, estado: &Rc<RefCell<Estado>>, caminho: &std::path::Path) {
    match ler_chave(caminho) {
        Ok(chave) => {
            app.set_codigo(chave.codigo.into());
            app.set_codigo_estado(1);
            app.set_chave_origem(chave.origem.into());
            if let Some(labs) = chave.labs {
                estado.borrow_mut().labs = labs;
                app.set_origem_labs("Laboratórios do painel do professor".into());
                mostrar_labs(app, &estado.borrow());
            }
        }
        Err(erro) => {
            app.set_codigo("".into());
            app.set_codigo_estado(2);
            app.set_chave_origem(erro.into());
        }
    }
}

fn mostrar_labs(app: &App, estado: &Estado) {
    let nomes: Vec<SharedString> = estado.labs.iter().map(|l| format!("{} · {}", l.nome, l.prefixo).into()).collect();
    app.set_labs(ModelRc::new(VecModel::from(nomes)));
    mostrar_lab(app, estado, 0);
}

fn opcao(argumentos: &[String], nome: &str) -> Option<String> {
    argumentos.iter().position(|a| a == nome).and_then(|i| argumentos.get(i + 1)).filter(|v| !v.starts_with("--")).cloned()
}

/// Instalação sem janela: `--laboratorio` e `--pc` vieram na linha de comando.
fn instalar_sem_janela(chave: Option<PathBuf>, laboratorio: &str, pc: &str, direto: bool) -> Result<String, String> {
    let chave = ler_chave(&chave.ok_or("não achei a chave de instalação (atalaia-chave.atalaia) ao lado do Setup")?)?;
    let laboratorio = laboratorio.trim().to_uppercase();
    if !laboratorio_aceito(&laboratorio) {
        return Err(format!("laboratório \"{laboratorio}\" com caracteres que o agente não aceita"));
    }
    let pc: u32 = pc.trim().parse().ok().filter(|n| (1..=999).contains(n)).ok_or("--pc precisa ser um número de 1 a 999")?;
    instalar(&chave.codigo, &laboratorio, pc, direto)
}

/// Liga o agente já instalado à mesa da chave. Sem `--laboratorio`/`--pc`, o agente guarda o lugar
/// que já tinha na planta.
fn manter_lugar(chave: Option<PathBuf>, direto: bool) -> Result<String, String> {
    let chave = ler_chave(&chave.ok_or("não achei a chave de instalação (atalaia-chave.atalaia) ao lado do Setup")?)?;
    if !direto {
        return Err("--manter-lugar é para o Setup, que já roda como administrador (use com --direto)".into());
    }
    let exe = agente();
    let comando = if cfg!(windows) { "instalar" } else { "configurar" };
    let saida = std::process::Command::new(&exe)
        .args([comando, "--codigo", &chave.codigo])
        .output()
        .map_err(|e| format!("não consegui chamar {}: {e}", exe.display()))?;
    if saida.status.success() {
        Ok(format!("Agente ligado à chave nova, no mesmo lugar da planta. {}", chave.origem))
    } else {
        let texto = format!("{}{}", String::from_utf8_lossy(&saida.stderr), String::from_utf8_lossy(&saida.stdout));
        Err(format!("O agente não aceitou a chave: {}", texto.trim()))
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    let direto = argumentos.iter().any(|a| a == "--direto");
    let mut pastas: Vec<PathBuf> = opcao(&argumentos, "--procurar-em").map(PathBuf::from).into_iter().collect();
    pastas.extend(std::env::current_exe().ok().and_then(|e| e.parent().map(PathBuf::from)));
    // A chave vem pela linha de comando (arrastada sobre o instalador, "Abrir com") ou está ao lado.
    let indicada = opcao(&argumentos, "--chave")
        .or_else(|| argumentos.first().filter(|a| !a.starts_with("--")).cloned())
        .map(PathBuf::from);
    let chave = indicada.or_else(|| chave_ao_lado(&pastas)).filter(|c| c.is_file());

    if argumentos.iter().any(|a| a == "--manter-lugar") {
        match manter_lugar(chave, direto) {
            Ok(texto) => println!("{texto}"),
            Err(erro) => {
                eprintln!("atalaia-instalador: {erro}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    if let (Some(laboratorio), Some(pc)) = (opcao(&argumentos, "--laboratorio"), opcao(&argumentos, "--pc")) {
        match instalar_sem_janela(chave, &laboratorio, &pc, direto) {
            Ok(texto) => println!("{texto}"),
            Err(erro) => {
                eprintln!("atalaia-instalador: {erro}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    let app = App::new()?;
    match std::env::var("ATALAIA_TEMA").as_deref() {
        Ok("claro") => app.global::<Theme>().set_modo(0),
        Ok("escuro") => app.global::<Theme>().set_modo(1),
        _ => {}
    }
    app.set_pelo_setup(direto);
    let estado = Rc::new(RefCell::new(Estado { labs: lab::padrao(), direto }));
    mostrar_labs(&app, &estado.borrow());

    app.on_abrir_arquivo({
        let fraco = app.as_weak();
        let estado = estado.clone();
        move || {
            let Some(app) = fraco.upgrade() else { return };
            if let Some(caminho) = rfd::FileDialog::new()
                .set_title("Abrir a chave de instalação")
                .add_filter("Chave do Atalaia", &[atalaia_central::chave::EXTENSAO, "txt"])
                .pick_file()
            {
                abrir_chave(&app, &estado, &caminho);
            }
        }
    });

    app.on_fechar(|| {
        let _ = slint::quit_event_loop();
    });

    if let Some(caminho) = &chave {
        abrir_chave(&app, &estado, caminho);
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
            let direto = estado.borrow().direto;
            app.set_resultado(1);
            app.set_mensagem(if direto { "Instalando…" } else { "Instalando… confirme a pergunta do Windows." }.into());
            let fraco = app.as_weak();
            std::thread::spawn(move || {
                let resultado = instalar(&codigo, &l.prefixo, pc, direto);
                let _ = slint::invoke_from_event_loop(move || {
                    let Some(app) = fraco.upgrade() else { return };
                    match resultado {
                        Ok(texto) => {
                            INSTALADO.store(true, std::sync::atomic::Ordering::Release);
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
    app.run()?;
    if !INSTALADO.load(std::sync::atomic::Ordering::Acquire) {
        std::process::exit(2);
    }
    Ok(())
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
    fn le_a_chave_de_instalacao_e_o_pareamento_antigo() {
        let pasta = std::env::temp_dir().join(format!("atalaia-instalador-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        assert!(chave_ao_lado(std::slice::from_ref(&pasta)).is_none());
        let codigo = "ATL1-eyJ0IjoiYWJjIiwiZiI6IjAxMjMiLCJwIjo4NDQzfQ".to_string();
        let original = atalaia_central::chave::ChaveInstalacao {
            codigo: codigo.clone(),
            computador: "MESA-LAB03".into(),
            criada: "27/11/2026 14:03".into(),
            labs: lab::escrever(&lab::padrao()[..2]),
        };
        let arquivo = atalaia_central::chave::gravar(&original, &pasta).unwrap();
        assert_eq!(chave_ao_lado(std::slice::from_ref(&pasta)).unwrap(), arquivo);
        let lida = ler_chave(&arquivo).unwrap();
        assert_eq!(lida.codigo, codigo);
        assert_eq!(lida.labs.unwrap().len(), 2);
        assert!(lida.origem.contains("MESA-LAB03"));
        std::fs::write(pasta.join("outro.txt"), "nada aqui").unwrap();
        assert!(ler_chave(&pasta.join("outro.txt")).is_err());
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn laboratorio_so_com_o_que_o_agente_aceita() {
        assert!(laboratorio_aceito("LAB03"));
        assert!(laboratorio_aceito("Lab Redes_2"));
        assert!(!laboratorio_aceito("LAB\"; rm"));
        assert!(!laboratorio_aceito(""));
    }
}
