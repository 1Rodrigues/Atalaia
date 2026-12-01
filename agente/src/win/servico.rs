//! Os dois serviços do Windows (núcleo e vigia), a instalação e a desinstalação.
//!
//! Robustez, em camadas:
//! 1. Os serviços rodam como SYSTEM. Um estudante sem administrador não consegue abrir o
//!    processo para encerrá-lo nem suspendê-lo.
//! 2. O descritor de segurança dos serviços só dá a usuários comuns o direito de CONSULTAR:
//!    parar, pausar, reconfigurar e apagar ficam para SYSTEM e Administradores.
//! 3. Núcleo e vigia se conferem a cada segundo (pulso em disco + estado do serviço) e um
//!    reergue o outro. O vigia também retoma um núcleo suspenso.
//! 4. O próprio Windows reinicia o serviço que terminar de forma inesperada (ações de recuperação).
//! 5. Se tudo falhar, o painel acusa a falta de sinal em 7 s.

use super::processo;
use super::util::{nulo, ultimo_erro, w};
use crate::canal::{Canal, Ouvinte};
use crate::detectores::Emissor;
use crate::estado::{self, Config};
use crate::fila::Fila;
use crate::nucleo::{Nucleo, VERSAO};
use crate::protocolo::{relogio, ALERTA};
use serde_json::{json, Value};
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::DACL_SECURITY_INFORMATION;
use windows_sys::Win32::System::Services::*;
use windows_sys::Win32::System::Threading::{TerminateProcess, PROCESS_TERMINATE};

pub const NUCLEO: &str = "AtalaiaNucleo";
pub const VIGIA: &str = "AtalaiaVigia";
const PROCESS_SUSPEND_RESUME: u32 = 0x0800;

/// SYSTEM e Administradores: tudo. Usuários (interativos, de serviço, autenticados): só consulta.
/// Sem RP (iniciar), WP (parar), DT (pausar), DC (reconfigurar) nem SD (apagar) para eles.
const SDDL_SERVICO: &str = "D:(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;SY)(A;;CCDCLCSWRPWPDTLOCRSDRCWDWO;;;BA)\
(A;;CCLCSWLOCRRC;;;IU)(A;;CCLCSWLOCRRC;;;SU)(A;;CCLCSWLOCRRC;;;AU)";

static COMO_SERVICO: AtomicBool = AtomicBool::new(false);
static ALCA_ESTADO: AtomicUsize = AtomicUsize::new(0);
static PARAR_VIGIA: AtomicBool = AtomicBool::new(false);
static NUCLEO_ATIVO: OnceLock<Arc<Nucleo>> = OnceLock::new();
static PAPEL: OnceLock<&'static str> = OnceLock::new();
static INICIO: OnceLock<Instant> = OnceLock::new();

fn informar_estado(estado: u32) {
    let alca = ALCA_ESTADO.load(Ordering::Acquire);
    if alca == 0 {
        return;
    }
    let aceitos = if estado == SERVICE_RUNNING {
        SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN | SERVICE_ACCEPT_PRESHUTDOWN
    } else {
        0
    };
    let status = SERVICE_STATUS { dwServiceType: SERVICE_WIN32_OWN_PROCESS, dwCurrentState: estado, dwControlsAccepted: aceitos,
                                  dwWin32ExitCode: 0, dwServiceSpecificExitCode: 0, dwCheckPoint: 0, dwWaitHint: 8000 };
    unsafe { SetServiceStatus(alca as SERVICE_STATUS_HANDLE, &status) };
}

unsafe extern "system" fn controle(ordem: u32, _tipo: u32, _dados: *mut c_void, _contexto: *mut c_void) -> u32 {
    let motivo = match ordem {
        SERVICE_CONTROL_STOP => "serviço parado por um administrador",
        SERVICE_CONTROL_SHUTDOWN | SERVICE_CONTROL_PRESHUTDOWN => "computador sendo desligado ou reiniciado",
        SERVICE_CONTROL_INTERROGATE => return 0,
        _ => return 120,                               // ERROR_CALL_NOT_IMPLEMENTED: pausa não existe
    };
    informar_estado(SERVICE_STOP_PENDING);
    if let Some(nucleo) = NUCLEO_ATIVO.get() {
        nucleo.pedir_parada(motivo);
    }
    PARAR_VIGIA.store(true, Ordering::Release);
    0
}

unsafe extern "system" fn principal_do_servico(_quantos: u32, _argumentos: *mut *mut u16) {
    let papel = *PAPEL.get().unwrap_or(&NUCLEO);
    let alca = RegisterServiceCtrlHandlerExW(w(papel).as_ptr(), Some(controle), nulo());
    ALCA_ESTADO.store(alca as usize, Ordering::Release);
    informar_estado(SERVICE_START_PENDING);
    COMO_SERVICO.store(true, Ordering::Release);
    INICIO.get_or_init(Instant::now);
    if papel == NUCLEO {
        match Config::carregar() {
            Ok(cfg) => {
                let nucleo = Nucleo::novo(cfg);
                let _ = NUCLEO_ATIVO.set(nucleo.clone());
                informar_estado(SERVICE_RUNNING);
                let _ = nucleo.rodar();
            }
            Err(_) => informar_estado(SERVICE_RUNNING),
        }
    } else {
        informar_estado(SERVICE_RUNNING);
        vigiar();
    }
    informar_estado(SERVICE_STOPPED);
}

pub fn rodar_como_servico(papel: &'static str) -> Result<(), String> {
    let _ = PAPEL.set(papel);
    let nome = w(papel);
    let tabela = [
        SERVICE_TABLE_ENTRYW { lpServiceName: nome.as_ptr() as *mut u16, lpServiceProc: Some(principal_do_servico) },
        SERVICE_TABLE_ENTRYW { lpServiceName: nulo(), lpServiceProc: None },
    ];
    if unsafe { StartServiceCtrlDispatcherW(tabela.as_ptr()) } == 0 {
        return Err(format!("este papel só roda como serviço do Windows (erro {})", ultimo_erro()));
    }
    Ok(())
}

// ------------------------------------------------------------------ gerenciador de serviços

struct Servico(SC_HANDLE);

impl Drop for Servico {
    fn drop(&mut self) {
        unsafe { CloseServiceHandle(self.0) };
    }
}

fn gerenciador(acesso: u32) -> Result<Servico, String> {
    let alca = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), acesso) };
    if alca.is_null() {
        return Err(format!("sem acesso ao gerenciador de serviços (erro {}): rode como administrador", ultimo_erro()));
    }
    Ok(Servico(alca))
}

fn abrir_servico(nome: &str, acesso: u32) -> Option<Servico> {
    let scm = gerenciador(SC_MANAGER_CONNECT).ok()?;
    let alca = unsafe { OpenServiceW(scm.0, w(nome).as_ptr(), acesso) };
    (!alca.is_null()).then_some(Servico(alca))
}

/// (estado, pid) do serviço, ou None se não existir.
pub fn estado_do_servico(nome: &str) -> Option<(u32, u32)> {
    let servico = abrir_servico(nome, SERVICE_QUERY_STATUS)?;
    let mut status: SERVICE_STATUS_PROCESS = unsafe { std::mem::zeroed() };
    let mut necessario = 0u32;
    let ok = unsafe {
        QueryServiceStatusEx(servico.0, SC_STATUS_PROCESS_INFO, &mut status as *mut _ as *mut u8,
                             std::mem::size_of::<SERVICE_STATUS_PROCESS>() as u32, &mut necessario)
    };
    (ok != 0).then_some((status.dwCurrentState, status.dwProcessId))
}

fn iniciar_servico(nome: &str) -> bool {
    abrir_servico(nome, SERVICE_START).map_or(false, |s| unsafe { StartServiceW(s.0, 0, std::ptr::null()) } != 0)
}

fn parar_servico(nome: &str) {
    if let Some(servico) = abrir_servico(nome, SERVICE_STOP | SERVICE_QUERY_STATUS) {
        let mut status: SERVICE_STATUS = unsafe { std::mem::zeroed() };
        unsafe { ControlService(servico.0, SERVICE_CONTROL_STOP, &mut status) };
    }
    let fim = Instant::now() + Duration::from_secs(15);
    while Instant::now() < fim {
        match estado_do_servico(nome) {
            Some((SERVICE_STOPPED, _)) | None => return,
            _ => std::thread::sleep(Duration::from_millis(200)),
        }
    }
    // Não parou por bem: o desinstalador (administrador) encerra o processo.
    if let Some((_, pid)) = estado_do_servico(nome) {
        if pid != 0 {
            processo::encerrar(pid);
        }
    }
}

// ------------------------------------------------------------------ núcleo confere o vigia

/// Chamado pelo núcleo a cada segundo: o vigia está vivo? Se não, reergue e registra.
/// Último pid do vigia visto pelo núcleo (no pulso dele).
static PID_DO_VIGIA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn conferir_parceiro(_papel: &str, emissor: Option<&Emissor>) {
    if !COMO_SERVICO.load(Ordering::Acquire) || estado::em_manutencao() {
        return;
    }
    // Na partida do sistema o vigia sobe depois do núcleo: dá um tempo antes de cobrar.
    if INICIO.get().map_or(true, |i| i.elapsed() < Duration::from_secs(12)) {
        return;
    }
    let pulso = estado::ler_pulso("vigia");
    let pulso_velho = pulso.as_ref().and_then(|p| p["ts"].as_f64()).map_or(true, |ts| relogio() - ts > 5.0);
    let rodando = matches!(estado_do_servico(VIGIA), Some((SERVICE_RUNNING, _)) | Some((SERVICE_START_PENDING, _)));
    // O Windows reergue o vigia em menos de um segundo (ações de recuperação): entre duas
    // conferências ele pode ter morrido e voltado. O processo novo tem outro pid.
    let pid = pulso.as_ref().and_then(|p| p["pid"].as_u64()).unwrap_or(0) as u32;
    let antes = PID_DO_VIGIA.swap(pid, Ordering::AcqRel);
    let trocou = antes != 0 && pid != 0 && pid != antes;
    if rodando && !pulso_velho && !trocou {
        return;
    }
    if !rodando {
        iniciar_servico(VIGIA);
    }
    if let Some(emissor) = emissor {
        let frase = if trocou && !pulso_velho {
            "Vigia do agente foi encerrado e voltou em seguida (reiniciado pelo Windows)"
        } else if rodando {
            "Vigia do agente parou de responder (suspenso ou travado)"
        } else {
            "Vigia do agente foi encerrado; o núcleo o reiniciou"
        };
        emissor.emitir_espacado("vigia_caiu", Duration::from_secs(30), "vigia_caiu", ALERTA, frase,
            json!({"rodando": rodando, "reiniciado": trocou}));
    }
}

// ------------------------------------------------------------------ vigia

/// Ouvinte mínimo: o vigia só assume a linha com o painel enquanto o núcleo está fora.
struct Socorro {
    /// Lugar da máquina, para a central não tirá-la da planta enquanto o núcleo volta.
    local: Value,
}

impl Ouvinte for Socorro {
    fn bemvindo(&self, _hora: f64, _sessao: Option<&Value>) {}
    fn sessao(&self, _sessao: Option<&Value>) {}
    fn comando(&self, _pedido: &Value) -> Option<Value> {
        Some(json!({"ok": false, "erro": "o núcleo do agente está fora do ar; o vigia está reerguendo"}))
    }
    fn caiu(&self, _tentou: bool) {}
    fn painel_falso(&self, _endereco: &str) {}
    fn resumo(&self) -> Value {
        let em_sessao = estado::ler_sessao().is_some();
        let usuario = em_sessao.then(super::adaptadores::usuario_ativo).flatten();
        json!({"usuario": usuario, "em_sessao": em_sessao,
               "vigia_no_lugar_do_nucleo": true, "agente": VERSAO})
    }
    fn pendentes(&self) -> Vec<Value> {
        Vec::new()
    }
    fn apresentacao(&self) -> Value {
        // O vigia não atende comandos: não anuncia recursos.
        json!({"hostname": super::plataforma::nome_do_computador(), "so": super::plataforma::descricao_do_sistema(),
               "versao": VERSAO, "usuario": Value::Null,
               "local": self.local, "recursos": []})
    }
    fn despedida(&self) -> String {
        String::new()
    }
}

fn emissor_do_vigia(fila: &Arc<Fila>) -> Option<Emissor> {
    let (sessao, desvio, _) = estado::ler_sessao()?;
    Some(Emissor::novo(fila.clone(), sessao["id"].as_str()?, Arc::new(AtomicU64::new(desvio.to_bits()))))
}

fn vigiar() {
    let fila = Arc::new(Fila::abrir(estado::pasta().join("fila")));
    let mut doente_desde: Option<Instant> = None;
    let mut socorro: Option<(Arc<AtomicBool>, std::thread::JoinHandle<()>)> = None;
    let mut ultimo_aviso = Instant::now() - Duration::from_secs(60);
    while !PARAR_VIGIA.load(Ordering::Acquire) {
        estado::carimbar_pulso("vigia", None);
        if estado::em_manutencao() {
            break;
        }
        let pulso = estado::ler_pulso("nucleo");
        let idade = pulso.as_ref().and_then(|p| p["ts"].as_f64()).map_or(f64::MAX, |ts| relogio() - ts);
        let ordem = pulso.as_ref().and_then(|p| p["motivo"].as_str().map(str::to_string)).unwrap_or_default();
        let estado_nucleo = estado_do_servico(NUCLEO);
        let mut doente = false;
        match estado_nucleo {
            Some((SERVICE_STOPPED, _)) if ordem != "desligando" => {
                doente = true;
                iniciar_servico(NUCLEO);
                if ultimo_aviso.elapsed() > Duration::from_secs(5) {
                    ultimo_aviso = Instant::now();
                    if let Some(emissor) = emissor_do_vigia(&fila) {
                        emissor.emitir("agente_caiu", ALERTA, if ordem == "parada" {
                            "Núcleo do agente foi parado; o vigia o reiniciou"
                        } else {
                            "Núcleo do agente foi encerrado; o vigia o reiniciou"
                        }, json!({"ordem": ordem}));
                    }
                }
            }
            Some((SERVICE_RUNNING, pid)) if idade > 4.0 && pid != 0 => {
                // Vivo, mas calado: suspenso por outro programa ou travado.
                doente = true;
                if let Some(processo) = processo::abrir(pid, PROCESS_SUSPEND_RESUME) {
                    unsafe { processo::NtResumeProcess(processo.0) };
                }
                if ultimo_aviso.elapsed() > Duration::from_secs(5) {
                    ultimo_aviso = Instant::now();
                    if let Some(emissor) = emissor_do_vigia(&fila) {
                        emissor.emitir("agente_suspenso", ALERTA,
                            &format!("Núcleo do agente não responde há {} s (suspenso ou travado); o vigia tentou retomá-lo", idade.round() as i64),
                            json!({"segundos": idade.round() as i64}));
                    }
                }
                if idade > 20.0 {
                    // Não voltou: encerra para o Windows subir um novo.
                    if let Some(processo) = processo::abrir(pid, PROCESS_TERMINATE) {
                        unsafe { TerminateProcess(processo.0, 1) };
                    }
                }
            }
            _ => {}
        }
        // Núcleo fora há mais de 3 s durante uma avaliação: o vigia assume a linha com o painel
        // para que os alertas não esperem a volta dele.
        if doente {
            let desde = *doente_desde.get_or_insert_with(Instant::now);
            if socorro.is_none() && desde.elapsed() > Duration::from_secs(3) && estado::ler_sessao().is_some() {
                if let Ok(cfg) = Config::carregar() {
                    let parar = Arc::new(AtomicBool::new(false));
                    let ouvinte = Socorro { local: cfg.local_valor() };
                    if let Ok(canal) = Canal::novo(cfg, fila.clone(), parar.clone()) {
                        if let Ok(thread) = std::thread::Builder::new().name("socorro".into()).spawn(move || canal.rodar(&ouvinte)) {
                            socorro = Some((parar, thread));
                        }
                    }
                }
            }
        } else {
            doente_desde = None;
            if let Some((parar, thread)) = socorro.take() {
                parar.store(true, Ordering::Release);
                let _ = thread.join();
            }
        }
        std::thread::sleep(Duration::from_millis(1000));
    }
    if let Some((parar, thread)) = socorro.take() {
        parar.store(true, Ordering::Release);
        let _ = thread.join();
    }
    estado::carimbar_pulso("vigia", Some("parada"));
}

// ------------------------------------------------------------------ instalação

fn pasta_do_programa() -> PathBuf {
    PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into())).join("Atalaia")
}

fn criar_servico(nome: &str, titulo: &str, descricao: &str, comando: &str) -> Result<(), String> {
    let scm = gerenciador(SC_MANAGER_CREATE_SERVICE | SC_MANAGER_CONNECT)?;
    let acesso = SERVICE_ALL_ACCESS;
    let mut alca = unsafe {
        CreateServiceW(scm.0, w(nome).as_ptr(), w(titulo).as_ptr(), acesso, SERVICE_WIN32_OWN_PROCESS, SERVICE_AUTO_START,
                       SERVICE_ERROR_NORMAL, w(comando).as_ptr(), std::ptr::null(), nulo(), std::ptr::null(),
                       std::ptr::null(), std::ptr::null())
    };
    if alca.is_null() {
        if ultimo_erro() != 1073 {                    // 1073 = já existe: reaproveita
            return Err(format!("não consegui criar o serviço {nome} (erro {})", ultimo_erro()));
        }
        alca = unsafe { OpenServiceW(scm.0, w(nome).as_ptr(), acesso) };
        if alca.is_null() {
            return Err(format!("não consegui abrir o serviço {nome} (erro {})", ultimo_erro()));
        }
        unsafe {
            ChangeServiceConfigW(alca, SERVICE_WIN32_OWN_PROCESS, SERVICE_AUTO_START, SERVICE_ERROR_NORMAL, w(comando).as_ptr(),
                                 std::ptr::null(), nulo(), std::ptr::null(), std::ptr::null(), std::ptr::null(), w(titulo).as_ptr());
        }
    }
    let servico = Servico(alca);
    unsafe {
        // Descrição que aparece no gerenciador de serviços.
        let mut texto = w(descricao);
        let descricao = SERVICE_DESCRIPTIONW { lpDescription: texto.as_mut_ptr() };
        ChangeServiceConfig2W(servico.0, SERVICE_CONFIG_DESCRIPTION, &descricao as *const _ as *const c_void);
        // Recuperação: reinicia em 1 s, sempre, inclusive quando o processo sai com erro.
        let mut acoes = [SC_ACTION { Type: SC_ACTION_RESTART, Delay: 1000 }; 3];
        let falhas = SERVICE_FAILURE_ACTIONSW { dwResetPeriod: 3600, lpRebootMsg: nulo(), lpCommand: nulo(),
                                                cActions: acoes.len() as u32, lpsaActions: acoes.as_mut_ptr() };
        ChangeServiceConfig2W(servico.0, SERVICE_CONFIG_FAILURE_ACTIONS, &falhas as *const _ as *const c_void);
        let sempre = SERVICE_FAILURE_ACTIONS_FLAG { fFailureActionsOnNonCrashFailures: 1 };
        ChangeServiceConfig2W(servico.0, SERVICE_CONFIG_FAILURE_ACTIONS_FLAG, &sempre as *const _ as *const c_void);
        // Descritor de segurança: usuários comuns só consultam.
        let mut descritor: *mut c_void = nulo();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(w(SDDL_SERVICO).as_ptr(), 1, &mut descritor, nulo()) == 0 {
            return Err(format!("descritor de segurança inválido (erro {})", ultimo_erro()));
        }
        let ok = SetServiceObjectSecurity(servico.0, DACL_SECURITY_INFORMATION, descritor);
        LocalFree(descritor);
        if ok == 0 {
            return Err(format!("não consegui proteger o serviço {nome} (erro {})", ultimo_erro()));
        }
    }
    Ok(())
}

fn executar(programa: &str, argumentos: &[&str]) -> bool {
    std::process::Command::new(programa).args(argumentos).output().map_or(false, |s| s.status.success())
}

const APP_DO_ALUNO: &str = "atalaia-aluno.exe";
/// "Este site é bloqueado pelo Atalaia": a mesma página do app do aluno.
const PAGINA_DE_BLOQUEIO: &str = include_str!("../../../crates/aluno/web/bloqueado.html");

pub fn instalar(codigo: &str, painel: Option<&str>, local: Option<estado::Local>) -> Result<(), String> {
    crate::pareamento::abrir_codigo(codigo)?;
    gerenciador(SC_MANAGER_CREATE_SERVICE)?;
    let destino = pasta_do_programa();
    let exe = destino.join("atalaia-agente.exe");
    let dados = estado::pasta();
    std::fs::create_dir_all(&destino).map_err(|e| format!("{}: {e}", destino.display()))?;
    std::fs::create_dir_all(&dados).map_err(|e| format!("{}: {e}", dados.display()))?;
    // Reinstalação: para o que estiver rodando antes de trocar o programa.
    let _ = std::fs::write(dados.join("manutencao"), "instalando");
    parar_servico(VIGIA);
    parar_servico(NUCLEO);
    super::auxiliar::encerrar_todos();
    let origem = std::env::current_exe().map_err(|e| e.to_string())?;
    if origem != exe {
        std::fs::copy(&origem, &exe).map_err(|e| format!("não consegui copiar o programa para {}: {e}", exe.display()))?;
    }
    // App do aluno (quando vem junto) e a página que aparece no lugar de uma aba fechada.
    let app = origem.parent().map(|p| p.join(APP_DO_ALUNO));
    if let Some(app) = app.filter(|a| a.exists() && *a != destino.join(APP_DO_ALUNO)) {
        std::fs::copy(&app, destino.join(APP_DO_ALUNO))
            .map_err(|e| format!("não consegui copiar o app do aluno para {}: {e}", destino.display()))?;
    }
    std::fs::write(destino.join("bloqueado.html"), PAGINA_DE_BLOQUEIO)
        .map_err(|e| format!("não consegui gravar a página de bloqueio: {e}"))?;
    // Pasta de dados: herança desligada, acesso só para SYSTEM e Administradores.
    // (S-1-5-18 = SYSTEM, S-1-5-32-544 = Administradores; os SIDs valem em qualquer idioma.)
    if !executar("icacls", &[&dados.display().to_string(), "/inheritance:r", "/grant:r", "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-544:(OI)(CI)F"]) {
        return Err("não consegui restringir a pasta de dados do agente".into());
    }
    let cfg = estado::configurar(codigo, painel, local)?;
    let _ = std::fs::remove_file(dados.join("pulso-nucleo.json"));
    let _ = std::fs::remove_file(dados.join("pulso-vigia.json"));
    let texto = "Atalaia - monitoramento de avaliações práticas (IFRN/NADIC). Só observa durante uma avaliação iniciada pelo professor.";
    criar_servico(NUCLEO, "Atalaia - agente de avaliação", texto, &format!("\"{}\" servico-nucleo", exe.display()))?;
    criar_servico(VIGIA, "Atalaia - vigia do agente", texto, &format!("\"{}\" servico-vigia", exe.display()))?;
    let _ = std::fs::remove_file(dados.join("manutencao"));
    if !iniciar_servico(NUCLEO) {
        return Err(format!("o serviço {NUCLEO} não iniciou (erro {})", ultimo_erro()));
    }
    if !iniciar_servico(VIGIA) {
        return Err(format!("o serviço {VIGIA} não iniciou (erro {})", ultimo_erro()));
    }
    println!("Agente {VERSAO} instalado em {}.", destino.display());
    if destino.join(APP_DO_ALUNO).exists() {
        println!("App do aluno instalado: é ele que aparece na tela do estudante durante a avaliação.");
    }
    println!("Serviços {NUCLEO} e {VIGIA} em execução (conta SYSTEM, início automático).");
    match &cfg.local {
        Some(l) => println!("Lugar: {}, PC {}. Ele aparece no painel do professor em alguns segundos.", l.laboratorio, l.pc),
        None => println!("Ele aparece no painel do professor em alguns segundos, sem lugar na planta (use --laboratorio e --pc)."),
    }
    Ok(())
}

/// Prepara a remoção sem apagar serviços, executáveis ou os dados de recuperação.
/// O Setup pode cancelar a desinstalação se a restauração falhar.
pub fn preparar_desinstalacao() -> Result<(), String> {
    let dados = estado::pasta();
    std::fs::create_dir_all(&dados).map_err(|e| format!("sem acesso aos dados do agente: {e}"))?;
    std::fs::write(dados.join("manutencao"), "desinstalando")
        .map_err(|e| format!("não consegui entrar em manutenção: {e}"))?;
    std::thread::sleep(Duration::from_millis(1500));
    for nome in [VIGIA, NUCLEO] {
        parar_servico(nome);
        if estado_do_servico(nome).is_some_and(|(estado, _)| estado != SERVICE_STOPPED) {
            return Err(format!("o serviço {nome} não parou; remoção cancelada"));
        }
    }
    super::auxiliar::encerrar_todos();
    super::etw::parar_sessao_orfa();
    super::navegadores::aplicar(None)
        .map_err(|e| format!("Não foi possível restaurar os navegadores: {e}. Os dados de recuperação foram preservados; corrija a causa e execute a desinstalação novamente."))?;
    Ok(())
}

pub fn cancelar_desinstalacao() -> Result<(), String> {
    let marcador = estado::pasta().join("manutencao");
    if marcador.exists() {
        std::fs::remove_file(marcador).map_err(|e| format!("não consegui sair da manutenção: {e}"))?;
    }
    for nome in [NUCLEO, VIGIA] {
        if estado_do_servico(nome).is_some_and(|(estado, _)| estado != SERVICE_RUNNING) && !iniciar_servico(nome) {
            return Err(format!("não consegui reiniciar {nome}"));
        }
    }
    Ok(())
}

pub fn desinstalar() -> Result<(), String> {
    preparar_desinstalacao()?;
    let scm = gerenciador(SC_MANAGER_CONNECT)?;
    let dados = estado::pasta();
    for nome in [VIGIA, NUCLEO] {
        let alca = unsafe { OpenServiceW(scm.0, w(nome).as_ptr(), 0x0001_0000) };
        if alca.is_null() {
            if ultimo_erro() != 1060 { return Err(format!("não consegui abrir {nome} para remoção (erro {})", ultimo_erro())); }
        } else {
            let servico = Servico(alca);
            if unsafe { DeleteService(servico.0) } == 0 && ultimo_erro() != 1072 {
                return Err(format!("não consegui remover {nome} (erro {})", ultimo_erro()));
            }
        }
    }
    std::fs::remove_dir_all(&dados)
        .map_err(|e| format!("Não foi possível remover os dados do agente: {e}"))?;
    if let Some(acima) = dados.parent() {
        let _ = std::fs::remove_dir(acima);              // %ProgramData%\Atalaia, se ficou vazia
    }
    let destino = pasta_do_programa();
    let eu = std::env::current_exe().unwrap_or_default();
    if eu.starts_with(&destino) {
        // Um programa não apaga o próprio arquivo enquanto roda: um cmd espera 2 s e remove a pasta.
        let _ = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", &format!("ping -n 3 127.0.0.1 >nul & rmdir /s /q \"{}\"", destino.display())])
            .current_dir(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()))
            .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
    } else {
        let _ = std::fs::remove_dir_all(&destino);
    }
    println!("Agente removido: serviços, programa e dados apagados.");
    Ok(())
}
