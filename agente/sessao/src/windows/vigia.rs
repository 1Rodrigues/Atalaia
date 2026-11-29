//! Vigia das abas: fecha na hora a aba de um site bloqueado (ou fora da lista, no modo "somente
//! sites permitidos"), sem depender de o navegador consultar o nome do site.
//!
//! A consulta de nome (DNS) só aparece quando o navegador ainda não sabe o endereço: com o nome em
//! cache ou a conexão reaproveitada, abrir o mesmo site de novo não gera nada para o núcleo ver.
//! Aqui o gatilho é a própria janela: o Windows avisa quando o título de uma janela muda (cada
//! navegação e cada troca de aba muda o título) e quando outra janela vem para a frente. A cada
//! aviso, o domínio da barra de endereço daquela janela é conferido com as regras. Uma varredura
//! lenta de todas as janelas de navegador cobre o que escapar dos avisos (inclusive as abas que
//! já estavam abertas quando a avaliação começou). A aba em segundo plano não mostra o endereço:
//! na primeira vez que uma janela de navegador é vista durante a avaliação, cada aba de fundo é
//! conferida uma vez (ver [`Com::varrer_fundo`]), para não sobrar aba proibida aberta antes. A
//! janela que ganha uma aba sem trocar a ativa (Ctrl+clique, "abrir em nova aba") é conferida de
//! novo. Nada disso roda com o cursor na barra de endereço: o texto ali é o que o aluno digita.
//!
//! Só funciona com avaliação em andamento e `fechar_abas` ligado no painel; fora disso, os avisos
//! do Windows chegam e são descartados sem olhar nada.

use super::abas::Com;
use super::Regras;
use crate::comum::RegrasDeSite;
use crate::ParaTela;
use ::windows::Win32::Foundation::HWND;
use ::windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use ::windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, GetMessageW, CHILDID_SELF, EVENT_OBJECT_NAMECHANGE,
    EVENT_SYSTEM_FOREGROUND, MSG, OBJID_WINDOW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// O que o vigia precisa para agir; `None` = fora da avaliação ou sem fechar abas.
pub(crate) type Alvo = Arc<Mutex<Option<(RegrasDeSite, Regras)>>>;

/// Intervalo da varredura de todas as janelas (o caminho rápido são os avisos do Windows).
const VARREDURA: Duration = Duration::from_millis(2500);
/// Depois de um aviso, a janela é conferida de novo: o título pode mudar antes de a barra de
/// endereço mostrar o endereço novo.
const RECONFERIR: Duration = Duration::from_millis(450);

static AVISOS: Mutex<Option<SyncSender<isize>>> = Mutex::new(None);

unsafe extern "system" fn ao_evento(_: HWINEVENTHOOK, _evento: u32, janela: HWND, objeto: i32, filho: i32, _: u32, _: u32) {
    // Só a janela em si (não botões, abas ou textos dentro dela).
    if objeto != OBJID_WINDOW.0 || filho != CHILDID_SELF as i32 || janela.0.is_null() {
        return;
    }
    if let Some(avisos) = AVISOS.lock().ok().and_then(|a| a.clone()) {
        let _ = avisos.try_send(janela.0 as isize);
    }
}

/// Liga o vigia: uma thread recebe os avisos do Windows, outra confere as janelas.
/// `fechadas` recebe cada aba fechada (vai para o núcleo virar evento).
pub(crate) fn ligar(alvo: Alvo, fechadas: Sender<Value>, para_tela: Sender<ParaTela>) {
    let (avisos, recebe) = mpsc::sync_channel(64);
    *AVISOS.lock().unwrap_or_else(|e| e.into_inner()) = Some(avisos);
    let _ = std::thread::Builder::new().name("atalaia-avisos".into()).stack_size(128 * 1024).spawn(|| unsafe {
        let jeito = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let _foco = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(ao_evento), 0, 0, jeito);
        let _titulo = SetWinEventHook(EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE, None, Some(ao_evento), 0, 0, jeito);
        // Os avisos fora de contexto chegam pela fila de mensagens desta thread.
        let mut mensagem = MSG::default();
        while GetMessageW(&mut mensagem, None, 0, 0).as_bool() {
            DispatchMessageW(&mensagem);
        }
    });
    let _ = std::thread::Builder::new().name("atalaia-vigia".into()).spawn(move || conferir(recebe, alvo, fechadas, para_tela));
}

fn conferir(avisos: Receiver<isize>, alvo: Alvo, fechadas: Sender<Value>, para_tela: Sender<ParaTela>) {
    let com = Com::iniciar();
    // Janela -> quando conferir de novo.
    let mut reconferir: HashMap<isize, Instant> = HashMap::new();
    // Janelas cujas abas de fundo já foram conferidas nesta avaliação.
    let mut varridas: HashSet<isize> = HashSet::new();
    // Contagem de abas e título da ativa da última vez que cada janela foi vista.
    let mut retratos: HashMap<isize, (usize, String)> = HashMap::new();
    let mut fora_da_avaliacao = true;
    let mut proxima_varredura = Instant::now() + VARREDURA;
    loop {
        let agora = Instant::now();
        let prazo = reconferir.values().copied().chain([proxima_varredura]).min().unwrap_or(proxima_varredura);
        let mut janelas: Vec<isize> = Vec::new();
        match avisos.recv_timeout(prazo.saturating_duration_since(agora)) {
            Ok(janela) => {
                // Uma navegação gera uma rajada de avisos: junta os que chegarem logo em seguida.
                std::thread::sleep(Duration::from_millis(40));
                janelas.push(janela);
                janelas.extend(avisos.try_iter());
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some((sites, regras)) = alvo.lock().ok().and_then(|a| a.clone()) else {
            reconferir.clear();
            varridas.clear();
            retratos.clear();
            fora_da_avaliacao = true;
            proxima_varredura = Instant::now() + VARREDURA;
            continue;
        };
        // A avaliação começa (ou volta) com uma varredura completa, sem esperar o intervalo.
        let varrer = std::mem::take(&mut fora_da_avaliacao);
        let agora = Instant::now();
        let mut vez: Vec<isize> = Vec::new();
        // Só janelas de navegador interessam; as outras saem aqui, sem UI Automation.
        for janela in janelas {
            if com.eh_janela_de_navegador(janela) {
                reconferir.insert(janela, agora + RECONFERIR);
                vez.push(janela);
            }
        }
        reconferir.retain(|janela, quando| {
            if *quando <= agora {
                vez.push(*janela);
                false
            } else {
                true
            }
        });
        let varreu = varrer || proxima_varredura <= agora;
        let mut abertas = Vec::new();
        if varreu {
            abertas = com.janelas_de_navegador();
            vez.extend(abertas.iter().copied());
            proxima_varredura = agora + VARREDURA;
        }
        vez.sort_unstable();
        vez.dedup();
        let proibido = |host: &str| sites.motivo(host);
        for janela in vez {
            let mut desta = Vec::new();
            desta.extend(com.fechar_se_proibida(janela, &sites, &regras));
            // Conferir as abas de fundo seleciona cada uma por um instante: nunca com o aluno
            // digitando na barra de endereço (fica para a próxima vez).
            if !com.editando_endereco(janela) {
                let retrato = com.retrato_das_abas(janela);
                let aba_nova_no_fundo = matches!((&retrato, retratos.get(&janela)),
                    (Some((n, ativa)), Some((antes, ativa_antes))) if n > antes && ativa == ativa_antes);
                if varridas.insert(janela) || aba_nova_no_fundo {
                    desta.extend(com.varrer_fundo(janela, &proibido));
                }
                if let Some(r) = retrato {
                    retratos.insert(janela, r);
                }
            }
            for fechada in desta {
                if let Some(dominio) = fechada["dominio"].as_str() {
                    let _ = para_tela.send(ParaTela::SiteBloqueado { dominio: dominio.to_string() });
                }
                if fechadas.send(fechada).is_err() {
                    return;
                }
            }
        }
        // Janelas fechadas saem do conjunto (o identificador pode ser reaproveitado).
        if varreu {
            varridas.retain(|j| abertas.contains(j));
            retratos.retain(|j, _| abertas.contains(j));
        }
    }
}
