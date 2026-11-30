//! Avaliação de processos: comum a todos os sistemas.
//!
//! Quem descobre processos novos é a plataforma (ETW no Windows, `/proc` no Linux); aqui fica a
//! decisão: está na lista do professor? É o motor de um plugin de IA? É um navegador ou editor
//! portátil, rodando de um pendrive ou de uma pasta do usuário?

use super::{Contexto, Emissor};
use crate::politica::{self, Politica};
use crate::protocolo::{ALERTA, AVISO};
use serde_json::json;
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct InfoProcesso {
    pub pid: u32,
    pub pai: u32,
    pub nome: String,
    pub caminho: Option<String>,
    pub cmdline: Vec<String>,
    /// Nome original gravado no executável (recurso de versão do Windows).
    pub nome_original: Option<String>,
    /// Sessão de terminal do Windows (0 = serviços).
    pub sessao: u32,
    /// Roda como SYSTEM ou conta de serviço (o estudante não consegue abrir programas assim).
    pub de_sistema: bool,
    /// O executável está numa unidade removível (pendrive).
    pub removivel: bool,
    pub nome_do_pai: Option<String>,
    /// Conta dona do processo (só o nome, sem domínio).
    pub usuario: Option<String>,
}

/// De onde um navegador ou editor NÃO deveria estar rodando.
fn pasta_suspeita(caminho: &str) -> Option<&'static str> {
    let c = caminho.to_lowercase().replace('/', "\\");
    for (trecho, rotulo) in [("\\downloads\\", "da pasta Downloads"), ("\\desktop\\", "da Área de Trabalho"),
                             ("\\área de trabalho\\", "da Área de Trabalho"), ("\\documents\\", "da pasta Documentos"),
                             ("\\documentos\\", "da pasta Documentos"), ("\\appdata\\local\\temp\\", "de uma pasta temporária"),
                             ("\\temp\\", "de uma pasta temporária"), ("\\tmp\\", "de uma pasta temporária"),
                             ("\\onedrive\\", "do OneDrive"), ("\\public\\", "da pasta Pública"),
                             ("portable", "de uma instalação portátil"), ("portátil", "de uma instalação portátil")] {
        if c.contains(trecho) {
            return Some(rotulo);
        }
    }
    None
}

pub struct Avaliador {
    pub emissor: Emissor,
}

impl Avaliador {
    /// A supressão de eventos repetidos não libera uma segunda instância proibida.
    /// Respeita os interruptores, mas devolve a detecção mesmo quando o evento já foi emitido.
    fn registrar(&self, politica: &Politica, chave: &str, intervalo: Duration, tipo: &str,
                 gravidade: &str, descricao: &str, detalhes: serde_json::Value) -> bool {
        if !politica.permite(tipo, &detalhes) || !self.emissor.permite(tipo, &detalhes) { return false; }
        self.emissor.emitir_espacado(chave, intervalo, tipo, gravidade, descricao, detalhes);
        true
    }

    /// Decide o que registrar sobre um processo. `no_inicio` = já estava aberto quando a sessão
    /// começou (ou quando o agente voltou). Devolve se a política detectou algo proibido,
    /// independentemente de ter registrado outro evento igual há pouco.
    pub fn avaliar(&self, p: &InfoProcesso, politica: &Politica, contexto: &Contexto, no_inicio: bool) -> bool {
        let caminho = p.caminho.as_deref();
        let espaco = Duration::from_secs(3);
        let mut pegou = false;
        // Navegadores e editores abrem dezenas de processos-filhos com o mesmo nome (um por aba,
        // um por janela). Só o primeiro da família interessa; um novo, aberto por outro programa,
        // é uma abertura de verdade e volta a ser registrado.
        let filho_do_mesmo = !no_inicio && p.nome_do_pai.as_deref()
            .map_or(false, |pai| politica::normalizar_nome(pai) == politica::normalizar_nome(&p.nome));
        let original = p.nome_original.as_deref().filter(|o| {
            politica::normalizar_nome(o) != politica::normalizar_nome(&p.nome)
        });
        let renomeado = original.map(|o| format!(" (renomeado: o nome original do programa é {o})")).unwrap_or_default();
        let quando = if !no_inicio { "" } else if contexto.retomada { " (aberto quando o agente voltou)" } else { " (já estava aberto no início)" };

        // 1) Motor de plugin de IA: prova de que o plugin está ATIVO, não só instalado.
        if let Some(plugin) = politica::motor_de_plugin(&p.nome, caminho, p.nome_original.as_deref(), &p.cmdline)
            .filter(|plugin| politica.servico_ligado(plugin)) {
            let editor = p.nome_do_pai.as_deref().and_then(politica::ide_de)
                .or_else(|| p.nome_do_pai.as_deref().filter(|n| !n.is_empty()).map(|_| "outro programa"));
            let onde = match (editor, p.nome_do_pai.as_deref()) {
                (Some("outro programa"), Some(pai)) => format!(", aberto por {pai}"),
                (Some(ide), _) => format!(" no {ide}"),
                _ => String::new(),
            };
            pegou |= self.registrar(politica,
                &format!("plugin|{plugin}"), Duration::from_secs(20), "plugin_ia_ativo", ALERTA,
                &format!("Plugin de IA em uso{onde}: {plugin} (motor do plugin em execução: {}){renomeado}{quando}", p.nome),
                json!({"plugin": plugin, "programa": p.nome, "pid": p.pid, "caminho": caminho, "sinal": "processo",
                       "editor": editor, "nome_original": p.nome_original}));
        } else if filho_do_mesmo {
            return false;
        } else if let Some((categoria, padrao)) = politica.classificar_processo(&p.nome, caminho, p.nome_original.as_deref(), &p.cmdline) {
            // 2) Programa da lista do professor.
            let rotulo = politica::rotulo_categoria(&categoria);
            let script = if padrao.starts_with("cmd:") || politica::normalizar_nome(&p.nome) != padrao.trim_end_matches('*') {
                p.cmdline.iter().skip(1).find(|a| !a.starts_with('-')).map(|a| format!(" → {}", politica::normalizar_nome(a))).unwrap_or_default()
            } else {
                String::new()
            };
            let script = if original.is_some() || script.contains(&politica::normalizar_nome(&p.nome)) { String::new() } else { script };
            // O WSL aberto pelo próprio editor (integração do VS Code e afins) é o editor
            // conferindo o ambiente, várias vezes por minuto; não é o aluno abrindo uma máquina virtual.
            let pelo_editor = categoria == "vm" && politica::normalizar_nome(&p.nome).starts_with("wsl")
                && p.nome_do_pai.as_deref().and_then(politica::ide_de).is_some();
            let (gravidade, intervalo, descricao) = if pelo_editor {
                (AVISO, Duration::from_secs(600),
                 format!("Editor ({}) usou o WSL: {}{quando}", p.nome_do_pai.as_deref().unwrap_or("?"), p.nome))
            } else {
                let gravidade = if politica::categoria_critica(&categoria) { ALERTA } else { AVISO };
                (gravidade, Duration::from_secs(60), format!("Abriu {rotulo}: {}{script}{renomeado}{quando}", p.nome))
            };
            pegou |= self.registrar(politica,
                &format!("processo|{}|{categoria}", politica::normalizar_nome(&p.nome)), intervalo, "processo_bloqueado", gravidade,
                &descricao,
                json!({"programa": p.nome, "categoria": categoria, "padrao": padrao, "pid": p.pid, "caminho": caminho,
                       "nome_original": p.nome_original}));
        }

        // 2b) Modelo de linguagem carregado de um arquivo: não importa o nome do programa.
        if let Some(modelo) = p.cmdline.iter().find(|a| {
            let a = a.to_lowercase();
            a.ends_with(".gguf") || a.ends_with(".ggml") || a.ends_with(".safetensors")
        }) {
            let arquivo = politica::normalizar_nome(modelo);
            pegou |= self.registrar(politica,
                &format!("modelo|{}", politica::normalizar_nome(&p.nome)), Duration::from_secs(20), "ia_local", ALERTA,
                &format!("Programa carregando um modelo de IA local: {} (arquivo {arquivo}){quando}", p.nome),
                json!({"programa": p.nome, "pid": p.pid, "caminho": caminho, "modelo": arquivo}));
        }

        // 3) Programa portátil: do pendrive, ou navegador/editor fora do lugar de instalação.
        if let Some(caminho) = caminho {
            let navegador = politica::eh_navegador(&p.nome) || p.nome_original.as_deref().map_or(false, politica::eh_navegador);
            let ide = politica::ide_de(&p.nome).filter(|i| *i != "IDE em Java");
            if p.removivel {
                pegou |= self.registrar(politica,
                    &format!("removivel|{}", politica::normalizar_nome(&p.nome)), espaco, "programa_portatil", ALERTA,
                    &format!("Programa executado a partir de um pendrive: {} ({caminho}){quando}", p.nome),
                    json!({"programa": p.nome, "caminho": caminho, "origem": "removivel", "pid": p.pid}));
            } else if navegador || ide.is_some() {
                if let Some(de_onde) = pasta_suspeita(caminho) {
                    let que = if navegador { "Navegador".to_string() } else { format!("Editor ({})", ide.unwrap_or("?")) };
                    pegou |= self.registrar(politica,
                        &format!("portatil|{}", politica::normalizar_nome(&p.nome)), espaco, "programa_portatil", ALERTA,
                        &format!("{que} portátil executado {de_onde}: {} ({caminho}){quando}", p.nome),
                        json!({"programa": p.nome, "caminho": caminho, "origem": "perfil", "pid": p.pid}));
                }
            }
        }
        pegou
    }

    /// Pastas de extensões que um editor em execução usa fora do padrão (`--extensions-dir` ou
    /// instalação portátil com a pasta `data` ao lado do executável).
    pub fn pastas_de_extensoes(p: &InfoProcesso) -> Vec<std::path::PathBuf> {
        let mut saida = Vec::new();
        if politica::ide_de(&p.nome).is_none() {
            return saida;
        }
        let mut argumentos = p.cmdline.iter();
        while let Some(argumento) = argumentos.next() {
            if let Some(valor) = argumento.strip_prefix("--extensions-dir=") {
                saida.push(valor.trim_matches('"').into());
            } else if argumento == "--extensions-dir" {
                if let Some(valor) = argumentos.next() {
                    saida.push(valor.trim_matches('"').into());
                }
            } else if let Some(valor) = argumento.strip_prefix("--user-data-dir=") {
                saida.push(std::path::Path::new(valor.trim_matches('"')).join("extensions"));
            }
        }
        if let Some(pasta) = p.caminho.as_deref().and_then(|c| std::path::Path::new(c).parent()) {
            let portatil = pasta.join("data").join("extensions");
            if portatil.is_dir() {
                saida.push(portatil);
            }
        }
        saida
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use std::sync::{Arc, RwLock, atomic::{AtomicBool, AtomicU64}};

    #[test]
    fn duas_instancias_preexistentes_continuam_proibidas_com_um_so_evento() {
        let pasta = std::env::temp_dir().join(format!("atalaia-processos-{}", crate::protocolo::novo_id()));
        let fila = Arc::new(crate::fila::Fila::abrir(pasta.clone()));
        let politica = Arc::new(RwLock::new(Arc::new(Politica::do_painel(&json!({"encerrar_processos": true})))));
        let emissor = Emissor::novo(fila.clone(), "teste", Arc::new(AtomicU64::new(0))).com_politica(politica.clone());
        let contexto = Contexto { emissor: emissor.clone(), politica: politica.clone(),
            parar: Arc::new(AtomicBool::new(false)), retomada: false };
        let avaliador = Avaliador { emissor };
        for pid in [10, 11] {
            let processo = InfoProcesso { pid, nome: "ollama.exe".into(), ..Default::default() };
            assert!(avaliador.avaliar(&processo, &contexto.politica(), &contexto, true));
        }
        assert_eq!(fila.tamanho(), 1, "deduplicar o registro sem liberar a segunda instância");
        let permitido = InfoProcesso { nome: "notepad.exe".into(), ..Default::default() };
        assert!(!avaliador.avaliar(&permitido, &contexto.politica(), &contexto, true));

        *politica.write().unwrap() = Arc::new(Politica::do_painel(&json!({
            "encerrar_processos": true, "detectar_vm": false, "detectar_extensoes": false
        })));
        for nome in ["virtualbox.exe", "copilot-language-server.exe"] {
            let processo = InfoProcesso { nome: nome.into(), ..Default::default() };
            assert!(!avaliador.avaliar(&processo, &contexto.politica(), &contexto, true), "respeitar detecção desligada: {nome}");
        }
        assert_eq!(fila.tamanho(), 1);
        std::fs::remove_dir_all(pasta).unwrap();
    }

    #[test]
    fn pastas_suspeitas() {
        assert!(pasta_suspeita(r"C:\Users\aluno\Downloads\chrome-win\chrome.exe").is_some());
        assert!(pasta_suspeita(r"C:\Users\aluno\Desktop\VSCode-win32-x64\Code.exe").is_some());
        assert!(pasta_suspeita(r"D:\PortableApps\FirefoxPortable\App\Firefox64\firefox.exe").is_some());
        assert!(pasta_suspeita(r"C:\Program Files\Google\Chrome\Application\chrome.exe").is_none());
        assert!(pasta_suspeita(r"C:\Users\aluno\AppData\Local\Programs\Microsoft VS Code\Code.exe").is_none());
    }

    #[test]
    fn editor_com_pasta_de_extensoes_propria() {
        let p = InfoProcesso { nome: "Code.exe".into(),
            cmdline: vec!["Code.exe".into(), "--extensions-dir".into(), r"E:\ext".into(), r"--user-data-dir=E:\dados".into()],
            ..Default::default() };
        let pastas = Avaliador::pastas_de_extensoes(&p);
        assert_eq!(pastas[0], std::path::PathBuf::from(r"E:\ext"));
        assert_eq!(pastas.len(), 2);
        let outro = InfoProcesso { nome: "notepad.exe".into(), cmdline: vec!["--extensions-dir=x".into()], ..Default::default() };
        assert!(Avaliador::pastas_de_extensoes(&outro).is_empty());
    }
}
