//! Processos e rede no Windows, a partir dos eventos do sistema (ETW).
//!
//! Uma thread recebe os eventos e decide: processo novo → quem é e se está na lista; consulta de
//! nome → de que programa veio e se o domínio é bloqueado; conexão → para onde, e se o endereço é
//! de um serviço bloqueado mesmo sem consulta de nome visível (DNS cifrado, acesso pelo IP).
//!
//! Sem ETW (sessão recusada), cai para varredura: lista de processos e tabela de conexões a cada
//! segundo, e o cache de DNS do Windows.

use super::etw::{Evento, Sessao};
use super::util::{de_ponteiro, w};
use super::{ia_local, processo};
use crate::detectores::extensoes::{self, Origem};
use crate::detectores::processos::{Avaliador, InfoProcesso};
use crate::detectores::{Contexto, Detector, EmThread};
use crate::politica::{self, Internet, Politica, Veredito, DOMINIOS_DOH, IPS_DOH};
use crate::protocolo::{ALERTA, AVISO, INFO};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::PathBuf;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::NetworkManagement::Dns::{DnsFree, DnsQuery_W, DNS_RECORDW};

/// Redes de distribuição em que um mesmo endereço serve muitos sites: endereço igual não prova nada.
const REDES_COMPARTILHADAS: &[&str] = &["cloudfront.net", "akamaiedge.net", "akamai.net", "edgekey.net", "edgesuite.net",
                                        "fastly.net", "azureedge.net", "azurefd.net", "trafficmanager.net", "amazonaws.com",
                                        "googlehosted.com", "l.google.com", "vercel-dns.com", "netlify.app", "github.io"];

static DONOS: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Usuários que têm programas rodando (além dos que têm sessão aberta): os perfis deles são os
/// que o detector de extensões olha.
pub fn donos_de_processos() -> HashSet<String> {
    DONOS.lock().unwrap().clone().unwrap_or_default()
}

#[derive(Clone)]
struct Conhecido {
    nome: String,
    pai: u32,
    de_sistema: bool,
    caminho: String,
}

/// Endereço bloqueado conhecido: (domínio, categoria, rede compartilhada?).
type Enderecos = Arc<Mutex<HashMap<IpAddr, (String, String, bool)>>>;

/// Nomes que o próprio agente acabou de consultar para achar os endereços dos domínios
/// bloqueados. Quem aparece fazendo a consulta (no ETW e no cache de DNS) é o serviço de DNS do
/// Windows (svchost), não o agente: sem isto, cada avaliação começava com um alerta crítico para
/// cada domínio da lista. Só as consultas atribuídas ao serviço de DNS (ou sem processo) são
/// ignoradas; a de um programa do aluno ao mesmo nome continua valendo.
#[derive(Clone, Default)]
struct ConsultasProprias(Arc<Mutex<HashMap<String, Instant>>>);

impl ConsultasProprias {
    const JANELA: Duration = Duration::from_secs(60);

    fn anotar(&self, nome: &str) {
        self.0.lock().unwrap().insert(nome.trim_end_matches('.').to_lowercase(), Instant::now());
    }

    /// `nome` já normalizado (minúsculas, sem o ponto final).
    fn recente(&self, nome: &str) -> bool {
        let mut m = self.0.lock().unwrap();
        m.retain(|_, quando| quando.elapsed() < Self::JANELA);
        m.contains_key(nome)
    }
}

#[link(name = "dnsapi")]
extern "system" {
    fn DnsGetCacheDataTable(tabela: *mut *mut EntradaDeCache) -> i32;
}

#[repr(C)]
struct EntradaDeCache {
    proxima: *mut EntradaDeCache,
    nome: *const u16,
    tipo: u16,
    tamanho: u16,
    flags: u32,
}

/// Nomes presentes no cache de DNS do Windows (plano B, sem ETW).
fn nomes_no_cache() -> Vec<String> {
    let mut saida = Vec::new();
    unsafe {
        let mut atual: *mut EntradaDeCache = std::ptr::null_mut();
        if DnsGetCacheDataTable(&mut atual) == 0 {
            return saida;
        }
        let mut limite = 0;
        while !atual.is_null() && limite < 5000 {
            saida.push(de_ponteiro((*atual).nome));
            let proxima = (*atual).proxima;
            DnsFree(atual as *const _, 0);
            atual = proxima;
            limite += 1;
        }
    }
    saida
}

/// Resolve um nome pelo DNS do sistema: (endereços, passa por rede compartilhada?).
fn resolver(nome: &str) -> (Vec<IpAddr>, bool) {
    let mut enderecos = Vec::new();
    let mut compartilhada = false;
    for tipo in [1u16, 28u16] {
        unsafe {
            let mut registros: *mut DNS_RECORDW = std::ptr::null_mut();
            if DnsQuery_W(w(nome).as_ptr(), tipo, 0, std::ptr::null_mut(), &mut registros as *mut *mut DNS_RECORDW as *mut _, std::ptr::null_mut()) != 0 {
                continue;
            }
            let mut atual = registros;
            while !atual.is_null() {
                let r = &*atual;
                match r.wType {
                    1 => enderecos.push(IpAddr::V4(Ipv4Addr::from(r.Data.A.IpAddress.to_ne_bytes()))),
                    28 => enderecos.push(IpAddr::V6(Ipv6Addr::from(r.Data.AAAA.Ip6Address.IP6Byte))),
                    5 => {
                        let alvo = de_ponteiro(r.Data.CNAME.pNameHost).to_lowercase();
                        if politica::dominio_em(&alvo, REDES_COMPARTILHADAS.iter().copied()).is_some() {
                            compartilhada = true;
                        }
                    }
                    _ => {}
                }
                atual = r.pNext;
            }
            DnsFree(registros as *const _, 1);
        }
    }
    (enderecos, compartilhada)
}

/// Descobre, em segundo plano, os endereços dos domínios bloqueados (para reconhecer acesso pelo
/// IP ou com DNS cifrado). Refaz a cada 10 minutos, porque os endereços mudam.
fn manter_enderecos(contexto: Contexto, enderecos: Enderecos, proprias: ConsultasProprias) {
    loop {
        let dominios = contexto.politica().dominios_bloqueados();
        let fila = Arc::new(Mutex::new(dominios));
        let trabalhadores: Vec<_> = (0..6).map(|_| {
            let (fila, enderecos, contexto, proprias) = (fila.clone(), enderecos.clone(), contexto.clone(), proprias.clone());
            std::thread::spawn(move || loop {
                let Some((dominio, categoria)) = fila.lock().unwrap().pop() else { break };
                if contexto.parando() {
                    break;
                }
                proprias.anotar(&dominio);
                let (ips, compartilhada) = resolver(&dominio);
                let mut mapa = enderecos.lock().unwrap();
                for ip in ips {
                    if politica::ip_publico(&ip) {
                        mapa.insert(ip, (dominio.clone(), categoria.clone(), compartilhada));
                    }
                }
            })
        }).collect();
        for t in trabalhadores {
            let _ = t.join();
        }
        if !contexto.dormir(Duration::from_secs(600)) {
            break;
        }
    }
}

struct Monitor {
    contexto: Contexto,
    avaliador: Avaliador,
    conhecidos: HashMap<u32, Conhecido>,
    nome_do_ip: HashMap<IpAddr, String>,
    bloqueados: Enderecos,
    proprias: ConsultasProprias,
    eu: u32,
}

impl Monitor {
    fn conhecer(&mut self, pid: u32) -> Option<Conhecido> {
        if let Some(c) = self.conhecidos.get(&pid) {
            return Some(c.clone());
        }
        let info = processo::info(pid, None, 0)?;
        let c = Conhecido { nome: info.nome, pai: info.pai, de_sistema: info.de_sistema, caminho: info.caminho.unwrap_or_default() };
        self.conhecidos.insert(pid, c.clone());
        Some(c)
    }

    /// Componente do Windows que busca conteúdo sozinho (widgets, pesquisa, menu Iniciar): nome
    /// da lista e executável numa pasta que o aluno não grava. O WebView2 só conta quando quem o
    /// abriu é um desses componentes; o de outros programas é tráfego como qualquer outro.
    fn componente_do_windows(&mut self, pid: u32) -> bool {
        let Some(c) = self.conhecer(pid) else { return false };
        if c.nome.eq_ignore_ascii_case("msedgewebview2.exe") {
            let mut pai = c.pai;
            for _ in 0..3 {
                let Some(p) = self.conhecer(pai) else { return false };
                if !p.nome.eq_ignore_ascii_case("msedgewebview2.exe") {
                    return componente_do_windows(&p.nome, &p.caminho);
                }
                if p.pai == 0 || p.pai == pai {
                    return false;
                }
                pai = p.pai;
            }
            return false;
        }
        componente_do_windows(&c.nome, &c.caminho)
    }

    /// A IDE em nome da qual este processo trabalha (ele mesmo ou um ancestral), se houver.
    fn ide_de(&mut self, pid: u32) -> Option<&'static str> {
        let mut atual = pid;
        for _ in 0..6 {
            let c = self.conhecer(atual)?;
            if let Some(ide) = politica::ide_de(&c.nome).filter(|i| *i != "IDE em Java") {
                return Some(ide);
            }
            if c.pai == 0 || c.pai == atual {
                break;
            }
            atual = c.pai;
        }
        None
    }

    fn processo_novo(&mut self, pid: u32, pai: u32, imagem: &str, no_inicio: bool) -> bool {
        let Some(mut p) = processo::info(pid, if imagem.is_empty() { None } else { Some(imagem) }, pai) else { return true };
        p.nome_do_pai = self.conhecer(p.pai).map(|c| c.nome);
        self.conhecidos.insert(pid, Conhecido { nome: p.nome.clone(), pai: p.pai, de_sistema: p.de_sistema,
                                                caminho: p.caminho.clone().unwrap_or_default() });
        if let Some(usuario) = p.usuario.as_ref().filter(|_| !p.de_sistema) {
            DONOS.lock().unwrap().get_or_insert_with(HashSet::new).insert(usuario.to_lowercase());
        }
        let politica = self.contexto.politica();
        let pegou = self.avaliador.avaliar(&p, &politica, &self.contexto, no_inicio);
        self.pastas_do_programa(&p);
        if pegou && politica.encerrar_processos && !p.de_sistema && processo::encerrar(pid) {
            self.contexto.emissor.emitir("processo_encerrado", INFO,
                &format!("Programa não autorizado encerrado pelo agente: {}", p.nome), json!({"programa": p.nome, "pid": pid, "motivo": "politica"}));
        }
        // No instante da criação a linha de comando ainda pode não estar disponível.
        !p.cmdline.is_empty() || p.caminho.is_none()
    }

    fn pastas_do_programa(&self, p: &InfoProcesso) {
        for pasta in Avaliador::pastas_de_extensoes(p) {
            extensoes::registrar_pasta(pasta, Origem::Editor);
        }
        if politica::eh_navegador(&p.nome) {
            for argumento in &p.cmdline {
                if let Some(pasta) = argumento.strip_prefix("--user-data-dir=") {
                    extensoes::registrar_pasta(PathBuf::from(pasta.trim_matches('"')), Origem::Navegador);
                } else if let Some(pastas) = argumento.strip_prefix("--load-extension=") {
                    for pasta in pastas.split(',') {
                        extensoes::registrar_pasta(PathBuf::from(pasta.trim_matches('"')), Origem::ExtensaoSolta);
                    }
                }
            }
        }
    }

    fn consulta(&mut self, pid: u32, nome: &str) {
        if pid == self.eu || nome.is_empty() {
            return;
        }
        let nome = nome.trim_end_matches('.').to_lowercase();
        let quem = if pid == 0 { None } else { self.conhecer(pid) };
        // As consultas do próprio agente aparecem como do serviço de DNS (svchost) ou, vindas do
        // cache, sem processo. Uma consulta de outro programa (Code.exe, chrome.exe) ao mesmo
        // nome continua valendo, mesmo dentro da janela.
        let pelo_servico_de_dns = quem.as_ref().is_none_or(|c| c.nome.eq_ignore_ascii_case("svchost.exe"));
        if pelo_servico_de_dns && self.proprias.recente(&nome) {
            return;
        }
        let politica = self.contexto.politica();
        let programa = quem.as_ref().map(|c| c.nome.clone()).unwrap_or_else(|| "programa não identificado".into());
        let e = self.contexto.emissor.clone();
        if politica::dominio_em(&nome, DOMINIOS_DOH.iter().copied()).is_some()
            && politica::dominio_em(&nome, politica.liberados.iter().map(String::as_str)).is_none() {
            e.emitir_espacado(&format!("doh|{programa}"), Duration::from_secs(300), "dns_cifrado", AVISO,
                &format!("{programa} procurou um serviço de DNS cifrado ({nome}): os nomes dos sites podem ficar ocultos"),
                json!({"dominio": nome, "programa": programa, "pid": pid}));
            return;
        }
        match politica.classificar_dominio(&nome) {
            Veredito::Bloqueado(categoria) => self.site_bloqueado(&politica, pid, &programa, &nome, &categoria, "dns"),
            veredito => {
                let (de_sistema, navegador) = quem.as_ref().map_or((false, false), |c| (c.de_sistema, politica::eh_navegador(&c.nome)));
                self.fora_das_listas(&politica, &veredito, de_sistema, navegador, pid, &programa, &nome);
            }
        }
    }

    /// Site que não está em lista de bloqueio: segue a regra `internet` da avaliação. No modo
    /// "somente sites permitidos", tudo o que o professor não liberou é suspeito.
    fn fora_das_listas(&mut self, politica: &Politica, veredito: &Veredito, de_sistema: bool, navegador: bool,
                       pid: u32, programa: &str, nome: &str) {
        if self.componente_do_windows(pid) {
            return;
        }
        let Some(alerta) = politica.suspeita_de_acesso(veredito, de_sistema, navegador) else { return };
        // O editor busca atualização, extensões e telemetria sozinho; o plugin de IA tem regra própria.
        let editor = !navegador && self.ide_de(pid).is_some();
        let mut gravidade = if alerta && !editor { ALERTA } else { AVISO };
        let raiz = raiz_do_dominio(nome);
        let e = self.contexto.emissor.clone();
        if politica.somente_permitidos() {
            if navegador {
                fechar_aba_se_preciso(politica, programa, pid, nome);
                // A consulta sozinha é prova fraca: anúncios, contadores e recursos que a página
                // permitida carrega também consultam nomes. Quem acusa é a aba fechada.
                if politica.fechar_abas {
                    gravidade = INFO;
                }
            }
            let texto = if *veredito == Veredito::Portal {
                format!("Site fora da lista de permitidos: {nome} (buscador ou portal, pelo {programa})")
            } else {
                format!("Site fora da lista de permitidos: {nome} (pelo {programa})")
            };
            e.emitir_espacado(&format!("permitidos|{programa}|{raiz}"), Duration::from_secs(600), "site_nao_permitido",
                gravidade, &texto, json!({"dominio": nome, "programa": programa, "pid": pid, "portal": *veredito == Veredito::Portal}));
        } else {
            e.emitir_espacado(&format!("internet|{programa}|{raiz}"), Duration::from_secs(600), "internet", gravidade,
                &format!("Acessou a internet: {nome} (pelo {programa})"), json!({"dominio": nome, "programa": programa, "pid": pid}));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn site_bloqueado(&mut self, _politica: &Politica, pid: u32, programa: &str, dominio: &str, categoria: &str, via: &str) {
        let e = self.contexto.emissor.clone();
        let rotulo = politica::rotulo_dominio(categoria);
        let raiz = raiz_do_dominio(dominio);
        let como = match via {
            "ip" => " (reconhecido pelo endereço, sem consulta de nome visível)",
            "ip-compartilhado" => " (endereço coincide; pode ser outro site da mesma rede de distribuição)",
            _ => "",
        };
        // Vindo de uma IDE, um serviço de IA é o plugin trabalhando.
        if categoria == "ia" {
            if let Some(ide) = self.ide_de(pid) {
                e.emitir_espacado(&format!("plugin-rede|{ide}|{raiz}"), Duration::from_secs(60), "plugin_ia_ativo", ALERTA,
                    &format!("Plugin de IA em uso no {ide}: o editor falou com {dominio}{como}"),
                    json!({"editor": ide, "dominio": dominio, "programa": programa, "pid": pid, "sinal": "rede", "via": via}));
                return;
            }
        }
        // Serviço do Windows (o antivírus confere a lista de sites, por exemplo) não é o estudante.
        let de_sistema = self.conhecer(pid).is_some_and(|c| c.de_sistema)
            || PROGRAMAS_DE_SEGURANCA.iter().any(|p| p.eq_ignore_ascii_case(programa));
        if de_sistema && !politica::eh_navegador(programa) {
            return;
        }
        // Navegador consultando um nome é prova fraca: ele mesmo pré-carrega e fala com os seus
        // serviços (o assistente embutido, sugestões). Quem confirma é a aba: achada, ela é fechada
        // e vira "Aba de X fechada" (alerta); o título da janela em foco também acusa.
        if via == "dns" && politica::eh_navegador(programa) {
            if _politica.fechar_abas {
                fechar_aba_se_preciso(_politica, programa, pid, dominio);
                e.emitir_espacado(&format!("site|{programa}|{raiz}|consulta"), Duration::from_secs(300), "site_consultado", INFO,
                    &format!("{programa} procurou {rotulo}: {dominio} (a aba é conferida)"),
                    json!({"dominio": dominio, "categoria": categoria, "programa": programa, "pid": pid, "via": via}));
                return;
            }
            e.emitir_espacado(&format!("site|{programa}|{raiz}|{AVISO}"), Duration::from_secs(30), "site_bloqueado", AVISO,
                &format!("Acessou {rotulo}: {dominio} (pelo {programa}; pode ser o próprio navegador)"),
                json!({"dominio": dominio, "categoria": categoria, "programa": programa, "pid": pid, "via": via}));
            return;
        }
        let gravidade = if via == "ip-compartilhado" { AVISO } else { ALERTA };
        if via != "ip-compartilhado" {
            fechar_aba_se_preciso(_politica, programa, pid, dominio);
        }
        e.emitir_espacado(&format!("site|{programa}|{raiz}|{}", gravidade), Duration::from_secs(30), "site_bloqueado", gravidade,
            &format!("Acessou {rotulo}: {dominio} (pelo {programa}){como}"),
            json!({"dominio": dominio, "categoria": categoria, "programa": programa, "pid": pid, "via": via}));
    }

    fn conexao(&mut self, pid: u32, ip: IpAddr, porta: u16, udp: bool) {
        if pid == self.eu || pid <= 4 || !politica::ip_publico(&ip) {
            return;
        }
        let politica = self.contexto.politica();
        let Some(quem) = self.conhecer(pid) else { return };
        let e = self.contexto.emissor.clone();
        let texto_ip = ip.to_string();
        if IPS_DOH.contains(&texto_ip.as_str()) && matches!(porta, 443 | 853) {
            e.emitir_espacado(&format!("doh|{}", quem.nome), Duration::from_secs(300), "dns_cifrado", AVISO,
                &format!("{} usa DNS cifrado ({texto_ip}): os nomes dos sites ficam ocultos; o agente passa a reconhecer os serviços pelo endereço", quem.nome),
                json!({"ip": texto_ip, "programa": quem.nome, "pid": pid}));
            return;
        }
        if let Some(nome) = self.nome_do_ip.get(&ip).cloned() {
            // O nome é conhecido (alguém perguntou ao DNS do Windows). Se a consulta foi de outro
            // processo, ainda vale conferir a quem pertence esta conexão.
            match politica.classificar_dominio(&nome) {
                Veredito::Bloqueado(categoria) => self.site_bloqueado(&politica, pid, &quem.nome, &nome, &categoria, "dns"),
                // Com lista de permitidos, a conexão também é conferida: a consulta de nome pode ter
                // sido feita por outro processo (ou ter ficado no cache) e não chegou a este.
                veredito if politica.somente_permitidos() => {
                    let navegador = politica::eh_navegador(&quem.nome);
                    self.fora_das_listas(&politica, &veredito, quem.de_sistema, navegador, pid, &quem.nome, &nome);
                }
                _ => {}
            }
            return;
        }
        let bloqueado = self.bloqueados.lock().unwrap().get(&ip).cloned();
        if let Some((dominio, categoria, compartilhada)) = bloqueado {
            if politica::dominio_em(&dominio, politica.liberados.iter().map(String::as_str)).is_none() {
                self.site_bloqueado(&politica, pid, &quem.nome, &dominio, &categoria, if compartilhada { "ip-compartilhado" } else { "ip" });
            }
            return;
        }
        if quem.de_sistema || self.componente_do_windows(pid) || !matches!(porta, 80 | 443 | 8080 | 8443) {
            return;
        }
        let (gravidade, verbo) = match politica.internet {
            Internet::Alertar => (ALERTA, "Acessou a internet"),
            Internet::Permitidos => (ALERTA, "Acessou endereço fora da lista de permitidos"),
            Internet::Avisar => (AVISO, "Acessou a internet"),
            Internet::Ignorar => return,
        };
        // O navegador reaproveita conexões e nomes que já conhecia antes de o monitoramento
        // começar (aberto antes da avaliação): sem o nome, é só um aviso. Os sites que ele abre
        // depois passam pela consulta de nome e pelo título da aba.
        let navegador = politica::eh_navegador(&quem.nome);
        let editor = !navegador && self.ide_de(pid).is_some();
        let gravidade = if (navegador || editor) && gravidade == ALERTA { AVISO } else { gravidade };
        // Com o fechamento de abas, quem decide é a barra de endereço: o navegador fala sem parar
        // com CDNs e serviços próprios por endereço, e isso sozinho não diz que site está aberto.
        let gravidade = if navegador && politica.fechar_abas { INFO } else { gravidade };
        let ressalva = if navegador { "; pode ser uma conexão aberta antes do monitoramento" } else { "" };
        e.emitir_espacado(&format!("internet-ip|{}", quem.nome), Duration::from_secs(120), "internet", gravidade,
            &format!("{verbo} sem consulta de nome visível: {texto_ip}:{porta}{} (pelo {}{ressalva})", if udp { " por UDP" } else { "" }, quem.nome),
            json!({"ip": texto_ip, "porta": porta, "programa": quem.nome, "pid": pid, "udp": udp}));
    }
}

/// "api.chat.exemplo.com.br" -> "exemplo.com.br" (aproximação: dois ou três últimos rótulos).
fn raiz_do_dominio(dominio: &str) -> String {
    let partes: Vec<&str> = dominio.split('.').collect();
    let n = partes.len();
    let composto = n >= 3 && partes[n - 1].len() == 2 && matches!(partes[n - 2], "com" | "edu" | "gov" | "org" | "net" | "co");
    partes[n.saturating_sub(if composto { 3 } else { 2 })..].join(".")
}

/// Plano B, sem ETW: varre processos, conexões e o cache de DNS e fabrica os mesmos eventos.
fn varredura(contexto: Contexto, saida: Sender<Evento>) {
    let mut pids: HashSet<u32> = processo::retrato().into_iter().map(|(pid, _, _)| pid).collect();
    let mut conexoes = ia_local::conexoes();
    let mut nomes: HashSet<String> = nomes_no_cache().into_iter().collect();
    let mut volta = 0u32;
    while contexto.dormir(Duration::from_millis(1000)) {
        volta += 1;
        let retrato = processo::retrato();
        let atuais: HashSet<u32> = retrato.iter().map(|(pid, _, _)| *pid).collect();
        for (pid, pai, nome) in retrato {
            if !pids.contains(&pid) {
                let _ = saida.send(Evento::ProcessoIniciou { pid, pai, imagem: nome });
            }
        }
        for pid in pids.difference(&atuais) {
            let _ = saida.send(Evento::ProcessoTerminou { pid: *pid });
        }
        pids = atuais;
        let agora = ia_local::conexoes();
        for (pid, ip, porta) in agora.difference(&conexoes) {
            let _ = saida.send(Evento::Conexao { pid: *pid, ip: *ip, porta: *porta, udp: false });
        }
        conexoes = agora;
        if volta % 2 == 0 {
            let agora: HashSet<String> = nomes_no_cache().into_iter().collect();
            for nome in agora.difference(&nomes) {
                let _ = saida.send(Evento::Consulta { pid: 0, nome: nome.clone() });
            }
            nomes = agora;
        }
    }
}

pub fn detector() -> Box<dyn Detector> {
    EmThread::novo("processos e rede", |contexto: Contexto| {
        let (saida, entrada) = channel::<Evento>();
        let mut sessao = None;
        let mut reserva = None;
        match Sessao::iniciar(saida.clone()) {
            Ok(s) => sessao = Some(s),
            Err(erro) => {
                contexto.emissor.emitir("detector_indisponivel", AVISO,
                    &format!("Eventos do Windows (ETW) indisponíveis: {erro}. O agente passou a varrer processos e conexões a cada segundo"),
                    json!({"detector": "etw", "erro": erro}));
                let (c, s) = (contexto.clone(), saida.clone());
                reserva = std::thread::Builder::new().name("varredura".into()).spawn(move || varredura(c, s)).ok();
            }
        }
        let bloqueados: Enderecos = Arc::new(Mutex::new(HashMap::new()));
        let proprias = ConsultasProprias::default();
        let resolvedor = {
            let (c, b, p) = (contexto.clone(), bloqueados.clone(), proprias.clone());
            std::thread::Builder::new().name("enderecos".into()).spawn(move || manter_enderecos(c, b, p)).ok()
        };
        let mut m = Monitor { avaliador: Avaliador { emissor: contexto.emissor.clone() }, contexto: contexto.clone(),
                              conhecidos: HashMap::new(), nome_do_ip: HashMap::new(), bloqueados, proprias, eu: std::process::id() };

        // Retrato inicial: o que já estava aberto quando a avaliação começou.
        let retrato = processo::retrato();
        for (pid, pai, nome) in &retrato {
            m.conhecidos.insert(*pid, Conhecido { nome: nome.clone(), pai: *pai, de_sistema: false, caminho: String::new() });
        }
        for (pid, pai, nome) in &retrato {
            if *pid != m.eu {
                m.processo_novo(*pid, *pai, nome, true);
            }
        }

        let mut pendentes: Vec<(u32, u32, String, u8, Instant)> = Vec::new();
        let mut mortos: Vec<(u32, Instant)> = Vec::new();
        while !contexto.parando() {
            match entrada.recv_timeout(Duration::from_millis(100)) {
                Ok(Evento::ProcessoIniciou { pid, pai, imagem }) => {
                    if !m.processo_novo(pid, pai, &imagem, false) {
                        pendentes.push((pid, pai, imagem, 0, Instant::now()));
                    }
                }
                Ok(Evento::ProcessoTerminou { pid }) => mortos.push((pid, Instant::now())),
                Ok(Evento::Consulta { pid, nome }) => m.consulta(pid, &nome),
                Ok(Evento::Resposta { nome, enderecos }) => {
                    if m.nome_do_ip.len() > 20_000 {
                        m.nome_do_ip.clear();
                    }
                    for ip in enderecos {
                        m.nome_do_ip.insert(ip, nome.to_lowercase());
                    }
                }
                Ok(Evento::Conexao { pid, ip, porta, udp }) => m.conexao(pid, ip, porta, udp),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            // Segunda olhada nos processos cuja linha de comando ainda não existia.
            if !pendentes.is_empty() {
                let mut restantes = Vec::new();
                for (pid, pai, imagem, tentativas, desde) in pendentes.drain(..) {
                    if desde.elapsed() < Duration::from_millis(150) {
                        restantes.push((pid, pai, imagem, tentativas, desde));
                    } else if !m.processo_novo(pid, pai, &imagem, false) && tentativas < 4 {
                        restantes.push((pid, pai, imagem, tentativas + 1, Instant::now()));
                    }
                }
                pendentes = restantes;
            }
            // O pid de um processo morto ainda aparece em eventos de rede atrasados: espera 10 s.
            mortos.retain(|(pid, quando)| {
                if quando.elapsed() > Duration::from_secs(10) {
                    m.conhecidos.remove(pid);
                    false
                } else {
                    true
                }
            });
        }
        if let Some(s) = sessao {
            s.parar();
        }
        for t in [reserva, resolvedor].into_iter().flatten() {
            let _ = t.join();
        }
        *DONOS.lock().unwrap() = None;
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn raiz() {
        assert_eq!(raiz_do_dominio("api.chat.openai.com"), "openai.com");
        assert_eq!(raiz_do_dominio("suap.ifrn.edu.br"), "ifrn.edu.br");
        assert_eq!(raiz_do_dominio("localhost"), "localhost");
    }

    #[test]
    fn consultas_do_proprio_agente_nao_viram_alerta() {
        let p = ConsultasProprias::default();
        p.anotar("ChatGPT.com.");
        assert!(p.recente("chatgpt.com"));
        assert!(!p.recente("gemini.google.com"));
        p.0.lock().unwrap().insert("poe.com".into(), Instant::now() - ConsultasProprias::JANELA - Duration::from_secs(1));
        assert!(!p.recente("poe.com"), "passada a janela, a consulta volta a contar");
    }
}

/// Antivírus do Windows: conferem nomes de sites por conta própria e podem rodar protegidos (o
/// dono do processo nem sempre é legível).
const PROGRAMAS_DE_SEGURANCA: &[&str] = &["MsMpEng.exe", "NisSrv.exe", "MpDefenderCoreService.exe", "MsSense.exe", "SecurityHealthService.exe"];

/// Partes da área de trabalho do Windows que buscam conteúdo sozinhas (notícias dos widgets,
/// sugestões do menu Iniciar e da pesquisa). Rodam na conta do aluno, mas não são ele navegando.
const COMPONENTES_DO_WINDOWS: &[&str] = &["Widgets.exe", "WidgetService.exe", "SearchHost.exe", "SearchApp.exe",
    "StartMenuExperienceHost.exe", "ShellExperienceHost.exe", "TextInputHost.exe", "PhoneExperienceHost.exe",
    "backgroundTaskHost.exe", "RuntimeBroker.exe", "smartscreen.exe", "explorer.exe", "OneDrive.exe",
    "CrossDeviceResume.exe", "LockApp.exe", "SystemSettings.exe"];

/// Nome da lista e executável dentro do Windows ou dos apps do sistema (pastas só do administrador):
/// um navegador copiado com o nome `SearchApp.exe` noutra pasta não passa.
fn componente_do_windows(programa: &str, caminho: &str) -> bool {
    let caminho = caminho.to_lowercase().replace('/', "\\");
    let raiz = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into()).to_lowercase();
    let protegido = caminho.starts_with(&format!("{raiz}\\"))
        || caminho.contains(":\\program files\\windowsapps\\");
    protegido && COMPONENTES_DO_WINDOWS.iter().any(|p| p.eq_ignore_ascii_case(programa))
}

/// Com `fechar_abas`, a aba do navegador que abriu o site é fechada na sessão do aluno (o app
/// confere o domínio na barra de endereço; consulta de fundo do navegador não fecha nada).
fn fechar_aba_se_preciso(politica: &Politica, programa: &str, pid: u32, dominio: &str) {
    if politica.fechar_abas && politica::eh_navegador(programa) {
        super::auxiliar::fechar_site(dominio, programa, pid);
    }
}
