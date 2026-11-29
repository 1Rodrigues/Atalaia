//! App do aluno na sessão gráfica do Ubuntu: o lado do núcleo.
//!
//! O núcleo roda como root, fora da sessão do estudante. Durante a avaliação ele abre o app do
//! aluno (`/opt/atalaia/atalaia-aluno`) na sessão gráfica de quem está logado, com a conta dele,
//! e conversa com o app por um socket Unix em `/run/atalaia/sessao.sock` (uma linha JSON por
//! mensagem, nos dois sentidos; o formato é o mesmo do canal nomeado do Windows, em
//! `agente/sessao/src/windows.rs`).
//!
//! Quem conecta é conferido pelo kernel (`SO_PEERCRED`): o executável do outro lado tem de ser o
//! app instalado ao lado do agente (só o root escreve ali). Um programa do aluno fingindo ser o
//! app vira alerta.
//!
//! O app roda com a conta do estudante, então ele pode encerrá-lo. O núcleo percebe o silêncio em
//! poucos segundos, alerta o professor e abre outro, como no Windows.

use super::sessoes::{da_frente, Sessao};
use crate::detectores::{Contexto, Detector, EmThread, Emissor};
use crate::protocolo::{novo_id, ALERTA, AVISO};
use atalaia_sessao::{DoAluno, ParaTela};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const APP_DO_ALUNO: &str = "atalaia-aluno";

/// Onde o app procura o núcleo. Fora do serviço (desenvolvimento), `ATALAIA_CANAL_SESSAO` muda.
pub fn caminho_do_canal() -> PathBuf {
    std::env::var("ATALAIA_CANAL_SESSAO").ok().filter(|c| !c.is_empty()).map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/run/atalaia/sessao.sock"))
}

type Retorno = Box<dyn FnOnce(Value) + Send>;

struct Central {
    emissor: Option<Emissor>,
    palavras: Vec<String>,
    pagina_bloqueio: bool,
    /// conta do Linux (uid) -> último contato do app
    vistos: HashMap<u32, Instant>,
    /// Última mensagem de cada tipo que define a tela: quem conecta depois recebe essas primeiro.
    retrato: BTreeMap<String, Value>,
    saida: HashMap<u32, Vec<Value>>,
    pedidos: HashMap<u32, Vec<Value>>,
    esperando: HashMap<String, Retorno>,
    janela: Option<(Value, Instant)>,
}

static ESCUTA_LIGADA: AtomicBool = AtomicBool::new(false);

fn central() -> std::sync::MutexGuard<'static, Central> {
    static CENTRAL: std::sync::OnceLock<Mutex<Central>> = std::sync::OnceLock::new();
    CENTRAL.get_or_init(|| Mutex::new(Central {
        emissor: None, palavras: Vec::new(), pagina_bloqueio: true, vistos: HashMap::new(), retrato: BTreeMap::new(),
        saida: HashMap::new(), pedidos: HashMap::new(), esperando: HashMap::new(), janela: None,
    })).lock().unwrap_or_else(|envenenado| envenenado.into_inner())
}

// ------------------------------------------------------------------ "estou ciente" guardado

fn arquivo_ciente() -> PathBuf {
    crate::estado::pasta().join("ciente.json")
}

fn chave_ciente(retrato: &BTreeMap<String, Value>) -> Option<Value> {
    let inicio = retrato.get("sessao").map(|s| s["inicio"].clone()).filter(|i| !i.is_null())?;
    let aluno = retrato.get("aluno").filter(|a| a["recusado"] != true && a["nome"].as_str().is_some_and(|n| !n.is_empty()))?;
    let matricula = aluno["matricula"].as_str().filter(|m| !m.is_empty())?;
    Some(json!({"inicio": inicio, "matricula": matricula}))
}

fn guardar_ciente(retrato: &BTreeMap<String, Value>) {
    if let Some(chave) = chave_ciente(retrato) {
        let marca = json!({"chave": chave, "momento": super::momento_da_sessao()});
        let _ = crate::estado::gravar_atomico(&arquivo_ciente(), marca.to_string().as_bytes());
    }
}

fn esquecer_ciente(retrato: &mut BTreeMap<String, Value>) {
    retrato.remove("z_monitorado");
    let _ = std::fs::remove_file(arquivo_ciente());
}

fn ciente_guardado(retrato: &BTreeMap<String, Value>) -> bool {
    let Some(chave) = chave_ciente(retrato) else { return false };
    std::fs::read(arquivo_ciente()).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .is_some_and(|g| g["chave"] == chave && crate::estado::mesmo_momento(&g["momento"], &super::momento_da_sessao()))
}

// ------------------------------------------------------------------ o que o núcleo usa

pub fn presente() -> bool {
    ESCUTA_LIGADA.load(Ordering::Acquire) && central().vistos.values().any(|v| v.elapsed() < Duration::from_secs(4))
}

/// Manda uma novidade para a tela do aluno, já e para quem conectar depois.
pub fn para_tela(novidade: &ParaTela) {
    let linha = novidade.para_json();
    let mut central = central();
    let tipo = linha["t"].as_str().unwrap_or("").to_string();
    match tipo.as_str() {
        "sessao" | "aluno" | "bloquear_tela" => {
            if tipo == "sessao" && (linha["estado"] == "encerrada"
                || central.retrato.get("sessao").is_some_and(|s| s["inicio"] != linha["inicio"])) {
                esquecer_ciente(&mut central.retrato);
            }
            if tipo == "aluno" && (linha["recusado"] == true || central.retrato.get("aluno").is_some_and(|a| a["matricula"] != linha["matricula"])) {
                esquecer_ciente(&mut central.retrato);
            }
            central.retrato.insert(tipo.clone(), linha.clone());
        }
        "encerrar" => {
            esquecer_ciente(&mut central.retrato);
            central.retrato.clear();
        }
        _ => {}
    }
    if !central.retrato.contains_key("z_monitorado") && tipo == "aluno" && ciente_guardado(&central.retrato) {
        // O núcleo reiniciou com a mesma avaliação e o mesmo aluno, que já tinha confirmado.
        central.retrato.insert("z_monitorado".into(), ParaTela::Monitorado.para_json());
        guardar_ciente(&central.retrato);
        for fila in central.saida.values_mut() {
            fila.push(linha.clone());
            fila.push(ParaTela::Monitorado.para_json());
        }
        return;
    }
    for fila in central.saida.values_mut() {
        fila.push(linha.clone());
    }
}

pub fn janela_em_foco() -> Option<Value> {
    central().janela.as_ref().filter(|(_, quando)| quando.elapsed() < Duration::from_secs(5)).map(|(j, _)| j.clone())
}

/// Pede algo que só a sessão do aluno faz (captura, abas). `retorno` recebe a resposta, ou o erro
/// se o app não estiver aberto ou não responder a tempo.
pub fn pedir(mut pedido: Value, espera: Duration, retorno: Retorno) {
    let id = novo_id();
    pedido["id"] = json!(id);
    {
        let mut central = central();
        let alvo = central.vistos.iter().filter(|(_, v)| v.elapsed() < Duration::from_secs(4))
            .max_by_key(|(_, v)| **v).map(|(uid, _)| *uid);
        let Some(alvo) = alvo else {
            drop(central);
            retorno(json!({"ok": false, "erro": "o app do aluno não está aberto nesta máquina"}));
            return;
        };
        central.pedidos.entry(alvo).or_default().push(pedido);
        central.esperando.insert(id.clone(), retorno);
    }
    let _ = std::thread::Builder::new().name("pedido".into()).stack_size(64 * 1024).spawn(move || {
        std::thread::sleep(espera);
        let esquecido = central().esperando.remove(&id);
        if let Some(retorno) = esquecido {
            retorno(json!({"ok": false, "erro": "o app do aluno não respondeu a tempo"}));
        }
    });
}

// ------------------------------------------------------------------ canal

/// O app do aluno instalado ao lado do agente (só o root escreve nessa pasta).
fn app_do_aluno() -> Option<PathBuf> {
    let app = std::env::current_exe().ok()?.parent()?.join(APP_DO_ALUNO);
    app.exists().then_some(app)
}

/// (pid, uid) de quem está do outro lado do socket, pelo kernel.
fn quem_conectou(conexao: &UnixStream) -> Option<(u32, u32)> {
    use std::os::fd::AsRawFd;
    let mut cred = libc::ucred { pid: 0, uid: 0, gid: 0 };
    let mut tamanho = std::mem::size_of::<libc::ucred>() as u32;
    let ok = unsafe {
        libc::getsockopt(conexao.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, &mut cred as *mut _ as *mut libc::c_void, &mut tamanho)
    } == 0;
    ok.then_some((cred.pid as u32, cred.uid))
}

fn registrar_acao(emissor: &Emissor, acao: DoAluno) {
    let (tipo, gravidade, descricao) = acao.evento();
    emissor.emitir_espacado(&format!("aluno|{tipo}"), Duration::from_secs(2), tipo, gravidade, descricao, acao.detalhes());
}

/// Processa um estado vindo do app e monta a resposta (o mesmo contrato do Windows).
fn responder(conta: u32, estado: &Value) -> Value {
    let mut prontos: Vec<(Retorno, Value)> = Vec::new();
    let resposta = {
        let mut central = central();
        central.vistos.insert(conta, Instant::now());
        let ativa = central.emissor.is_some();
        if let Some(emissor) = central.emissor.clone() {
            for janela in estado["janelas"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
                let (palavra, programa) = (janela["palavra"].as_str().unwrap_or("?"), janela["programa"].as_str().unwrap_or("?"));
                let titulo: String = janela["titulo"].as_str().unwrap_or("").chars().take(120).collect();
                let na_frente = janela["foco"].as_bool() == Some(true);
                let foco = if na_frente { "em primeiro plano" } else { "aberta" };
                let (chave, espaco) = if na_frente { ("frente", 120) } else { ("fundo", 900) };
                // A palavra no título de uma página de busca ("gemini - Pesquisa Google") é aviso.
                let busca = crate::politica::eh_navegador(programa) && crate::politica::titulo_e_busca(&titulo);
                let gravidade = if busca { AVISO } else { ALERTA };
                emissor.emitir_espacado(&format!("janela|{programa}|{palavra}|{titulo}|{chave}"), Duration::from_secs(espaco), "janela_ia", gravidade,
                    &format!("Janela {foco} com \"{palavra}\" no título: {titulo} ({programa})"),
                    json!({"palavra": palavra, "programa": programa, "titulo": titulo, "foco": janela["foco"]}));
            }
            for acao in estado["do_aluno"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
                if let Some(acao) = DoAluno::de_json(acao) {
                    if acao == DoAluno::Ciente && central.retrato.get("aluno").is_some_and(|a| a["nome"].as_str().is_some_and(|n| !n.is_empty()) && a["recusado"] != true) {
                        central.retrato.insert("z_monitorado".into(), ParaTela::Monitorado.para_json());
                        guardar_ciente(&central.retrato);
                    }
                    if matches!(acao, DoAluno::NaoSouEu | DoAluno::Identificar { .. }) {
                        esquecer_ciente(&mut central.retrato);
                    }
                    match &acao {
                        DoAluno::Identificar { matricula } => crate::estado::guardar_aluno(matricula, crate::estado::situacao::ENVIADA),
                        DoAluno::NaoSouEu => crate::estado::esquecer_aluno(),
                        _ => {}
                    }
                    registrar_acao(&emissor, acao);
                }
            }
        }
        if ativa && estado["janela"].is_object() {
            let janela = &estado["janela"];
            let programa: String = janela["programa"].as_str().unwrap_or("").chars().take(80).collect();
            let titulo: String = janela["titulo"].as_str().unwrap_or("").chars().take(200).collect();
            central.janela = Some((json!({"programa": programa, "titulo": titulo}), Instant::now()));
        }
        for resposta in estado["respostas"].as_array().map(Vec::as_slice).unwrap_or(&[]) {
            if let Some(retorno) = resposta["id"].as_str().and_then(|id| central.esperando.remove(id)) {
                prontos.push((retorno, resposta.clone()));
            }
        }
        let sessao_tela = central.retrato.get("sessao").cloned().unwrap_or(Value::Null);
        json!({
            "ativa": ativa,
            "palavras": central.palavras,
            // No Linux, quem barra o site é a política do navegador; o app não fecha abas.
            "regras_de_site": Value::Null,
            "pagina_bloqueio": central.pagina_bloqueio,
            "disciplina": sessao_tela["disciplina"],
            "inicio": sessao_tela["inicio"],
            "para_tela": central.saida.get_mut(&conta).map(std::mem::take).unwrap_or_default(),
            "pedidos": if ativa { central.pedidos.remove(&conta).unwrap_or_default() } else { Vec::new() },
        })
    };
    for (retorno, resposta) in prontos {
        retorno(resposta);
    }
    resposta
}

fn atender(conexao: UnixStream) {
    let Some((pid, conta)) = quem_conectou(&conexao) else { return };
    let caminho = std::fs::read_link(format!("/proc/{pid}/exe")).ok();
    let meu = std::env::current_exe().ok();
    let legitimo = caminho.is_some() && (caminho == meu || caminho == app_do_aluno());
    if !legitimo {
        if let Some(emissor) = central().emissor.clone() {
            emissor.emitir_espacado("auxiliar_falso", Duration::from_secs(60), "auxiliar_falso", ALERTA,
                "Um programa tentou se passar pelo app do aluno do Atalaia",
                json!({"pid": pid, "caminho": caminho.map(|c| c.display().to_string())}));
        }
        return;
    }
    {
        let mut central = central();
        let retrato: Vec<Value> = central.retrato.values().cloned().collect();
        central.saida.insert(conta, retrato);
    }
    let _ = conexao.set_read_timeout(Some(Duration::from_secs(10)));
    let Ok(escrita) = conexao.try_clone() else { return };
    let mut escrita = escrita;
    let mut leitor = BufReader::with_capacity(64 * 1024, conexao);
    let mut linha = String::new();
    loop {
        linha.clear();
        // Uma captura de tela vem numa linha só: limite generoso, mas com teto.
        match std::io::Read::take(&mut leitor, 24 * 1024 * 1024).read_line(&mut linha) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let Ok(estado) = serde_json::from_str::<Value>(&linha) else { break };
        let resposta = responder(conta, &estado);
        if writeln!(escrita, "{resposta}").is_err() {
            break;
        }
    }
    let mut central = central();
    central.vistos.remove(&conta);
    central.saida.remove(&conta);
    central.pedidos.remove(&conta);
}

fn escutar() {
    let caminho = caminho_do_canal();
    if let Some(pasta) = caminho.parent() {
        let _ = std::fs::create_dir_all(pasta);
    }
    let _ = std::fs::remove_file(&caminho);
    let ouvinte = match UnixListener::bind(&caminho) {
        Ok(o) => o,
        Err(erro) => {
            crate::estado::registrar(&format!("canal com o app do aluno: {}: {erro}", caminho.display()));
            ESCUTA_LIGADA.store(false, Ordering::Release);
            return;
        }
    };
    // Qualquer conta abre o socket; quem é aceito o núcleo confere pelo executável.
    #[allow(clippy::permissions_set_readonly_false)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&caminho, std::fs::Permissions::from_mode(0o666));
    }
    for conexao in ouvinte.incoming().flatten() {
        let _ = std::thread::Builder::new().name("app-do-aluno".into()).stack_size(256 * 1024).spawn(move || atender(conexao));
    }
}

// ------------------------------------------------------------------ abrir o app na sessão gráfica

/// Ambiente gráfico da sessão (DISPLAY, XAUTHORITY, barramento): copiado de um processo do
/// estudante que já está na tela.
fn ambiente_da_sessao(sessao: &Sessao) -> Option<Vec<(String, String)>> {
    let mut melhor: Option<Vec<(String, String)>> = None;
    for item in std::fs::read_dir("/proc").ok()?.flatten() {
        let Ok(pid) = item.file_name().to_string_lossy().parse::<u32>() else { continue };
        if std::os::unix::fs::MetadataExt::uid(&item.metadata().ok()?) != sessao.uid || pid == std::process::id() {
            continue;
        }
        let Ok(bruto) = std::fs::read(format!("/proc/{pid}/environ")) else { continue };
        let pares: Vec<(String, String)> = bruto.split(|b| *b == 0).filter_map(|v| {
            let texto = String::from_utf8_lossy(v);
            let (k, valor) = texto.split_once('=')?;
            ["DISPLAY", "XAUTHORITY", "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR", "XDG_SESSION_TYPE",
             "XDG_CURRENT_DESKTOP", "LANG", "LANGUAGE", "LC_ALL", "LC_MESSAGES"]
                .contains(&k).then(|| (k.to_string(), valor.to_string()))
        }).collect();
        if pares.iter().any(|(k, _)| k == "DISPLAY") {
            if pares.iter().any(|(k, _)| k == "XAUTHORITY") {
                return Some(pares);
            }
            melhor.get_or_insert(pares);
        }
    }
    melhor.or_else(|| (!sessao.tela.is_empty()).then(|| vec![("DISPLAY".into(), sessao.tela.clone())]))
}

fn abrir_na_sessao(sessao: &Sessao) -> Option<std::process::Child> {
    let app = app_do_aluno()?;
    let ambiente = ambiente_da_sessao(sessao)?;
    let senhas = std::fs::read_to_string("/etc/passwd").ok()?;
    let (gid, casa) = senhas.lines().find_map(|l| {
        let c: Vec<&str> = l.split(':').collect();
        (c.len() > 5 && c[0] == sessao.usuario).then(|| (c[3].parse::<u32>().ok(), c[5].to_string()))
    })?;
    let gid = gid?;
    let usuario = std::ffi::CString::new(sessao.usuario.clone()).ok()?;
    let mut comando = std::process::Command::new(&app);
    comando.arg("--agente").env_clear().envs(ambiente).env("HOME", casa).env("USER", &sessao.usuario)
        .env("ATALAIA_CANAL_SESSAO", caminho_do_canal())
        .env("XDG_RUNTIME_DIR", format!("/run/user/{}", sessao.uid))
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    use std::os::unix::process::CommandExt;
    let uid = sessao.uid;
    unsafe {
        comando.pre_exec(move || {
            // Grupos do estudante, depois o grupo e a conta: o app não herda nada do root.
            if libc::initgroups(usuario.as_ptr(), gid) != 0 || libc::setgid(gid) != 0 || libc::setuid(uid) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            libc::setsid();
            desbloquear_sinais();
            Ok(())
        });
    }
    comando.spawn().ok()
}

/// O núcleo bloqueia SIGTERM, SIGINT e SIGHUP em todas as threads (quem os recebe é a thread
/// dos sinais), e a máscara passa para o processo filho. Sem isto, o app do aluno não fechava
/// com o `kill` comum nem no fim da sessão gráfica. Só chama função segura entre fork e exec.
fn desbloquear_sinais() {
    unsafe {
        let mut vazio: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut vazio);
        libc::pthread_sigmask(libc::SIG_SETMASK, &vazio, std::ptr::null_mut());
    }
}

/// Durante a avaliação: garante o app do aluno vivo na sessão gráfica de quem está na tela.
pub fn detector() -> Box<dyn Detector> {
    EmThread::novo("auxiliar", |contexto: Contexto| {
        let atualizar = |central: &mut Central| {
            let politica = contexto.politica();
            central.palavras = politica.palavras_janela.clone();
            central.pagina_bloqueio = politica.pagina_bloqueio;
        };
        {
            let mut central = central();
            central.vistos.clear();
            central.emissor = Some(contexto.emissor.clone());
            atualizar(&mut central);
        }
        if !ESCUTA_LIGADA.swap(true, Ordering::AcqRel) {
            let _ = std::thread::Builder::new().name("canal-sessao".into()).stack_size(128 * 1024).spawn(escutar);
        }
        // ATALAIA_SEM_APP=1: o núcleo não abre o app sozinho (testes, que abrem o app numa tela falsa).
        let app = app_do_aluno().filter(|_| !std::env::var("ATALAIA_SEM_APP").is_ok_and(|v| v == "1"));
        crate::estado::registrar(&format!("app do aluno: {}", app.as_ref().map_or("não instalado".into(), |a| a.display().to_string())));
        // (sessão, processo, aberto em, já respondeu)
        let mut aberto: Option<(String, std::process::Child, Instant, bool)> = None;
        loop {
            atualizar(&mut central());
            let sessao = da_frente().filter(|s| s.grafica());
            if let (Some(sessao), true) = (sessao, app.is_some()) {
                let vivo = central().vistos.get(&sessao.uid).is_some_and(|v| v.elapsed() < Duration::from_secs(4));
                let trocou = aberto.as_ref().is_some_and(|(id, ..)| *id != sessao.id);
                if trocou {
                    if let Some((_, mut filho, ..)) = aberto.take() {
                        let _ = filho.kill();
                        let _ = filho.wait();
                    }
                }
                let morto = aberto.as_mut().is_some_and(|(_, filho, ..)| filho.try_wait().ok().flatten().is_some());
                match aberto.as_mut() {
                    Some((_, _, _, respondeu)) if vivo && !morto => *respondeu = true,
                    Some((_, _, desde, _)) if !morto && desde.elapsed() < Duration::from_secs(8) => {}
                    Some((_, filho, desde, respondeu)) => {
                        if *respondeu {
                            contexto.emissor.emitir_espacado(&format!("auxiliar|{}", sessao.id), Duration::from_secs(10), "auxiliar_ausente", ALERTA,
                                &format!("App do aluno parou de responder na sessão de {} (encerrado ou suspenso); o agente abriu outro", sessao.usuario),
                                json!({"usuario": sessao.usuario, "sessao": sessao.id}));
                        }
                        let _ = filho.kill();
                        let _ = filho.wait();
                        match abrir_na_sessao(&sessao) {
                            Some(novo) => {
                                *filho = novo;
                                *desde = Instant::now();
                                *respondeu = false;
                            }
                            None => *desde = Instant::now(),
                        }
                    }
                    None => {
                        if let Some(filho) = abrir_na_sessao(&sessao) {
                            aberto = Some((sessao.id.clone(), filho, Instant::now(), false));
                        }
                    }
                }
            }
            if !contexto.dormir(Duration::from_millis(500)) {
                break;
            }
        }
        // Fim da avaliação: o app recebe "ativa: false" e fecha sozinho.
        {
            let mut central = central();
            central.emissor = None;
            central.janela = None;
            central.pedidos.clear();
        }
        std::thread::sleep(Duration::from_millis(1500));
        if let Some((_, mut filho, ..)) = aberto {
            let _ = filho.kill();
            let _ = filho.wait();
        }
    })
}

#[cfg(test)]
mod testes {
    use super::desbloquear_sinais;
    use std::os::unix::process::CommandExt;

    /// Máscara de sinais bloqueados do processo filho, como o `/proc` mostra.
    fn mascara_do_filho(desbloquear: bool) -> String {
        let mut comando = std::process::Command::new("/bin/sh");
        comando.args(["-c", "grep SigBlk /proc/self/status"]);
        if desbloquear {
            unsafe {
                comando.pre_exec(|| {
                    desbloquear_sinais();
                    Ok(())
                });
            }
        }
        String::from_utf8_lossy(&comando.output().unwrap().stdout).trim().to_string()
    }

    #[test]
    fn app_do_aluno_nao_herda_os_sinais_bloqueados_do_nucleo() {
        let resultado = std::thread::spawn(|| {
            unsafe {
                let mut sinais: libc::sigset_t = std::mem::zeroed();
                libc::sigemptyset(&mut sinais);
                libc::sigaddset(&mut sinais, libc::SIGTERM);
                libc::pthread_sigmask(libc::SIG_BLOCK, &sinais, std::ptr::null_mut());
            }
            (mascara_do_filho(false), mascara_do_filho(true))
        }).join().unwrap();
        assert!(!resultado.0.ends_with("0000000000000000"), "o teste precisa da máscara herdada: {}", resultado.0);
        assert!(resultado.1.ends_with("0000000000000000"), "{}", resultado.1);
    }
}
