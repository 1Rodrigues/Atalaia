//! Os dois serviços do Ubuntu (núcleo e vigia), a instalação e a desinstalação.
//!
//! Robustez, em camadas (o par do `win/servico.rs`):
//! 1. Os serviços rodam como root, pelo systemd. Um estudante sem sudo não consegue parar,
//!    suspender nem encerrar processos do root.
//! 2. O systemd reergue cada um em 1 s, sempre (`Restart=always`, sem limite de tentativas), e o
//!    kernel não os escolhe para matar quando falta memória (`OOMScoreAdjust=-1000`).
//! 3. Núcleo e vigia se conferem pelo pulso a cada segundo: um parado é religado, e o professor
//!    recebe o alerta.
//!
//! A sessão gráfica fica em X11 (o Wayland não deixa ler janelas nem capturar a tela): a
//! instalação desliga o Wayland no GDM, guardando o arquivo original, e a desinstalação devolve.
//! Com `--manter-wayland`, nada muda no GDM e o professor é avisado na avaliação.

use crate::detectores::Emissor;
use crate::estado::{self, Config};
use crate::fila::Fila;
use crate::nucleo::{Nucleo, VERSAO};
use crate::protocolo::{relogio, ALERTA};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

pub const NUCLEO: &str = "atalaia-agente";
pub const VIGIA: &str = "atalaia-vigia";
const PASTA: &str = "/opt/atalaia";
const UNIDADES: &str = "/etc/systemd/system";
const GDM: &str = "/etc/gdm3/custom.conf";
const APP_DO_ALUNO: &str = "atalaia-aluno";

static COMO_SERVICO: AtomicBool = AtomicBool::new(false);
static INICIO: OnceLock<Instant> = OnceLock::new();
static PARAR_VIGIA: AtomicBool = AtomicBool::new(false);
static PID_DO_VIGIA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn systemctl(argumentos: &[&str]) -> bool {
    Command::new("systemctl").args(argumentos).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .status().is_ok_and(|s| s.success())
}

fn ativo(servico: &str) -> bool {
    systemctl(&["is-active", "--quiet", servico])
}

/// O computador está desligando ou reiniciando (o systemd está parando tudo).
fn desligando() -> bool {
    Command::new("systemctl").arg("is-system-running").output()
        .is_ok_and(|s| String::from_utf8_lossy(&s.stdout).trim() == "stopping")
}

/// Comandos que só existem no Linux instalado.
pub fn comando(nome: &str, argumentos: &[String]) -> Result<(), String> {
    match nome {
        "instalar" => {
            let codigo = crate::opcao(argumentos, "--codigo").ok_or("faltou --codigo ATL1-...")?;
            instalar(&codigo, crate::opcao(argumentos, "--painel").as_deref(), crate::local_das_opcoes(argumentos)?,
                     argumentos.iter().any(|a| a == "--manter-wayland"))
        }
        // `--manter-programa`: chamado pelo pacote ao ser removido (o dpkg apaga os arquivos dele).
        "desinstalar" => desinstalar(argumentos.iter().any(|a| a == "--manter-programa")),
        "servico-nucleo" => rodar_nucleo(),
        "servico-vigia" => {
            COMO_SERVICO.store(true, Ordering::Release);
            INICIO.get_or_init(Instant::now);
            esperar_sinal(|| PARAR_VIGIA.store(true, Ordering::Release));
            vigiar();
            Ok(())
        }
        _ => Err("uso: atalaia-agente instalar|desinstalar|estado|configurar|nucleo --console  (veja docs/instalacao.md)".into()),
    }
}

/// SIGTERM do systemd (parada ou desligamento): avisa e sai em ordem.
fn esperar_sinal(ao_receber: impl FnOnce() + Send + 'static) {
    unsafe {
        let mut sinais: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut sinais);
        for s in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::sigaddset(&mut sinais, s);
        }
        // Bloqueados em todas as threads (que herdam a máscara): só a de baixo os recebe.
        libc::pthread_sigmask(libc::SIG_BLOCK, &sinais, std::ptr::null_mut());
        let sinais = sinais;
        let _ = std::thread::Builder::new().name("sinais".into()).stack_size(64 * 1024).spawn(move || {
            let mut recebido = 0;
            libc::sigwait(&sinais, &mut recebido);
            ao_receber();
        });
    }
}

fn rodar_nucleo() -> Result<(), String> {
    COMO_SERVICO.store(true, Ordering::Release);
    INICIO.get_or_init(Instant::now);
    let nucleo = Nucleo::novo(Config::carregar()?);
    let para_o_sinal = nucleo.clone();
    esperar_sinal(move || {
        para_o_sinal.pedir_parada(if desligando() { "computador sendo desligado ou reiniciado" } else { "serviço parado por um administrador" });
    });
    nucleo.rodar()
}

// ------------------------------------------------------------------ núcleo e vigia se conferem

pub fn conferir_parceiro(_papel: &str, emissor: Option<&Emissor>) {
    if !COMO_SERVICO.load(Ordering::Acquire) || estado::em_manutencao() {
        return;
    }
    // Na partida do sistema o vigia sobe junto: dá um tempo antes de cobrar.
    if INICIO.get().is_none_or(|i| i.elapsed() < Duration::from_secs(12)) {
        return;
    }
    let pulso = estado::ler_pulso("vigia");
    let pulso_velho = pulso.as_ref().and_then(|p| p["ts"].as_f64()).is_none_or(|ts| relogio() - ts > 5.0);
    let rodando = ativo(VIGIA);
    let pid = pulso.as_ref().and_then(|p| p["pid"].as_u64()).unwrap_or(0) as u32;
    let antes = PID_DO_VIGIA.swap(pid, Ordering::AcqRel);
    let trocou = antes != 0 && pid != 0 && pid != antes;
    if rodando && !pulso_velho && !trocou {
        return;
    }
    if !rodando {
        systemctl(&["start", VIGIA]);
    }
    if let Some(emissor) = emissor {
        let frase = if trocou && !pulso_velho {
            "Vigia do agente foi encerrado e voltou em seguida (reiniciado pelo sistema)"
        } else if rodando {
            "Vigia do agente parou de responder (suspenso ou travado)"
        } else {
            "Vigia do agente foi encerrado; o núcleo o reiniciou"
        };
        emissor.emitir_espacado("vigia_caiu", Duration::from_secs(30), "vigia_caiu", ALERTA, frase, json!({"rodando": rodando, "reiniciado": trocou}));
    }
}

fn emissor_do_vigia(fila: &Arc<Fila>) -> Option<Emissor> {
    let (sessao, desvio, _) = estado::ler_sessao()?;
    Some(Emissor::novo(fila.clone(), sessao["id"].as_str()?, Arc::new(AtomicU64::new(desvio.to_bits()))))
}

fn vigiar() {
    let fila = Arc::new(Fila::abrir(estado::pasta().join("fila")));
    let mut ultimo_aviso = Instant::now() - Duration::from_secs(60);
    while !PARAR_VIGIA.load(Ordering::Acquire) {
        estado::carimbar_pulso("vigia", None);
        if estado::em_manutencao() {
            break;
        }
        let pulso = estado::ler_pulso("nucleo");
        let idade = pulso.as_ref().and_then(|p| p["ts"].as_f64()).map_or(f64::MAX, |ts| relogio() - ts);
        let ordem = pulso.as_ref().and_then(|p| p["motivo"].as_str().map(str::to_string)).unwrap_or_default();
        let pid = pulso.as_ref().and_then(|p| p["pid"].as_u64()).unwrap_or(0) as i32;
        let avisar = |texto: &str, detalhes: serde_json::Value, ultimo: &mut Instant| {
            if ultimo.elapsed() > Duration::from_secs(5) {
                *ultimo = Instant::now();
                if let Some(emissor) = emissor_do_vigia(&fila) {
                    emissor.emitir("agente_caiu", ALERTA, texto, detalhes);
                }
            }
        };
        if !ativo(NUCLEO) && ordem != "desligando" && !desligando() {
            systemctl(&["start", NUCLEO]);
            avisar(if ordem == "parada" { "Núcleo do agente foi parado; o vigia o reiniciou" } else { "Núcleo do agente foi encerrado; o vigia o reiniciou" },
                   json!({"ordem": ordem}), &mut ultimo_aviso);
        } else if idade > 4.0 && pid > 1 && ativo(NUCLEO) {
            // Vivo, mas calado: suspenso (SIGSTOP) ou travado. Retoma; se não voltar, reinicia.
            unsafe { libc::kill(pid, libc::SIGCONT) };
            if ultimo_aviso.elapsed() > Duration::from_secs(5) {
                ultimo_aviso = Instant::now();
                if let Some(emissor) = emissor_do_vigia(&fila) {
                    emissor.emitir("agente_suspenso", ALERTA,
                        &format!("Núcleo do agente não responde há {} s (suspenso ou travado); o vigia tentou retomá-lo", idade.round() as i64),
                        json!({"segundos": idade.round() as i64}));
                }
            }
            if idade > 20.0 {
                systemctl(&["restart", NUCLEO]);
            }
        }
        std::thread::sleep(Duration::from_millis(1000));
    }
    estado::carimbar_pulso("vigia", Some("parada"));
}

// ------------------------------------------------------------------ instalação

fn unidade(nome: &str, descricao: &str, papel: &str) -> String {
    let canal = if nome == NUCLEO {
        "# Canal com o app do aluno: /run/atalaia/sessao.sock\nRuntimeDirectory=atalaia\nRuntimeDirectoryMode=0755\n"
    } else {
        ""
    };
    format!("\
[Unit]
Description={descricao}
Documentation=https://github.com/1Rodrigues/Atalaia
After=network-online.target systemd-logind.service
Wants=network-online.target
# Sem limite de tentativas: o serviço sempre volta.
StartLimitIntervalSec=0

[Service]
Type=simple
ExecStart={PASTA}/atalaia-agente {papel}
Restart=always
RestartSec=1
OOMScoreAdjust=-1000
TimeoutStopSec=10
{canal}
[Install]
WantedBy=multi-user.target
")
}

/// Liga a sessão X11 no GDM, guardando o arquivo original ao lado.
fn ligar_x11() -> Result<bool, String> {
    let arquivo = Path::new(GDM);
    let Ok(texto) = std::fs::read_to_string(arquivo) else { return Ok(false) };   // sem GDM: nada a fazer
    let original = arquivo.with_extension("conf.atalaia-original");
    if !original.exists() {
        std::fs::write(&original, &texto).map_err(|e| format!("{}: {e}", original.display()))?;
    }
    std::fs::write(arquivo, com_x11(&texto)).map_err(|e| format!("{GDM}: {e}"))?;
    Ok(true)
}

/// O `custom.conf` com `WaylandEnable=false` na seção `[daemon]` (e nenhuma outra linha mexida).
fn com_x11(texto: &str) -> String {
    let mut linhas: Vec<String> = texto.lines().filter(|l| !l.trim_start().trim_start_matches('#').trim().starts_with("WaylandEnable"))
        .map(str::to_string).collect();
    match linhas.iter().position(|l| l.trim() == "[daemon]") {
        Some(i) => linhas.insert(i + 1, "WaylandEnable=false".into()),
        None => {
            linhas.insert(0, "WaylandEnable=false".into());
            linhas.insert(0, "[daemon]".into());
        }
    }
    linhas.join("\n") + "\n"
}

fn devolver_gdm() {
    let original = Path::new(GDM).with_extension("conf.atalaia-original");
    if let Ok(texto) = std::fs::read_to_string(&original) {
        if std::fs::write(GDM, texto).is_ok() {
            let _ = std::fs::remove_file(original);
        }
    }
}

/// "Este site é bloqueado pelo Atalaia": a mesma página do app do aluno.
const PAGINA_DE_BLOQUEIO: &str = include_str!("../../../../crates/aluno/web/bloqueado.html");

fn instalar(codigo: &str, painel: Option<&str>, local: Option<estado::Local>, manter_wayland: bool) -> Result<(), String> {
    if !super::rodando_como_root() {
        return Err("rode como root: sudo atalaia-agente instalar --codigo ...".into());
    }
    crate::pareamento::abrir_codigo(codigo)?;
    let destino = PathBuf::from(PASTA);
    let dados = estado::pasta();
    std::fs::create_dir_all(&destino).map_err(|e| format!("{}: {e}", destino.display()))?;
    std::fs::create_dir_all(&dados).map_err(|e| format!("{}: {e}", dados.display()))?;
    use std::os::unix::fs::PermissionsExt;
    // Dados só para o root: o estudante não lê o segredo de pareamento nem a fila.
    std::fs::set_permissions(&dados, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    // Reinstalação: para o que estiver rodando antes de trocar o programa.
    let _ = std::fs::write(dados.join("manutencao"), "instalando");
    systemctl(&["stop", VIGIA]);
    systemctl(&["stop", NUCLEO]);
    let origem = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe = destino.join("atalaia-agente");
    if origem != exe {
        copiar(&origem, &exe)?;
    }
    let app = origem.parent().map(|p| p.join(APP_DO_ALUNO));
    if let Some(app) = app.filter(|a| a.exists() && *a != destino.join(APP_DO_ALUNO)) {
        copiar(&app, &destino.join(APP_DO_ALUNO))?;
    }
    // A página que a política dos navegadores libera (`file:///opt/atalaia/`). O `.deb` já a
    // traz; a instalação sem o pacote (script) a grava aqui, como no Windows.
    std::fs::write(destino.join("bloqueado.html"), PAGINA_DE_BLOQUEIO)
        .map_err(|e| format!("não consegui gravar a página de bloqueio: {e}"))?;
    let cfg = estado::configurar(codigo, painel, local)?;
    let _ = std::fs::remove_file(dados.join("pulso-nucleo.json"));
    let _ = std::fs::remove_file(dados.join("pulso-vigia.json"));
    let texto = "Atalaia - monitoramento de avaliações práticas (IFRN/NADIC). Só observa durante uma avaliação iniciada pelo professor.";
    for (nome, papel) in [(NUCLEO, "servico-nucleo"), (VIGIA, "servico-vigia")] {
        let caminho = Path::new(UNIDADES).join(format!("{nome}.service"));
        std::fs::write(&caminho, unidade(nome, texto, papel)).map_err(|e| format!("{}: {e}", caminho.display()))?;
    }
    let x11 = if manter_wayland { false } else { ligar_x11()? };
    let _ = std::fs::remove_file(dados.join("manutencao"));
    systemctl(&["daemon-reload"]);
    if !systemctl(&["enable", "--now", NUCLEO]) {
        return Err(format!("o serviço {NUCLEO} não iniciou (veja: journalctl -u {NUCLEO})"));
    }
    if !systemctl(&["enable", "--now", VIGIA]) {
        return Err(format!("o serviço {VIGIA} não iniciou (veja: journalctl -u {VIGIA})"));
    }
    println!("Agente {VERSAO} instalado em {PASTA}.");
    if destino.join(APP_DO_ALUNO).exists() {
        println!("App do aluno instalado: é ele que aparece na tela do estudante durante a avaliação.");
    }
    println!("Serviços {NUCLEO} e {VIGIA} em execução (root, início automático).");
    if x11 {
        println!("Sessão gráfica X11 ligada no GDM: vale a partir do próximo login (o original ficou em {GDM}.atalaia-original).");
    } else if manter_wayland {
        println!("Wayland mantido: título das janelas e captura de tela ficam indisponíveis nesta máquina.");
    }
    match &cfg.local {
        Some(l) => println!("Lugar: {}, PC {}. Ele aparece no painel do professor em alguns segundos.", l.laboratorio, l.pc),
        None => println!("Ele aparece no painel do professor em alguns segundos, sem lugar na planta (use --laboratorio e --pc)."),
    }
    Ok(())
}

/// Troca um executável em uso: grava ao lado e renomeia por cima (o processo antigo segue com o
/// arquivo velho até sair).
fn copiar(origem: &Path, destino: &Path) -> Result<(), String> {
    let temporario = destino.with_extension("novo");
    std::fs::copy(origem, &temporario).and_then(|_| std::fs::rename(&temporario, destino))
        .map_err(|e| format!("não consegui copiar {} para {}: {e}", origem.display(), destino.display()))?;
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(destino, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}

fn desinstalar(manter_programa: bool) -> Result<(), String> {
    if !super::rodando_como_root() {
        return Err("rode como root: sudo atalaia-agente desinstalar".into());
    }
    let dados = estado::pasta();
    let _ = std::fs::create_dir_all(&dados);
    let _ = std::fs::write(dados.join("manutencao"), "desinstalando");
    std::thread::sleep(Duration::from_millis(1500));    // o núcleo avisa o painel antes de sair
    for nome in [VIGIA, NUCLEO] {
        systemctl(&["disable", "--now", nome]);
        let _ = std::fs::remove_file(Path::new(UNIDADES).join(format!("{nome}.service")));
    }
    systemctl(&["daemon-reload"]);
    // Antes de apagar os dados: a anotação diz o que devolver aos navegadores.
    let _ = crate::plataforma::politica_dos_navegadores(None);
    devolver_gdm();
    let _ = std::fs::remove_dir_all(&dados);
    let _ = std::fs::remove_dir_all("/run/atalaia");
    if !manter_programa {
        let _ = std::fs::remove_dir_all(PASTA);
    }
    println!("Agente removido: serviços, programa e dados apagados; GDM e navegadores como estavam.");
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn gdm_do_ubuntu_passa_para_x11() {
        let ubuntu = "# GDM configuration storage\n\n[daemon]\n# Uncomment the line below to force the login screen to use Xorg\n#WaylandEnable=false\n\n[security]\n";
        let novo = com_x11(ubuntu);
        assert!(novo.contains("[daemon]\nWaylandEnable=false\n"));
        assert_eq!(novo.matches("WaylandEnable").count(), 1);
        assert!(novo.contains("[security]") && novo.contains("# Uncomment"));
        assert!(com_x11("").starts_with("[daemon]\nWaylandEnable=false"));
    }

    #[test]
    fn unidade_do_nucleo_cria_o_canal() {
        let u = unidade(NUCLEO, "x", "servico-nucleo");
        assert!(u.contains("ExecStart=/opt/atalaia/atalaia-agente servico-nucleo"));
        assert!(u.contains("Restart=always") && u.contains("StartLimitIntervalSec=0") && u.contains("RuntimeDirectory=atalaia"));
        assert!(!unidade(VIGIA, "x", "servico-vigia").contains("RuntimeDirectory"));
    }
}
