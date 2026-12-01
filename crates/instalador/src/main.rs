//! Instalador do Atalaia num computador de aluno: a última etapa do `Atalaia-Setup.exe`.
//!
//! Cada PC da mesa é de um laboratório e gera a chave dele (`atalaia-chave-LAB03.atalaia`), que
//! fica ao lado do Setup; o instalador acha sozinho todas as chaves da pasta (um pendrive pode
//! levar as de vários laboratórios). O técnico escolhe a sala (os laboratórios com chave) e a
//! cadeira (o PC na planta), e o instalador chama, ao lado dele,
//! `atalaia-agente instalar --codigo … --laboratorio … --pc …` com o código da chave daquela sala.
//! Uma chave da versão 0.4.0 (sem laboratório) ainda vale, para os laboratórios que traz.
//!
//!   atalaia-instalador [ARQUIVO | --chave ARQUIVO] [--procurar-em PASTA] [--direto]
//!                      [--laboratorio LAB03 --pc 7 | --manter-lugar | --diagnostico]
//!
//! `--direto`: já roda como administrador (pelo Setup), chama o agente sem pedir o UAC de novo.
//! Com `--laboratorio` e `--pc`, instala sem abrir a janela (instalação silenciosa do Setup).
//! Com `--manter-lugar`, também sem janela: liga o agente já instalado à chave do laboratório
//! dele, no mesmo lugar da planta (atualização com uma chave nova ao lado do Setup, depois de
//! "Gerar nova chave"). `--diagnostico`: o retrato da rede do modo de depuração.
//! Ainda aceita o `atalaia-pareamento.txt` das versões anteriores.
//! Fora do Windows (desenvolvimento), chama `atalaia-agente configurar` com as mesmas opções.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use atalaia_core::lab::{self, Laboratorio};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

#[path = "../../../ui/renderizador.rs"]
mod renderizador;

slint::include_modules!();

/// Linha que separa, no arquivo de pareamento, os laboratórios do resto do texto.
const MARCA_LABS: &str = "--- laboratórios";

/// Procura o código `ATL1-…` num texto (colado ou lido do arquivo).
fn achar_codigo(texto: &str) -> Option<String> {
    texto
        .split_whitespace()
        .find(|p| p.starts_with("ATL1-"))
        .map(|p| {
            p.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
                .to_string()
        })
}

/// O código tem o formato que o agente aceita: `ATL1-` + base64url de `{"t","f","p"}`.
fn codigo_valido(codigo: &str) -> bool {
    let Some(corpo) = codigo.strip_prefix("ATL1-") else {
        return false;
    };
    let Some(bytes) = base64url(corpo) else {
        return false;
    };
    let texto = String::from_utf8_lossy(&bytes);
    texto.starts_with('{')
        && texto.contains("\"t\"")
        && texto.contains("\"f\"")
        && texto.contains("\"p\"")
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
    /// Laboratório da chave (vazio nas chaves da versão 0.4.0 e no pareamento antigo).
    laboratorio: String,
    labs: Option<Vec<Laboratorio>>,
    origem: String,
}

fn ler_chave(caminho: &std::path::Path) -> Result<Chave, String> {
    let bytes = std::fs::read(caminho)
        .map_err(|e| format!("não consegui ler {}: {e}", caminho.display()))?;
    let texto = String::from_utf8_lossy(&bytes);
    if texto.contains(atalaia_central::chave::PREFIXO) {
        let chave = atalaia_central::chave::decifrar(&texto)?;
        let labs = (!chave.labs.trim().is_empty())
            .then(|| lab::ler(&chave.labs))
            .filter(|l| !l.is_empty());
        return Ok(Chave {
            codigo: chave.codigo,
            origem: if chave.laboratorio.is_empty() {
                format!("Da mesa {}, gerada em {}.", chave.computador, chave.criada)
            } else {
                format!(
                    "{}: da mesa {}, gerada em {}.",
                    chave.laboratorio, chave.computador, chave.criada
                )
            },
            laboratorio: chave.laboratorio,
            labs,
        });
    }
    match achar_codigo(&texto) {
        Some(codigo) if codigo_valido(&codigo) => Ok(Chave {
            codigo,
            laboratorio: String::new(),
            labs: labs_do_arquivo(&texto),
            origem: "Código de pareamento de uma versão anterior.".into(),
        }),
        _ => Err("este arquivo não é uma chave de instalação do Atalaia".into()),
    }
}

/// Todas as chaves das pastas (a mais nova primeiro em cada pasta) e o pareamento antigo.
fn chaves_ao_lado(pastas: &[PathBuf]) -> Vec<PathBuf> {
    let mut achadas: Vec<PathBuf> = Vec::new();
    for p in pastas {
        for c in atalaia_central::chave::procurar_todas(p) {
            if !achadas.contains(&c) {
                achadas.push(c);
            }
        }
        let antiga = p.join("atalaia-pareamento.txt");
        if antiga.is_file() && !achadas.contains(&antiga) {
            achadas.push(antiga);
        }
    }
    achadas
}

/// Uma sala que dá para escolher: o laboratório e o código da chave dele.
#[derive(Clone)]
struct Opcao {
    lab: Laboratorio,
    codigo: Option<String>,
    origem: String,
}

/// Salas a partir das chaves lidas. Com chaves de laboratório, uma sala por laboratório (vale a
/// chave mais nova de cada um). Só com chaves antigas (sem laboratório), os laboratórios da mais
/// nova, todos com o mesmo código. Sem chave, os laboratórios de fábrica, sem código.
fn opcoes(chaves: &[Chave]) -> Vec<Opcao> {
    let mut salas: Vec<Opcao> = Vec::new();
    for c in chaves.iter().filter(|c| !c.laboratorio.is_empty()) {
        if salas
            .iter()
            .any(|o| o.lab.prefixo.eq_ignore_ascii_case(&c.laboratorio))
        {
            continue;
        }
        let lab = lab::so_o_da_mesa(c.labs.clone().unwrap_or_default(), &c.laboratorio).remove(0);
        salas.push(Opcao {
            lab,
            codigo: Some(c.codigo.clone()),
            origem: c.origem.clone(),
        });
    }
    if !salas.is_empty() {
        return salas;
    }
    if let Some(c) = chaves.first() {
        return c
            .labs
            .clone()
            .unwrap_or_else(lab::padrao)
            .into_iter()
            .map(|lab| Opcao {
                lab,
                codigo: Some(c.codigo.clone()),
                origem: c.origem.clone(),
            })
            .collect();
    }
    lab::padrao()
        .into_iter()
        .map(|lab| Opcao {
            lab,
            codigo: None,
            origem: String::new(),
        })
        .collect()
}

/// Lê as chaves dos arquivos, deixando de lado (e anotando) as que não abrem.
fn ler_chaves(arquivos: &[PathBuf]) -> (Vec<Chave>, Vec<String>) {
    let mut chaves = Vec::new();
    let mut erros = Vec::new();
    for a in arquivos {
        match ler_chave(a) {
            Ok(c) => {
                depurar(|| {
                    format!(
                        "chave {}: laboratório {} · {}",
                        a.display(),
                        if c.laboratorio.is_empty() {
                            "nenhum (antiga)"
                        } else {
                            &c.laboratorio
                        },
                        c.origem
                    )
                });
                chaves.push(c)
            }
            Err(e) => {
                depurar(|| format!("chave {}: {e}", a.display()));
                erros.push(format!(
                    "{}: {e}",
                    a.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default()
                ));
            }
        }
    }
    (chaves, erros)
}

/// Lugar do agente já instalado neste computador (`config.json` do agente).
fn lugar_instalado() -> Option<String> {
    let pasta = std::env::var_os("ATALAIA_DADOS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let base = std::env::var_os("ProgramData")
                .map(PathBuf::from)
                .unwrap_or_else(|| r"C:\ProgramData".into());
            base.join("Atalaia").join("agente")
        });
    let texto = std::fs::read_to_string(pasta.join("config.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&texto).ok()?;
    v["local"]["laboratorio"]
        .as_str()
        .map(|l| l.trim().to_uppercase())
        .filter(|l| !l.is_empty())
}

fn depurar(texto: impl FnOnce() -> String) {
    atalaia_core::depuracao::anotar_com("instalador", texto);
}

/// Laboratórios que vêm depois da marca no arquivo de pareamento.
fn labs_do_arquivo(texto: &str) -> Option<Vec<Laboratorio>> {
    let (_, depois) = texto.split_once(MARCA_LABS)?;
    let corpo: String = depois
        .lines()
        .skip(1)
        .map(|l| format!("{}\n", l.trim()))
        .collect();
    let labs = lab::ler(&corpo);
    (!corpo.trim().is_empty()).then_some(labs)
}

/// Executável do agente: ao lado do instalador ou no PATH.
fn agente() -> PathBuf {
    let nome = if cfg!(windows) {
        "atalaia-agente.exe"
    } else {
        "atalaia-agente"
    };
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join(nome)))
        .filter(|c| c.exists())
        .unwrap_or_else(|| PathBuf::from(nome))
}

/// Rodando como root (Linux): a conta 0 no `/proc/self/status`.
fn eh_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("Uid:"))
                .map(|r| r.split_whitespace().nth(1) == Some("0"))
        })
        .unwrap_or(false)
}

/// No Ubuntu o instalador vem pelo pacote (`/opt/atalaia`) e a chave, no pendrive: procura nos
/// pendrives montados, em Downloads e na pasta pessoal.
fn pastas_do_ubuntu() -> Vec<PathBuf> {
    let mut pastas: Vec<PathBuf> = std::env::current_dir().ok().into_iter().collect();
    let usuario = std::env::var("SUDO_USER")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_default();
    for raiz in [format!("/media/{usuario}"), format!("/run/media/{usuario}")] {
        if let Ok(itens) = std::fs::read_dir(&raiz) {
            pastas.extend(itens.flatten().map(|i| i.path()).filter(|p| p.is_dir()));
        }
    }
    if let Ok(casa) = std::env::var("HOME") {
        pastas.push(PathBuf::from(&casa).join("Downloads"));
        pastas.push(PathBuf::from(&casa).join("Transferências"));
        pastas.push(PathBuf::from(casa));
    }
    pastas
}

/// Laboratório no formato que o agente aceita: 1 a 32 letras, números, espaço, `-` ou `_`.
fn laboratorio_aceito(prefixo: &str) -> bool {
    (1..=32).contains(&prefixo.chars().count())
        && prefixo
            .chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_')
}

/// Chama o agente. `Ok` com o que mostrar ao técnico.
fn instalar(codigo: &str, laboratorio: &str, pc: u32, direto: bool) -> Result<String, String> {
    let resultado = instalar_agente(codigo, laboratorio, pc, direto);
    depurar(|| format!("instalar o agente em {laboratorio} PC {pc}: {resultado:?}"));
    resultado
}

fn instalar_agente(
    codigo: &str,
    laboratorio: &str,
    pc: u32,
    direto: bool,
) -> Result<String, String> {
    let exe = agente();
    let pc = pc.to_string();
    if cfg!(windows) && direto {
        let saida = std::process::Command::new(&exe)
            .args([
                "instalar",
                "--codigo",
                codigo,
                "--laboratorio",
                laboratorio,
                "--pc",
                &pc,
            ])
            .output()
            .map_err(|e| format!("não consegui chamar {}: {e}", exe.display()))?;
        return if saida.status.success() {
            Ok(format!(
                "Pronto: {laboratorio}, PC {pc}. A máquina aparece no painel do professor em alguns segundos."
            ))
        } else {
            let texto = format!(
                "{}{}",
                String::from_utf8_lossy(&saida.stderr),
                String::from_utf8_lossy(&saida.stdout)
            );
            Err(format!("O agente não instalou: {}", texto.trim()))
        };
    }
    if cfg!(windows) {
        // Elevação pelo PowerShell: o UAC pergunta uma vez. Os valores já foram conferidos
        // (código em base64url, laboratório só com letras, números, espaço, - e _).
        let argumentos =
            format!("instalar --codigo {codigo} --laboratorio \"{laboratorio}\" --pc {pc}");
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
            Ok(format!(
                "Agente instalado em {laboratorio}, PC {pc}. A máquina aparece no painel do professor em alguns segundos."
            ))
        } else {
            let erro = String::from_utf8_lossy(&saida.stderr);
            Err(if erro.contains("canceled") || erro.contains("cancelada") {
                "A instalação foi cancelada na pergunta do Windows (é preciso ser administrador)."
                    .into()
            } else {
                format!(
                    "O agente não instalou (código {}). Confira se este instalador está na mesma pasta do atalaia-agente.exe.",
                    saida.status.code().unwrap_or(-1)
                )
            })
        }
    } else if cfg!(target_os = "linux") {
        // Ubuntu: como root direto; senão o pkexec pede a senha de administrador (o "UAC" do
        // Ubuntu). Os valores já foram conferidos e vão como argumentos separados.
        let argumentos = [
            "instalar",
            "--codigo",
            codigo,
            "--laboratorio",
            laboratorio,
            "--pc",
            &pc,
        ];
        let saida = if eh_root() {
            std::process::Command::new(&exe).args(argumentos).output()
        } else {
            std::process::Command::new("pkexec")
                .arg(&exe)
                .args(argumentos)
                .output()
        }
        .map_err(|e| format!("não consegui chamar {}: {e}", exe.display()))?;
        let texto = format!(
            "{}{}",
            String::from_utf8_lossy(&saida.stdout),
            String::from_utf8_lossy(&saida.stderr)
        );
        match saida.status.code() {
            Some(0) => Ok(format!(
                "Agente instalado em {laboratorio}, PC {pc}. A máquina aparece no painel do professor em alguns segundos."
            )),
            // 126: o técnico cancelou a senha no pkexec.
            Some(126) => Err(
                "A instalação foi cancelada na pergunta da senha (é preciso ser administrador)."
                    .into(),
            ),
            _ => Err(format!("O agente não instalou: {}", texto.trim())),
        }
    } else {
        let saida = std::process::Command::new(&exe)
            .args([
                "configurar",
                "--codigo",
                codigo,
                "--laboratorio",
                laboratorio,
                "--pc",
                &pc,
            ])
            .output()
            .map_err(|e| format!("não consegui chamar {}: {e}", exe.display()))?;
        let texto = format!(
            "{}{}",
            String::from_utf8_lossy(&saida.stdout),
            String::from_utf8_lossy(&saida.stderr)
        );
        if saida.status.success() {
            Ok(format!(
                "Agente configurado em {laboratorio}, PC {pc} (só a configuração neste sistema)."
            ))
        } else {
            Err(texto.trim().to_string())
        }
    }
}

/// O agente instalou: a janela fecha com código 0 e o Setup mostra sucesso; senão, código 2.
static INSTALADO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct Estado {
    salas: Vec<Opcao>,
    direto: bool,
}

fn mostrar_lab(app: &App, estado: &Estado, i: usize) {
    let Some(o) = estado.salas.get(i) else { return };
    let l = &o.lab;
    if let Some(codigo) = &o.codigo {
        app.set_codigo(codigo.as_str().into());
    }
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

/// Lê as chaves e mostra as salas que elas liberam.
fn abrir_chaves(app: &App, estado: &Rc<RefCell<Estado>>, arquivos: &[PathBuf]) {
    let (chaves, erros) = ler_chaves(arquivos);
    if chaves.is_empty() {
        if let Some(erro) = erros.first() {
            app.set_codigo("".into());
            app.set_codigo_estado(2);
            app.set_chave_origem(erro.as_str().into());
        }
        return;
    }
    let salas = opcoes(&chaves);
    let por_lab = salas.iter().filter(|o| o.codigo.is_some()).count() > 1
        && chaves.iter().any(|c| !c.laboratorio.is_empty());
    let origem = if por_lab {
        let nomes: Vec<&str> = salas.iter().map(|o| o.lab.prefixo.as_str()).collect();
        format!(
            "Chaves de {} laboratórios: {}.",
            nomes.len(),
            nomes.join(", ")
        )
    } else {
        salas[0].origem.clone()
    };
    app.set_codigo_estado(1);
    app.set_chave_origem(origem.into());
    app.set_origem_labs(if chaves.iter().any(|c| !c.laboratorio.is_empty()) {
        "Os laboratórios com chave neste pendrive".into()
    } else {
        "Laboratórios do painel do professor".into()
    });
    estado.borrow_mut().salas = salas;
    mostrar_labs(app, &estado.borrow());
}

fn mostrar_labs(app: &App, estado: &Estado) {
    let nomes: Vec<SharedString> = estado
        .salas
        .iter()
        .map(|o| format!("{} · {}", o.lab.nome, o.lab.prefixo).into())
        .collect();
    app.set_labs(ModelRc::new(VecModel::from(nomes)));
    mostrar_lab(app, estado, 0);
}

fn opcao(argumentos: &[String], nome: &str) -> Option<String> {
    argumentos
        .iter()
        .position(|a| a == nome)
        .and_then(|i| argumentos.get(i + 1))
        .filter(|v| !v.starts_with("--"))
        .cloned()
}

/// Código da chave do laboratório: a chave dele, ou uma chave antiga (sem laboratório).
fn codigo_do_laboratorio(chaves: &[Chave], laboratorio: &str) -> Result<(String, String), String> {
    if let Some(c) = chaves
        .iter()
        .find(|c| c.laboratorio.eq_ignore_ascii_case(laboratorio))
    {
        return Ok((c.codigo.clone(), c.origem.clone()));
    }
    if let Some(c) = chaves.iter().find(|c| c.laboratorio.is_empty()) {
        return Ok((c.codigo.clone(), c.origem.clone()));
    }
    let tem: Vec<&str> = chaves.iter().map(|c| c.laboratorio.as_str()).collect();
    Err(if tem.is_empty() {
        "não achei a chave de instalação ao lado do Setup".to_string()
    } else {
        format!(
            "não há chave do {laboratorio} ao lado do Setup (há de: {})",
            tem.join(", ")
        )
    })
}

/// Instalação sem janela: `--laboratorio` e `--pc` vieram na linha de comando.
fn instalar_sem_janela(
    arquivos: &[PathBuf],
    laboratorio: &str,
    pc: &str,
    direto: bool,
) -> Result<String, String> {
    let (chaves, erros) = ler_chaves(arquivos);
    if chaves.is_empty() {
        return Err(erros
            .first()
            .cloned()
            .unwrap_or_else(|| "não achei a chave de instalação ao lado do Setup".into()));
    }
    let laboratorio = laboratorio.trim().to_uppercase();
    if !laboratorio_aceito(&laboratorio) {
        return Err(format!(
            "laboratório \"{laboratorio}\" com caracteres que o agente não aceita"
        ));
    }
    let pc: u32 = pc
        .trim()
        .parse()
        .ok()
        .filter(|n| (1..=999).contains(n))
        .ok_or("--pc precisa ser um número de 1 a 999")?;
    let (codigo, _) = codigo_do_laboratorio(&chaves, &laboratorio)?;
    instalar(&codigo, &laboratorio, pc, direto)
}

/// Liga o agente já instalado à chave do laboratório dele, no lugar que já tinha na planta.
fn manter_lugar(arquivos: &[PathBuf], direto: bool) -> Result<String, String> {
    let (chaves, erros) = ler_chaves(arquivos);
    if chaves.is_empty() {
        return Err(erros
            .first()
            .cloned()
            .unwrap_or_else(|| "não achei a chave de instalação ao lado do Setup".into()));
    }
    let lugar = lugar_instalado().unwrap_or_default();
    let (codigo, origem) = codigo_do_laboratorio(&chaves, &lugar)?;
    let chave = Chave {
        codigo,
        laboratorio: lugar.clone(),
        labs: None,
        origem,
    };
    depurar(|| format!("manter lugar: agente em {lugar}, chave {}", chave.origem));
    if !direto {
        return Err(
            "--manter-lugar é para o Setup, que já roda como administrador (use com --direto)"
                .into(),
        );
    }
    let exe = agente();
    let comando = if cfg!(windows) {
        "instalar"
    } else {
        "configurar"
    };
    let saida = std::process::Command::new(&exe)
        .args([comando, "--codigo", &chave.codigo])
        .output()
        .map_err(|e| format!("não consegui chamar {}: {e}", exe.display()))?;
    if saida.status.success() {
        Ok(format!(
            "Agente ligado à chave nova, no mesmo lugar da planta. {}",
            chave.origem
        ))
    } else {
        let texto = format!(
            "{}{}",
            String::from_utf8_lossy(&saida.stderr),
            String::from_utf8_lossy(&saida.stdout)
        );
        Err(format!("O agente não aceitou a chave: {}", texto.trim()))
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    atalaia_core::depuracao::anotar_partida("instalador", env!("CARGO_PKG_VERSION"));
    if argumentos.iter().any(|a| a == "--diagnostico") {
        println!(
            "{}",
            atalaia_central::diagnostico::rodar(env!("CARGO_PKG_VERSION"))
        );
        return Ok(());
    }
    let direto = argumentos.iter().any(|a| a == "--direto");
    let mut pastas: Vec<PathBuf> = opcao(&argumentos, "--procurar-em")
        .map(PathBuf::from)
        .into_iter()
        .collect();
    pastas.extend(
        std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(PathBuf::from)),
    );
    if cfg!(target_os = "linux") {
        pastas.extend(pastas_do_ubuntu());
    }
    // Uma chave indicada (linha de comando, arrastada sobre o instalador, "Abrir com") vale
    // sozinha; senão, todas as chaves ao lado do Setup.
    let indicada = opcao(&argumentos, "--chave")
        .or_else(|| argumentos.first().filter(|a| !a.starts_with("--")).cloned())
        .map(PathBuf::from)
        .filter(|c| c.is_file());
    let chaves: Vec<PathBuf> = match indicada {
        Some(c) => vec![c],
        None => chaves_ao_lado(&pastas),
    };
    depurar(|| format!("pastas {pastas:?} · chaves {chaves:?}"));

    if argumentos.iter().any(|a| a == "--manter-lugar") {
        match manter_lugar(&chaves, direto) {
            Ok(texto) => println!("{texto}"),
            Err(erro) => {
                eprintln!("atalaia-instalador: {erro}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    if let (Some(laboratorio), Some(pc)) = (
        opcao(&argumentos, "--laboratorio"),
        opcao(&argumentos, "--pc"),
    ) {
        match instalar_sem_janela(&chaves, &laboratorio, &pc, direto) {
            Ok(texto) => println!("{texto}"),
            Err(erro) => {
                eprintln!("atalaia-instalador: {erro}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }

    renderizador::configurar()?;
    let app = App::new()?;
    if !cfg!(windows) {
        app.set_onde_ficam_as_chaves(
            "Deixe as chaves no pendrive, junto dos pacotes do Atalaia.".into(),
        );
    }
    match std::env::var("ATALAIA_TEMA").as_deref() {
        Ok("claro") => app.global::<Theme>().set_modo(0),
        Ok("escuro") => app.global::<Theme>().set_modo(1),
        _ => {}
    }
    app.set_pelo_setup(direto);
    let estado = Rc::new(RefCell::new(Estado {
        salas: opcoes(&[]),
        direto,
    }));
    mostrar_labs(&app, &estado.borrow());

    app.on_abrir_arquivo({
        let fraco = app.as_weak();
        let estado = estado.clone();
        move || {
            let Some(app) = fraco.upgrade() else { return };
            if let Some(caminho) = rfd::FileDialog::new()
                .set_title("Abrir a chave de instalação")
                .add_filter(
                    "Chave do Atalaia",
                    &[atalaia_central::chave::EXTENSAO, "txt"],
                )
                .pick_file()
            {
                abrir_chaves(&app, &estado, &[caminho]);
            }
        }
    });

    app.on_fechar(|| {
        let _ = slint::quit_event_loop();
    });

    if !chaves.is_empty() {
        abrir_chaves(&app, &estado, &chaves);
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
            let Some(codigo) = achar_codigo(&app.get_codigo()).filter(|c| codigo_valido(c)) else {
                return;
            };
            let Some(l) = estado
                .borrow()
                .salas
                .get(app.get_lab() as usize)
                .map(|o| o.lab.clone())
            else {
                return;
            };
            if !laboratorio_aceito(&l.prefixo) {
                app.set_resultado(3);
                app.set_mensagem(
                    format!(
                        "O prefixo \"{}\" tem caracteres que o agente não aceita.",
                        l.prefixo
                    )
                    .into(),
                );
                return;
            }
            let pc = app.get_escolhido() as u32 + 1;
            let direto = estado.borrow().direto;
            app.set_resultado(1);
            let confirmar = if cfg!(windows) {
                "Instalando… confirme a pergunta do Windows."
            } else {
                "Instalando… digite a senha de administrador."
            };
            app.set_mensagem(if direto { "Instalando…" } else { confirmar }.into());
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
        let texto = format!(
            "Código de pareamento do Atalaia\r\n\r\nATL1-{corpo}\r\n\r\n{MARCA_LABS} (para o instalador) ---\r\n{labs}"
        );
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
        assert!(chaves_ao_lado(std::slice::from_ref(&pasta)).is_empty());
        let codigo = "ATL1-eyJ0IjoiYWJjIiwiZiI6IjAxMjMiLCJwIjo4NDQzfQ".to_string();
        let original = atalaia_central::chave::ChaveInstalacao {
            codigo: codigo.clone(),
            laboratorio: String::new(),
            computador: "MESA-LAB03".into(),
            criada: "27/11/2026 14:03".into(),
            labs: lab::escrever(&lab::padrao()[..2]),
        };
        let arquivo = atalaia_central::chave::gravar(&original, &pasta).unwrap();
        assert_eq!(
            chaves_ao_lado(std::slice::from_ref(&pasta)),
            vec![arquivo.clone()]
        );
        let lida = ler_chave(&arquivo).unwrap();
        assert_eq!(lida.codigo, codigo);
        assert_eq!(lida.labs.unwrap().len(), 2);
        assert!(lida.origem.contains("MESA-LAB03"));
        std::fs::write(pasta.join("outro.txt"), "nada aqui").unwrap();
        assert!(ler_chave(&pasta.join("outro.txt")).is_err());
        std::fs::remove_dir_all(&pasta).unwrap();
    }

    #[test]
    fn uma_sala_por_chave_de_laboratorio() {
        let chave = |lab: &str, codigo: &str| Chave {
            codigo: codigo.into(),
            laboratorio: lab.into(),
            labs: Some(lab::so_o_da_mesa(
                lab::padrao(),
                if lab.is_empty() { "LAB01" } else { lab },
            )),
            origem: lab.into(),
        };
        // Duas chaves do LAB03 (a mais nova primeiro) e uma do REDES: duas salas.
        let chaves = vec![
            chave("LAB03", "ATL1-novo"),
            chave("REDES", "ATL1-redes"),
            chave("LAB03", "ATL1-velho"),
        ];
        let salas = opcoes(&chaves);
        assert_eq!(
            salas
                .iter()
                .map(|o| o.lab.prefixo.as_str())
                .collect::<Vec<_>>(),
            ["LAB03", "REDES"]
        );
        assert_eq!(salas[0].codigo.as_deref(), Some("ATL1-novo"));
        assert_eq!(
            codigo_do_laboratorio(&chaves, "redes").unwrap().0,
            "ATL1-redes"
        );
        assert!(
            codigo_do_laboratorio(&chaves, "LAB01")
                .unwrap_err()
                .contains("LAB03")
        );
        // Só uma chave antiga: os laboratórios dela, todos com o mesmo código.
        let mut antiga = chave("", "ATL1-antiga");
        antiga.labs = Some(lab::padrao());
        let salas = opcoes(&[antiga]);
        assert_eq!(salas.len(), lab::padrao().len());
        assert!(
            salas
                .iter()
                .all(|o| o.codigo.as_deref() == Some("ATL1-antiga"))
        );
        // Sem chave: os de fábrica, sem código.
        assert!(opcoes(&[]).iter().all(|o| o.codigo.is_none()));
    }

    #[test]
    fn laboratorio_so_com_o_que_o_agente_aceita() {
        assert!(laboratorio_aceito("LAB03"));
        assert!(laboratorio_aceito("Lab Redes_2"));
        assert!(!laboratorio_aceito("LAB\"; rm"));
        assert!(!laboratorio_aceito(""));
    }
}
