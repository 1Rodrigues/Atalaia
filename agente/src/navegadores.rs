//! Política gerenciada dos navegadores durante a avaliação.
//!
//! Chrome, Chromium, Edge, Brave e Firefox leem "políticas gerenciadas", as mesmas que empresas
//! usam para bloquear sites nos computadores dos funcionários: no Windows, no registro
//! (`HKLM\SOFTWARE\Policies`); no Linux, em arquivos JSON em `/etc`. Com a lista de sites da
//! avaliação gravada ali, o próprio navegador se recusa a abrir o site proibido: a página nem
//! carrega, sem custo de CPU para o agente.
//!
//! É uma camada a mais, não a única: navegador que não lê política (portátil, desconhecido)
//! continua sendo pego pela rede, pelos processos e pelo vigia das abas.
//!
//! A alteração é temporária: gravada no início da avaliação e desfeita no fim. O que estava lá
//! antes (política da TI do campus) é guardado e devolvido como estava. Se o agente cair no meio,
//! ele mesmo desfaz ao voltar sem avaliação em curso, e a desinstalação também desfaz.
//!
//! Este módulo só decide O QUE gravar; onde e como é de cada sistema
//! (`win/navegadores.rs`, `plataforma/linux/navegadores.rs`).

use crate::detectores::{Contexto, Detector, EmThread};
use crate::politica::{Politica, DOMINIOS_DOH};
use crate::protocolo::{AVISO, INFO};
use serde_json::{json, Value};
use std::time::Duration;

/// Só elimina o diário depois de restaurar tudo. Erros de leitura, formato ou escrita
/// deixam a recuperação disponível para uma nova tentativa do administrador.
#[cfg(any(windows, test))]
pub(crate) fn restaurar_anotacoes(
    arquivo: &std::path::Path,
    restaurar: impl FnOnce(&Value) -> Result<(), String>,
) -> Result<(), String> {
    let bytes = match std::fs::read(arquivo) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("não consegui ler o diário de restauração: {e}")),
    };
    let anotado: Value = serde_json::from_slice(&bytes)
        .map_err(|e| format!("diário de restauração inválido: {e}"))?;
    if !anotado["antes"].is_array() || !anotado["criadas"].is_array() {
        return Err("diário de restauração sem os valores originais".into());
    }
    restaurar(&anotado)?;
    std::fs::remove_file(arquivo).map_err(|e| format!("não consegui concluir a restauração: {e}"))
}

/// Sites para o navegador bloquear e liberar. `bloquear` com `*` é "tudo, menos `permitir`".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Regras {
    pub bloquear: Vec<String>,
    pub permitir: Vec<String>,
}

/// Pasta da página de bloqueio do Atalaia (`bloqueado.html`), liberada mesmo no modo "somente
/// os sites permitidos". Chromium usa prefixo de caminho e Firefox usa um padrão com asterisco.
#[cfg(windows)]
const PASTA_PAGINA_DE_BLOQUEIO: &str = "file:///C:/Program%20Files/Atalaia/";
/// No Ubuntu, o pacote `.deb` instala a página ao lado do agente.
#[cfg(not(windows))]
const PASTA_PAGINA_DE_BLOQUEIO: &str = "file:///opt/atalaia/";

impl Regras {
    /// As regras da avaliação, ou nada se o professor desligou a política do navegador.
    pub fn da_politica(politica: &Politica) -> Option<Regras> {
        if !politica.politica_navegador || politica.so_registrar {
            return None;
        }
        // Páginas internas do próprio navegador continuam abrindo (configurações, nova aba).
        let internas = ["chrome://*", "edge://*", "brave://*", "about:blank"];
        if politica.somente_permitidos() {
            let mut permitir: Vec<String> = politica.liberados.clone();
            permitir.extend(internas.iter().map(|s| s.to_string()));
            permitir.push(PASTA_PAGINA_DE_BLOQUEIO.into());
            return Some(Regras { bloquear: vec!["*".into()], permitir: sem_repetir(permitir) });
        }
        // A lista de liberados prevalece sobre o catálogo e os complementos.
        let mut bloquear: Vec<String> = politica.dominios.iter().flat_map(|(_, lista)| lista.iter().cloned()).collect();
        let liberado = |d: &str| crate::politica::dominio_em(d, politica.liberados.iter().map(String::as_str)).is_some();
        bloquear.retain(|d| !liberado(d));
        for dominio in politica.complementos().chain(DOMINIOS_DOH.iter().copied()) {
            if !liberado(dominio) {
                bloquear.push(dominio.to_string());
            }
        }
        Some(Regras { bloquear: sem_repetir(bloquear), permitir: sem_repetir(politica.liberados.clone()) })
    }

    /// Chrome, Chromium, Brave e Edge: o mesmo formato (o Edge ganha uma chave a mais).
    ///
    /// Além das listas: DNS cifrado desligado e QUIC desligado, para o nome do site continuar
    /// visível para o agente (consulta de DNS e TLS comum), e o assistente de IA embutido
    /// desligado (Gemini no Chrome, barra lateral com o Copilot no Edge). Chave que o navegador
    /// não conhece é ignorada por ele.
    pub fn chromium(&self, edge: bool) -> Value {
        let mut permitir = self.permitir.clone();
        if PASTA_PAGINA_DE_BLOQUEIO.contains('%') && permitir.iter().any(|p| p == PASTA_PAGINA_DE_BLOQUEIO) {
            // O Chromium decodifica o filtro de arquivo, mas compara com o caminho da URL.
            permitir.push(PASTA_PAGINA_DE_BLOQUEIO.replace('%', "%25"));
        }
        let mut valor = json!({
            "URLBlocklist": self.bloquear,
            "URLAllowlist": permitir,
            "DnsOverHttpsMode": "off",
            "QuicAllowed": false,
            "GeminiSettings": 1,
        });
        if edge {
            valor["HubsSidebarEnabled"] = json!(false);
        }
        valor
    }

    /// Firefox: `policies.json` (Linux) ou as mesmas chaves no registro (Windows).
    pub fn firefox(&self) -> Value {
        let padroes = |lista: &[String]| -> Vec<String> {
            lista.iter().flat_map(|d| {
                if d == "*" {
                    vec!["<all_urls>".to_string()]
                } else if d.starts_with("file:///") {
                    vec![format!("{d}*")]
                } else if let Some(host) = d.strip_prefix('.') {
                    vec![format!("*://{host}/*")]
                } else if d.contains("://") || d.contains(':') {
                    Vec::new()                              // páginas internas: só do Chromium
                } else {
                    vec![format!("*://{d}/*"), format!("*://*.{d}/*")]
                }
            }).collect()
        };
        let regras = json!({
            "WebsiteFilter": {"Block": padroes(&self.bloquear), "Exceptions": padroes(&self.permitir)},
            "DNSOverHTTPS": {"Enabled": false, "Locked": true},
        });
        #[cfg(target_os = "linux")]
        let regras = {
            let mut regras = regras;
            regras["FirefoxHome"] = json!({"TopSites": false, "SponsoredTopSites": false, "Highlights": false,
                                           "Pocket": false, "SponsoredPocket": false, "Snippets": false});
            regras["NetworkPrediction"] = json!(false);
            regras
        };
        regras
    }
}

fn sem_repetir(lista: Vec<String>) -> Vec<String> {
    let mut saida: Vec<String> = Vec::new();
    for item in lista {
        let item = if item.starts_with("file:///") { item } else { item.trim().trim_end_matches('.').to_lowercase() };
        if !item.is_empty() && !saida.contains(&item) {
            saida.push(item);
        }
    }
    saida
}

/// Liga a política no início da avaliação, acompanha as mudanças do professor e desliga no fim.
pub fn detector() -> Box<dyn Detector> {
    EmThread::novo("navegadores", |contexto: Contexto| {
        let mut aplicadas: Option<Regras> = None;
        let mut erro_avisado = false;
        loop {
            let desejadas = Regras::da_politica(&contexto.politica());
            if desejadas != aplicadas {
                match crate::plataforma::politica_dos_navegadores(desejadas.as_ref()) {
                    Ok(navegadores) => {
                        if let Some(regras) = &desejadas {
                            let modo = if regras.bloquear == ["*"] { "somente os sites permitidos" } else { "sites da lista de bloqueio" };
                            contexto.emissor.emitir("politica_navegador", INFO,
                                &format!("Política dos navegadores aplicada ({modo})"),
                                json!({"navegadores": navegadores, "bloqueados": regras.bloquear.len(), "permitidos": regras.permitir.len()}));
                        }
                        aplicadas = desejadas;
                        erro_avisado = false;
                    }
                    Err(erro) => {
                        if !erro_avisado {
                            contexto.emissor.emitir("politica_navegador_falhou", AVISO,
                                &format!("Não consegui aplicar a política dos navegadores: {erro}"), json!({"erro": erro}));
                            erro_avisado = true;
                        }
                    }
                }
            }
            if !contexto.dormir(Duration::from_secs(2)) {
                break;
            }
        }
        if aplicadas.is_some() {
            if let Err(erro) = crate::plataforma::politica_dos_navegadores(None) {
                crate::estado::registrar(&format!("não consegui desfazer a política dos navegadores: {erro}"));
            }
        }
    })
}

/// Ao ligar o agente sem avaliação em curso: desfaz uma política que tenha ficado de uma avaliação
/// interrompida (queda de energia, agente encerrado no meio).
pub fn desfazer_restos() {
    if let Err(erro) = crate::plataforma::politica_dos_navegadores(None) {
        crate::estado::registrar(&format!("não consegui desfazer a política dos navegadores: {erro}"));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn politica(valor: Value) -> Politica {
        Politica::do_painel(&valor)
    }

    #[test]
    fn desligada_nao_grava_nada() {
        assert_eq!(Regras::da_politica(&politica(json!({"politica_navegador": false}))), None);
    }

    #[test]
    fn ligada_por_padrao() {
        assert!(Regras::da_politica(&politica(json!({}))).is_some());
    }

    #[test]
    fn somente_permitidos_bloqueia_tudo_menos_a_lista() {
        let r = Regras::da_politica(&politica(json!({"internet": "permitidos", "dominios_liberados": ["ifrn.edu.br", "Moodle.ifrn.edu.br.", ".google.com"]}))).unwrap();
        assert_eq!(r.bloquear, vec!["*"]);
        assert!(r.permitir.contains(&"ifrn.edu.br".to_string()) && r.permitir.contains(&"moodle.ifrn.edu.br".to_string()));
        let ff = r.firefox();
        assert_eq!(ff["WebsiteFilter"]["Block"], json!(["<all_urls>"]));
        assert!(ff["WebsiteFilter"]["Exceptions"].as_array().unwrap().contains(&json!("*://*.ifrn.edu.br/*")));
        assert!(!ff["WebsiteFilter"]["Exceptions"].to_string().contains("chrome://"));
        let excecoes = ff["WebsiteFilter"]["Exceptions"].as_array().unwrap();
        assert!(r.permitir.contains(&PASTA_PAGINA_DE_BLOQUEIO.into()));
        let chromium = r.chromium(false);
        let liberados_chromium = chromium["URLAllowlist"].as_array().unwrap();
        assert!(liberados_chromium.contains(&json!(PASTA_PAGINA_DE_BLOQUEIO)));
        #[cfg(windows)]
        assert!(liberados_chromium.contains(&json!("file:///C:/Program%2520Files/Atalaia/")));
        #[cfg(not(windows))]
        assert_eq!(liberados_chromium.iter().filter(|p| p.as_str().is_some_and(|p| p.starts_with("file:"))).count(), 1);
        assert!(excecoes.contains(&json!(format!("{PASTA_PAGINA_DE_BLOQUEIO}*"))));
        assert!(excecoes.contains(&json!("*://google.com/*")));
        assert!(!excecoes.contains(&json!("*://*.google.com/*")));
        // a página inicial do Firefox não abre conexões sozinha durante a prova
        #[cfg(target_os = "linux")]
        assert_eq!(ff["FirefoxHome"]["TopSites"], json!(false));
        #[cfg(target_os = "linux")]
        assert_eq!(ff["FirefoxHome"]["SponsoredTopSites"], json!(false));
        #[cfg(target_os = "linux")]
        assert_eq!(ff["NetworkPrediction"], json!(false));
    }

    #[test]
    fn lista_de_bloqueio_respeita_o_professor() {
        let r = Regras::da_politica(&politica(json!({
            "internet": "avisar", "dominios": {"ia": ["chatgpt.com"]}, "dominios_liberados": ["sider.ai"]}))).unwrap();
        assert!(r.bloquear.contains(&"chatgpt.com".to_string()));
        assert!(r.bloquear.contains(&"dns.google".to_string()));
        // complemento do agente liberado pelo professor fica de fora
        assert!(!r.bloquear.contains(&"sider.ai".to_string()));
        let c = r.chromium(true);
        assert_eq!(c["DnsOverHttpsMode"], "off");
        assert_eq!(c["HubsSidebarEnabled"], false);
        assert!(r.chromium(false).get("HubsSidebarEnabled").is_none());
    }
}

#[cfg(test)]
mod testes_recuperacao {
    use super::*;

    #[test]
    fn falha_preserva_diario_e_nova_tentativa_conclui() {
        let arquivo = std::env::temp_dir().join(format!("atalaia-restauracao-{}.json", std::process::id()));
        let original = br#"{"antes":[{"chave":"teste"}],"criadas":[]}"#;
        std::fs::write(&arquivo, original).unwrap();
        assert!(restaurar_anotacoes(&arquivo, |_| Err("acesso negado".into())).is_err());
        assert_eq!(std::fs::read(&arquivo).unwrap(), original);
        restaurar_anotacoes(&arquivo, |v| {
            assert_eq!(v["antes"][0]["chave"], "teste");
            Ok(())
        }).unwrap();
        assert!(!arquivo.exists());
        restaurar_anotacoes(&arquivo, |_| panic!("sem diário, nada a restaurar")).unwrap();
    }

    #[test]
    fn diario_corrompido_nao_e_descartado() {
        let arquivo = std::env::temp_dir().join(format!("atalaia-restauracao-corrompida-{}.json", std::process::id()));
        for bytes in [b"{".as_slice(), b"{}".as_slice()] {
            std::fs::write(&arquivo, bytes).unwrap();
            assert!(restaurar_anotacoes(&arquivo, |_| panic!("não aplicar formato inválido")).is_err());
            assert_eq!(std::fs::read(&arquivo).unwrap(), bytes);
        }
        std::fs::remove_file(arquivo).unwrap();
    }
}
