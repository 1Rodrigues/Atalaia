//! Abas dos navegadores por UI Automation (Chrome, Edge, Firefox e outros Chromium).
//!
//! Do navegador só se lê o que a própria janela mostra: o título de cada aba e, da aba ativa, o
//! domínio na barra de endereço. Nenhum conteúdo de página. Fechar uma aba é apertar o "x" dela
//! (padrão Invoke); sem o botão, a aba é selecionada e recebe Ctrl+W.

use super::tela;
use super::Regras;
use crate::comum;
use ::windows::core::BSTR;
use ::windows::Win32::Foundation::HWND;
use ::windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use ::windows::Win32::System::Variant::VARIANT;
use ::windows::Win32::UI::Accessibility::*;
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL,
};
use ::windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

// Vigia, DNS e comandos manuais podem mirar a mesma aba. A leitura do alvo e seu
// fechamento formam uma operação única; nunca segurar a trava nas esperas do DNS.
static FECHAMENTO: Mutex<()> = Mutex::new(());

/// Uma janela de navegador aberta na sessão do aluno.
struct Janela {
    alca: HWND,
    pid: u32,
    programa: String,
    caminho: String,
}

struct Aba {
    elemento: IUIAutomationElement,
    titulo: String,
    ativa: bool,
}

pub struct Com {
    uia: Option<IUIAutomation>,
}

impl Com {
    /// Liga o COM nesta thread (a que atende os pedidos) e abre a UI Automation.
    pub fn iniciar() -> Com {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            Com {
                uia: CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok(),
            }
        }
    }

    fn uia(&self) -> Result<&IUIAutomation, String> {
        self.uia
            .as_ref()
            .ok_or_else(|| "UI Automation indisponível nesta máquina".to_string())
    }

    fn janelas() -> Vec<Janela> {
        tela::janelas_visiveis()
            .into_iter()
            .filter_map(|alca| {
                let pid = tela::pid_de(alca);
                let caminho = tela::caminho_do_programa(pid)?;
                let programa = caminho.rsplit('\\').next().unwrap_or("").to_string();
                (comum::eh_navegador(&programa) && !tela::titulo_de(alca).trim().is_empty())
                    .then_some(Janela {
                        alca,
                        pid,
                        programa,
                        caminho,
                    })
            })
            .collect()
    }

    pub fn janelas_de_navegador(&self) -> Vec<isize> {
        Self::janelas()
            .into_iter()
            .map(|j| j.alca.0 as isize)
            .collect()
    }

    pub fn eh_janela_de_navegador(&self, janela: isize) -> bool {
        comum::eh_navegador(&tela::programa_de(tela::pid_de(HWND(janela as *mut _))))
    }

    pub fn fechar_se_proibida(
        &self,
        alca: isize,
        sites: &comum::RegrasDeSite,
        regras: &Regras,
    ) -> Option<Value> {
        let _fechamento = FECHAMENTO.lock().unwrap_or_else(|e| e.into_inner());
        let janela = Self::janelas()
            .into_iter()
            .find(|j| j.alca.0 as isize == alca)?;
        let host = self.dominio_da_janela(&janela)?;
        let motivo = sites.motivo(&host)?;
        let abas = self.abas_da_janela(&janela).ok()?;
        let aba = abas.iter().find(|a| a.ativa)?;
        self.fechar_com_pagina(&janela, aba, abas.len(), &host, regras)
            .ok()?;
        Some(
            json!({"dominio": host, "programa": janela.programa, "pid": janela.pid, "motivo": motivo}),
        )
    }

    /// Abas em segundo plano da janela `alca`. A barra de endereço só mostra a aba ativa e a aba
    /// de fundo só expõe o título, então cada uma é selecionada por um instante para ler o
    /// domínio; a que estava ativa volta ao final. Fecha as que `proibido` recusar (devolve o
    /// motivo) e devolve um registro de cada aba fechada.
    pub fn varrer_fundo(
        &self,
        alca: isize,
        proibido: &dyn Fn(&str) -> Option<&'static str>,
    ) -> Vec<Value> {
        let _fechamento = FECHAMENTO.lock().unwrap_or_else(|e| e.into_inner());
        let Some(janela) = Self::janelas()
            .into_iter()
            .find(|j| j.alca.0 as isize == alca)
        else {
            return Vec::new();
        };
        let Ok(abas) = self.abas_da_janela(&janela) else {
            return Vec::new();
        };
        let Some(original) = abas.iter().find(|a| a.ativa).map(|a| a.elemento.clone()) else {
            return Vec::new();
        };
        let mut fechadas = Vec::new();
        for aba in abas.iter().filter(|a| !a.ativa) {
            let Some(host) = self.ler_aba(&janela, aba) else {
                continue;
            };
            let Some(motivo) = proibido(&host) else {
                continue;
            };
            if self.fechar(&janela, aba).is_ok() {
                fechadas.push(json!({"dominio": host, "programa": janela.programa, "pid": janela.pid, "motivo": motivo,
                                     "fundo": true, "titulo": aba.titulo.chars().take(200).collect::<String>()}));
            }
        }
        if let Ok(selecao) = unsafe {
            original.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                UIA_SelectionItemPatternId,
            )
        } {
            let _ = unsafe { selecao.Select() };
        }
        fechadas
    }

    /// Seleciona a aba e lê o domínio na barra de endereço.
    fn ler_aba(&self, janela: &Janela, aba: &Aba) -> Option<String> {
        unsafe {
            aba.elemento
                .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                    UIA_SelectionItemPatternId,
                )
                .ok()?
                .Select()
                .ok()?;
        }
        // A troca de aba muda o título da janela; a barra de endereço muda junto.
        for _ in 0..12 {
            if tela::titulo_de(janela.alca).starts_with(&aba.titulo) {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        self.dominio_da_janela(janela)
    }

    fn condicao_tipo(&self, tipo: UIA_CONTROLTYPE_ID) -> Result<IUIAutomationCondition, String> {
        unsafe {
            self.uia()?
                .CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(tipo.0))
        }
        .map_err(|e| e.to_string())
    }

    fn abas_da_janela(&self, janela: &Janela) -> Result<Vec<Aba>, String> {
        unsafe {
            let raiz = self
                .uia()?
                .ElementFromHandle(janela.alca)
                .map_err(|e| e.to_string())?;
            let itens = raiz
                .FindAll(
                    TreeScope_Descendants,
                    &self.condicao_tipo(UIA_TabItemControlTypeId)?,
                )
                .map_err(|e| e.to_string())?;
            let titulo_da_janela = tela::titulo_de(janela.alca);
            let mut abas = Vec::new();
            for i in 0..itens.Length().unwrap_or(0) {
                let Ok(elemento) = itens.GetElement(i) else {
                    continue;
                };
                let titulo = elemento
                    .CurrentName()
                    .map(|n| n.to_string())
                    .unwrap_or_default();
                if titulo.trim().is_empty() {
                    continue;
                }
                let ativa = elemento
                    .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                        UIA_SelectionItemPatternId,
                    )
                    .and_then(|p| p.CurrentIsSelected())
                    .map(|s| s.as_bool())
                    // Sem o padrão de seleção: a aba ativa dá o título da janela.
                    .unwrap_or_else(|_| titulo_da_janela.starts_with(&titulo));
                abas.push(Aba {
                    elemento,
                    titulo,
                    ativa,
                });
            }
            Ok(abas)
        }
    }

    /// Domínio na barra de endereço da janela (o da aba ativa).
    fn dominio_da_janela(&self, janela: &Janela) -> Option<String> {
        unsafe {
            let uia = self.uia().ok()?;
            let raiz = uia.ElementFromHandle(janela.alca).ok()?;
            let condicao = if comum::nome_base(&janela.programa) == "firefox" {
                uia.CreatePropertyCondition(
                    UIA_AutomationIdPropertyId,
                    &VARIANT::from(BSTR::from("urlbar-input")),
                )
                .ok()?
            } else {
                self.condicao_tipo(UIA_EditControlTypeId).ok()?
            };
            let barra = raiz.FindFirst(TreeScope_Descendants, &condicao).ok()?;
            let valor = barra
                .GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .ok()?
                .CurrentValue()
                .ok()?;
            comum::dominio_de_endereco(&valor.to_string())
        }
    }

    /// Resposta do comando `abas`: `[{programa, pid, abas: [{titulo, ativa, dominio}]}]`.
    pub fn navegadores(&self) -> Result<Vec<Value>, String> {
        self.uia()?;
        let mut por_pid: BTreeMap<u32, (String, Vec<Value>)> = BTreeMap::new();
        for janela in Self::janelas() {
            let Ok(abas) = self.abas_da_janela(&janela) else {
                continue;
            };
            let dominio = abas
                .iter()
                .any(|a| a.ativa)
                .then(|| self.dominio_da_janela(&janela))
                .flatten();
            let entrada = por_pid
                .entry(janela.pid)
                .or_insert_with(|| (janela.programa.clone(), Vec::new()));
            for aba in abas {
                let titulo: String = aba.titulo.chars().take(200).collect();
                entrada.1.push(json!({"titulo": titulo, "ativa": aba.ativa, "dominio": if aba.ativa { dominio.clone() } else { None }}));
            }
        }
        Ok(por_pid
            .into_iter()
            .map(|(pid, (programa, abas))| json!({"programa": programa, "pid": pid, "abas": abas}))
            .collect())
    }

    fn fechar(&self, janela: &Janela, aba: &Aba) -> Result<(), String> {
        unsafe {
            if let Ok(botao) = aba.elemento.FindFirst(
                TreeScope_Descendants,
                &self.condicao_tipo(UIA_ButtonControlTypeId)?,
            ) {
                if let Ok(invocar) =
                    botao.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                {
                    if invocar.Invoke().is_ok() {
                        // Invoke confirma o pedido, não a remoção da aba. Dá ao navegador
                        // tempo para removê-la antes de outra origem consultar a mesma árvore.
                        for _ in 0..8 {
                            if aba.elemento.CurrentName().is_err() {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(25));
                        }
                        return Ok(());
                    }
                }
            }
            // Sem o "x": seleciona a aba e manda Ctrl+W para a janela do navegador.
            // Uma referência que já saiu da árvore não pode virar Ctrl+W na próxima aba.
            aba.elemento
                .CurrentName()
                .map_err(|e| format!("aba já indisponível: {e}"))?;
            if let Ok(selecao) = aba
                .elemento
                .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                    UIA_SelectionItemPatternId,
                )
            {
                selecao
                    .Select()
                    .map_err(|e| format!("não consegui selecionar a aba: {e}"))?;
            }
            let _ = SetForegroundWindow(janela.alca);
            std::thread::sleep(Duration::from_millis(150));
            if GetForegroundWindow() != janela.alca {
                return Err(
                    "não consegui trazer o navegador para a frente para fechar a aba".into(),
                );
            }
            let mesma_aba = self
                .abas_da_janela(janela)?
                .iter()
                .filter(|a| a.ativa)
                .any(|a| {
                    self.uia()
                        .and_then(|uia| {
                            uia.CompareElements(&a.elemento, &aba.elemento)
                                .map_err(|e| e.to_string())
                        })
                        .is_ok_and(|igual| igual.as_bool())
                });
            if !mesma_aba {
                return Err("a aba ativa mudou antes do fechamento".into());
            }
            ctrl_w();
            Ok(())
        }
    }

    /// Fecha a aba e abre a página "Este site é bloqueado" no mesmo navegador, se a política
    /// pedir. Com outras abas na janela, fecha primeiro (o site some na hora); sendo a única,
    /// a página abre antes, senão o navegador fecharia junto com a última aba e a levaria.
    fn fechar_com_pagina(
        &self,
        janela: &Janela,
        aba: &Aba,
        abas: usize,
        site: &str,
        regras: &Regras,
    ) -> Result<(), String> {
        if abas <= 1 {
            self.abrir_pagina(janela, site, regras, true);
            return self.fechar(janela, aba);
        }
        self.fechar(janela, aba)?;
        self.abrir_pagina(janela, site, regras, false);
        Ok(())
    }

    fn abrir_pagina(&self, janela: &Janela, site: &str, regras: &Regras, esperar: bool) {
        if !regras.pagina_bloqueio {
            return;
        }
        let Some(pagina) = pagina_de_bloqueio() else {
            return;
        };
        let endereco = comum::endereco_da_pagina(
            &pagina,
            site,
            &regras.disciplina,
            &regras.inicio,
            &regras.permitidos,
        );
        if std::process::Command::new(&janela.caminho)
            .arg(endereco)
            .spawn()
            .is_ok()
            && esperar
        {
            // A aba nova precisa entrar na janela antes de a última aba sair.
            std::thread::sleep(Duration::from_millis(900));
        }
    }

    /// Comando `fechar_aba` do professor: a aba com este título no navegador `pid`.
    pub fn fechar_por_titulo(&self, pid: u32, titulo: &str, regras: &Regras) -> Value {
        let _fechamento = FECHAMENTO.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(erro) = self.uia() {
            return json!({"ok": false, "erro": erro});
        }
        if titulo.trim().is_empty() {
            return json!({"ok": false, "erro": "título vazio"});
        }
        for janela in Self::janelas().into_iter().filter(|j| j.pid == pid) {
            let Ok(abas) = self.abas_da_janela(&janela) else {
                continue;
            };
            let Some(aba) = abas
                .iter()
                .find(|a| a.titulo == titulo)
                .or_else(|| abas.iter().find(|a| a.titulo.starts_with(titulo)))
            else {
                continue;
            };
            let dominio = if aba.ativa {
                self.dominio_da_janela(&janela)
            } else {
                None
            };
            return match self.fechar_com_pagina(
                &janela,
                aba,
                abas.len(),
                dominio.as_deref().unwrap_or(titulo),
                regras,
            ) {
                Ok(()) => {
                    json!({"ok": true, "programa": janela.programa, "pid": pid, "dominio": dominio})
                }
                Err(erro) => json!({"ok": false, "erro": erro}),
            };
        }
        json!({"ok": false, "erro": "aba não encontrada (já foi fechada?)"})
    }

    /// Site proibido aberto: fecha a aba ativa que mostra esse domínio. A consulta de nome chega
    /// antes de a página abrir, então tenta por alguns segundos.
    pub fn fechar_por_dominio(&self, dominio: &str, regras: &Regras) -> Value {
        if let Err(erro) = self.uia() {
            return json!({"ok": false, "erro": erro});
        }
        let motivo = |host: &str| {
            if !comum::mesmo_site(host, dominio) {
                return None;
            }
            regras.sites.as_ref().and_then(|sites| sites.motivo(host))
        };
        for _ in 0..8 {
            let fechamento = FECHAMENTO.lock().unwrap_or_else(|e| e.into_inner());
            for janela in Self::janelas() {
                let Some(host) = self.dominio_da_janela(&janela) else {
                    continue;
                };
                if motivo(&host).is_none() {
                    continue;
                }
                let Ok(abas) = self.abas_da_janela(&janela) else {
                    continue;
                };
                let Some(aba) = abas.iter().find(|a| a.ativa) else {
                    continue;
                };
                return match self.fechar_com_pagina(&janela, aba, abas.len(), &host, regras) {
                    Ok(()) => {
                        json!({"ok": true, "programa": janela.programa, "pid": janela.pid, "dominio": host,
                                     "titulo": aba.titulo.chars().take(200).collect::<String>()})
                    }
                    Err(erro) => json!({"ok": false, "erro": erro}),
                };
            }
            drop(fechamento);
            std::thread::sleep(Duration::from_millis(500));
        }
        // Nenhuma aba ativa com o site: aberto em segundo plano (Ctrl+clique, "abrir em nova aba").
        for janela in Self::janelas() {
            if let Some(fechada) = self
                .varrer_fundo(janela.alca.0 as isize, &motivo)
                .into_iter()
                .next()
            {
                return json!({"ok": true, "programa": fechada["programa"], "pid": fechada["pid"], "dominio": fechada["dominio"],
                              "titulo": fechada["titulo"]});
            }
        }
        json!({"ok": false, "erro": "nenhuma aba com esse site"})
    }
}

/// `bloqueado.html` instalada ao lado do agente (pasta do programa).
fn pagina_de_bloqueio() -> Option<String> {
    let perto = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join("bloqueado.html")));
    let instalada = std::env::var("ProgramFiles").ok().map(|p| {
        std::path::Path::new(&p)
            .join("Atalaia")
            .join("bloqueado.html")
    });
    [perto, instalada]
        .into_iter()
        .flatten()
        .find(|c| c.exists())
        .map(|c| c.display().to_string())
}

fn ctrl_w() {
    let tecla = |codigo: VIRTUAL_KEY, solta: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: codigo,
                dwFlags: if solta {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                ..Default::default()
            },
        },
    };
    let w = VIRTUAL_KEY(b'W' as u16);
    let sequencia = [
        tecla(VK_CONTROL, false),
        tecla(w, false),
        tecla(w, true),
        tecla(VK_CONTROL, true),
    ];
    unsafe {
        SendInput(&sequencia, std::mem::size_of::<INPUT>() as i32);
    }
}
