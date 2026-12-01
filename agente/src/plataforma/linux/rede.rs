//! Sites no Linux: as consultas de nome (DNS) e o nome do site no começo de cada conexão HTTPS
//! (SNI do TLS), por processo. É o par do monitor do Windows (ETW `DNS-Client` e
//! `Kernel-Network`), que o Linux não tem.
//!
//! Custo: um filtro BPF clássico, preso ao socket de captura, roda dentro do kernel e só deixa
//! subir os pacotes que SAEM da máquina e são (a) consulta DNS ou (b) o primeiro pacote de um
//! aperto de mão TLS. Downloads, vídeo, o resto do tráfego: o kernel descarta sem copiar. O agente
//! fica parado até chegar um desses, e só então descobre o dono pela porta (`/proc/net`).
//!
//! Do pacote, lê-se só o nome do domínio (item 11.1 b do edital): nem conteúdo, nem endereço de
//! página. Precisa de root (captura de pacotes); sem ele, o detector avisa que está indisponível.

use super::ler_processo;
use crate::detectores::{Contexto, Detector, EmThread};
use crate::politica::{self, Veredito, DOMINIOS_DOH};
use crate::protocolo::{ALERTA, AVISO, INFO};
use serde_json::json;
use std::collections::HashMap;
use std::fs;
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ filtro BPF

const LD: u16 = 0x00;
const LDX: u16 = 0x01;
const ALU: u16 = 0x04;
const JMP: u16 = 0x05;
const RET: u16 = 0x06;
const MISC: u16 = 0x07;
const H: u16 = 0x08;
const B: u16 = 0x10;
const ABS: u16 = 0x20;
const IND: u16 = 0x40;
const MSH: u16 = 0xa0;
const JEQ: u16 = 0x10;
const AND: u16 = 0x50;
const RSH: u16 = 0x70;
const ADD_X: u16 = 0x00 | 0x08;
const TAX: u16 = 0x00;
const AUXILIAR: u32 = 0xffff_f000;                    // SKF_AD_OFF
const AD_PROTOCOLO: u32 = AUXILIAR;                    // + SKF_AD_PROTOCOL
const AD_TIPO: u32 = AUXILIAR + 4;                     // + SKF_AD_PKTTYPE
const SAINDO: u32 = 4;                                 // PACKET_OUTGOING

/// Instrução com destino de salto por rótulo (resolvido em [`montar`]).
enum Passo {
    Op(u16, u32),
    Salto(u32, &'static str, &'static str),
    Rotulo(&'static str),
}

fn montar(passos: &[Passo]) -> Vec<libc::sock_filter> {
    let mut posicoes = HashMap::new();
    let mut n = 0usize;
    for passo in passos {
        match passo {
            Passo::Rotulo(r) => {
                posicoes.insert(*r, n);
            }
            _ => n += 1,
        }
    }
    let mut saida = Vec::new();
    for passo in passos {
        let i = saida.len();
        match passo {
            Passo::Rotulo(_) => {}
            Passo::Op(codigo, k) => saida.push(libc::sock_filter { code: *codigo, jt: 0, jf: 0, k: *k }),
            Passo::Salto(k, sim, nao) => {
                let alvo = |r: &str| (posicoes[r] - i - 1) as u8;
                saida.push(libc::sock_filter { code: JMP | JEQ, jt: alvo(sim), jf: alvo(nao), k: *k });
            }
        }
    }
    saida
}

/// Só sobe: pacote saindo, IPv4 ou IPv6, e (UDP para a porta 53) ou (TCP para a 443 cujo
/// primeiro byte de dados é 0x16, o começo de um aperto de mão TLS). Pacote TCP sem dados (os
/// ACKs) não tem o byte e cai fora sozinho.
fn filtro() -> Vec<libc::sock_filter> {
    use Passo::*;
    montar(&[
        Op(LD | H | ABS, AD_TIPO), Salto(SAINDO, "proto", "fora"),
        Rotulo("proto"),
        Op(LD | H | ABS, AD_PROTOCOLO), Salto(0x0800, "v4", "v6?"),
        Rotulo("v6?"), Salto(0x86dd, "v6", "fora"),
        // IPv4
        Rotulo("v4"), Op(LD | B | ABS, 9), Salto(17, "udp4", "tcp4?"),
        Rotulo("tcp4?"), Salto(6, "tcp4", "fora"),
        Rotulo("udp4"), Op(LDX | B | MSH, 0), Op(LD | H | IND, 2), Salto(53, "dentro", "fora"),
        Rotulo("tcp4"), Op(LDX | B | MSH, 0), Op(LD | H | IND, 2), Salto(443, "tcp4dados", "fora"),
        Rotulo("tcp4dados"), Op(LD | B | IND, 12), Op(ALU | AND, 0xf0), Op(ALU | RSH, 2), Op(ALU | ADD_X, 0), Op(MISC | TAX, 0),
        Op(LD | B | IND, 0), Salto(0x16, "dentro", "fora"),
        // IPv6 (sem cabeçalhos de extensão, o caso comum)
        Rotulo("v6"), Op(LD | B | ABS, 6), Salto(17, "udp6", "tcp6?"),
        Rotulo("tcp6?"), Salto(6, "tcp6", "fora"),
        Rotulo("udp6"), Op(LD | H | ABS, 42), Salto(53, "dentro", "fora"),
        Rotulo("tcp6"), Op(LD | H | ABS, 42), Salto(443, "tcp6dados", "fora"),
        Rotulo("tcp6dados"), Op(LD | B | ABS, 52), Op(ALU | AND, 0xf0), Op(ALU | RSH, 2), Op(MISC | TAX, 0),
        Op(LD | B | IND, 40), Salto(0x16, "dentro", "fora"),
        Rotulo("dentro"), Op(RET, 2048),
        Rotulo("fora"), Op(RET, 0),
    ])
}

// ------------------------------------------------------------------ leitura dos pacotes

#[derive(Debug, PartialEq)]
pub struct Visto {
    pub dominio: String,
    /// "dns" ou "tls"
    pub via: &'static str,
    pub tcp: bool,
    pub v6: bool,
    pub porta_local: u16,
    /// Consulta ao resolvedor da própria máquina (o systemd-resolved em 127.0.0.53).
    pub para_a_maquina: bool,
}

/// Pacote a partir do cabeçalho IP (o socket é "cozido": sem a camada de enlace).
pub fn ler_pacote(dados: &[u8]) -> Option<Visto> {
    let versao = dados.first()? >> 4;
    let (protocolo, carga, v6, para_a_maquina) = match versao {
        4 => {
            let ihl = ((dados[0] & 0x0f) as usize) * 4;
            (*dados.get(9)?, dados.get(ihl..)?, false, *dados.get(16)? == 127)
        }
        6 => (*dados.get(6)?, dados.get(40..)?, true, dados.get(24..40)? == std::net::Ipv6Addr::LOCALHOST.octets()),
        _ => return None,
    };
    let porta = |i: usize| carga.get(i..i + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    match protocolo {
        17 if porta(2)? == 53 => Some(Visto { dominio: nome_consultado(carga.get(8..)?)?, via: "dns", tcp: false, v6, porta_local: porta(0)?, para_a_maquina }),
        6 if porta(2)? == 443 => {
            let deslocamento = ((*carga.get(12)? >> 4) as usize) * 4;
            Some(Visto { dominio: sni(carga.get(deslocamento..)?)?, via: "tls", tcp: true, v6, porta_local: porta(0)?, para_a_maquina })
        }
        _ => None,
    }
}

/// O nome da primeira pergunta de uma consulta DNS (só perguntas: resposta não interessa).
pub fn nome_consultado(dns: &[u8]) -> Option<String> {
    if dns.len() < 12 || dns[2] & 0x80 != 0 || u16::from_be_bytes([dns[4], dns[5]]) == 0 {
        return None;
    }
    let mut partes = Vec::new();
    let mut i = 12;
    loop {
        let tamanho = *dns.get(i)? as usize;
        if tamanho == 0 {
            break;
        }
        if tamanho > 63 || partes.len() > 40 {
            return None;
        }
        let rotulo = dns.get(i + 1..i + 1 + tamanho)?;
        partes.push(String::from_utf8_lossy(rotulo).to_lowercase());
        i += 1 + tamanho;
    }
    let nome = partes.join(".");
    parece_dominio(&nome).then_some(nome)
}

/// O nome do site (SNI) no "ClientHello" do TLS, se couber neste pacote.
pub fn sni(tls: &[u8]) -> Option<String> {
    if *tls.first()? != 0x16 || *tls.get(5)? != 0x01 {
        return None;
    }
    let u16_em = |i: usize| tls.get(i..i + 2).map(|b| u16::from_be_bytes([b[0], b[1]]) as usize);
    let mut i = 5 + 4 + 2 + 32;                          // registro, cabeçalho, versão, aleatório
    i += 1 + *tls.get(i)? as usize;                      // id da sessão
    i += 2 + u16_em(i)?;                                 // cifras
    i += 1 + *tls.get(i)? as usize;                      // compressão
    let fim = (i + 2 + u16_em(i)?).min(tls.len());
    i += 2;
    while i + 4 <= fim {
        let (tipo, tamanho) = (u16_em(i)?, u16_em(i + 2)?);
        if tipo == 0 {
            // lista (2), tipo do nome (1), tamanho (2), nome
            let n = u16_em(i + 7)?;
            let nome = String::from_utf8_lossy(tls.get(i + 9..i + 9 + n)?).to_lowercase();
            return parece_dominio(&nome).then_some(nome);
        }
        i += 4 + tamanho;
    }
    None
}

fn parece_dominio(nome: &str) -> bool {
    nome.contains('.') && nome.len() <= 253 && nome.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

// ------------------------------------------------------------------ dono da porta

/// (pid, uid) dono da porta local, pelo `/proc/net` e pelos descritores de cada processo.
fn dono(tcp: bool, v6: bool, porta: u16) -> Option<(u32, u32)> {
    let arquivo = format!("/proc/net/{}{}", if tcp { "tcp" } else { "udp" }, if v6 { "6" } else { "" });
    let tabela = fs::read_to_string(arquivo).ok()?;
    let (uid, inode) = tabela.lines().skip(1).find_map(|linha| {
        let campos: Vec<&str> = linha.split_whitespace().collect();
        let local = campos.get(1)?;
        let p = u16::from_str_radix(local.rsplit(':').next()?, 16).ok()?;
        (p == porta).then(|| Some((campos.get(7)?.parse::<u32>().ok()?, campos.get(9)?.to_string())))?
    })?;
    if inode == "0" {
        return None;
    }
    let alvo = format!("socket:[{inode}]");
    for item in fs::read_dir("/proc").ok()?.flatten() {
        let Ok(pid) = item.file_name().to_string_lossy().parse::<u32>() else { continue };
        // Só os processos do mesmo dono: bem menos descritores para ler.
        if std::os::unix::fs::MetadataExt::uid(&item.metadata().ok()?) != uid {
            continue;
        }
        let Ok(fds) = fs::read_dir(item.path().join("fd")) else { continue };
        if fds.flatten().any(|fd| fs::read_link(fd.path()).is_ok_and(|l| l.as_os_str() == alvo.as_str())) {
            return Some((pid, uid));
        }
    }
    None
}

// ------------------------------------------------------------------ decisão

#[derive(Clone)]
struct Conhecido {
    nome: String,
    pai: u32,
    de_sistema: bool,
}

struct Monitor {
    contexto: Contexto,
    conhecidos: HashMap<u32, (Conhecido, Instant)>,
    /// Nomes que um programa acabou de pedir ao resolvedor da máquina.
    pedidos_ao_resolvedor: HashMap<String, Instant>,
    /// Site (raiz e via) já tratado há pouco: o navegador pede www, api e cdn do mesmo site em
    /// seguida, e os eventos já são espaçados por site. Evita procurar o dono a cada um.
    vistos_ha_pouco: HashMap<String, Instant>,
    eu: u32,
}

impl Monitor {
    fn conhecer(&mut self, pid: u32) -> Option<Conhecido> {
        if let Some((c, quando)) = self.conhecidos.get(&pid) {
            if quando.elapsed() < Duration::from_secs(30) {
                return Some(c.clone());
            }
        }
        let p = ler_processo(pid)?;
        let c = Conhecido { nome: p.nome, pai: p.pai, de_sistema: p.de_sistema };
        if self.conhecidos.len() > 2000 {
            self.conhecidos.clear();
        }
        self.conhecidos.insert(pid, (c.clone(), Instant::now()));
        Some(c)
    }

    /// A IDE em nome da qual este processo trabalha (ele mesmo ou um ancestral), se houver.
    fn ide_de(&mut self, pid: u32) -> Option<&'static str> {
        let mut atual = pid;
        for _ in 0..6 {
            let c = self.conhecer(atual)?;
            if let Some(ide) = politica::ide_de(&c.nome).filter(|i| *i != "IDE em Java") {
                return Some(ide);
            }
            if c.pai <= 1 || c.pai == atual {
                break;
            }
            atual = c.pai;
        }
        None
    }

    fn visto(&mut self, v: Visto) {
        // Primeiro o nome: site liberado ou ruído do sistema nem chega a procurar o dono.
        let politica = self.contexto.politica();
        let doh = politica::dominio_em(&v.dominio, DOMINIOS_DOH.iter().copied()).is_some();
        let veredito_previo = politica.classificar_dominio(&v.dominio);
        if !doh && !matches!(veredito_previo, Veredito::Bloqueado(_)) && politica.suspeita_de_acesso(&veredito_previo, false, true).is_none() {
            return;
        }
        if v.via == "dns" && v.para_a_maquina {
            if self.pedidos_ao_resolvedor.len() > 500 {
                self.pedidos_ao_resolvedor.retain(|_, q| q.elapsed() < Duration::from_secs(5));
            }
            self.pedidos_ao_resolvedor.insert(v.dominio.clone(), Instant::now());
        }
        let chave = format!("{}|{}", raiz_do_dominio(&v.dominio), v.via);
        if self.vistos_ha_pouco.get(&chave).is_some_and(|q| q.elapsed() < Duration::from_secs(10)) {
            return;
        }
        if self.vistos_ha_pouco.len() > 500 {
            self.vistos_ha_pouco.retain(|_, q| q.elapsed() < Duration::from_secs(10));
        }
        self.vistos_ha_pouco.insert(chave, Instant::now());
        let quem = dono(v.tcp, v.v6, v.porta_local);
        let pid = quem.map_or(0, |(pid, _)| pid);
        if pid == self.eu {
            return;
        }
        let mut c = if pid == 0 { None } else { self.conhecer(pid) };
        // O resolvedor da máquina repete lá fora a pergunta que um programa fez a ele. Se a do
        // programa já foi vista (no Ubuntu, por UDP no 127.0.0.53), fica só ela; se não (o
        // programa falou com o resolvedor por outro caminho), o dono é desconhecido.
        if c.as_ref().is_some_and(|c| c.nome.starts_with("systemd-resolve") || c.nome == "dnsmasq") {
            if self.pedidos_ao_resolvedor.get(&v.dominio).is_some_and(|q| q.elapsed() < Duration::from_secs(5)) {
                return;
            }
            c = None;
        }
        // Dono desconhecido conta como do estudante: o professor decide.
        let de_sistema = c.as_ref().is_some_and(|c| c.de_sistema);
        let programa = c.as_ref().map(|c| c.nome.clone()).unwrap_or_else(|| "programa não identificado".into());
        let navegador = politica::eh_navegador(&programa);
        let e = self.contexto.emissor.clone();
        let nome = v.dominio;
        if politica::dominio_em(&nome, DOMINIOS_DOH.iter().copied()).is_some()
            && politica::dominio_em(&nome, politica.liberados.iter().map(String::as_str)).is_none() {
            e.emitir_espacado(&format!("doh|{programa}"), Duration::from_secs(300), "dns_cifrado", AVISO,
                &format!("{programa} procurou um serviço de DNS cifrado ({nome}): os nomes dos sites podem ficar ocultos"),
                json!({"dominio": nome, "programa": programa, "pid": pid}));
            return;
        }
        let raiz = raiz_do_dominio(&nome);
        match politica.classificar_dominio(&nome) {
            Veredito::Bloqueado(categoria) => {
                let rotulo = politica::rotulo_dominio(&categoria);
                if categoria == "ia" {
                    if let Some(ide) = (!navegador).then(|| self.ide_de(pid)).flatten() {
                        e.emitir_espacado(&format!("plugin-rede|{ide}|{raiz}"), Duration::from_secs(60), "plugin_ia_ativo", ALERTA,
                            &format!("Plugin de IA em uso no {ide}: o editor falou com {nome}"),
                            json!({"editor": ide, "dominio": nome, "programa": programa, "pid": pid, "sinal": "rede", "via": v.via}));
                        return;
                    }
                }
                if de_sistema && !navegador {
                    return;
                }
                // Consulta de nome pelo navegador é prova fraca (ele pré-carrega e fala com os
                // próprios serviços); a conexão TLS com o nome do site é o acesso de fato.
                let (gravidade, ressalva) = if navegador && v.via == "dns" {
                    (AVISO, if politica.politica_navegador { "; a política do navegador recusa a página" } else { "; pode ser o próprio navegador" })
                } else {
                    // Crítico só para as categorias graves (IA, mensagens, acesso remoto...).
                    (politica.gravidade_de_site(&nome), "")
                };
                e.emitir_espacado(&format!("site|{programa}|{raiz}|{gravidade}"), Duration::from_secs(30), "site_bloqueado", gravidade,
                    &format!("Acessou {rotulo}: {nome} (pelo {programa}{ressalva})"),
                    json!({"dominio": nome, "categoria": categoria, "programa": programa, "pid": pid, "via": v.via}));
            }
            veredito => {
                let Some(alerta) = politica.suspeita_de_acesso(&veredito, de_sistema, navegador) else { return };
                let editor = !navegador && self.ide_de(pid).is_some();
                let mut gravidade = if alerta && !editor { ALERTA } else { AVISO };
                if navegador && v.via == "dns" {
                    gravidade = if politica.politica_navegador { INFO } else { AVISO };
                }
                if politica.somente_permitidos() {
                    let portal = veredito == Veredito::Portal;
                    let texto = if portal {
                        format!("Site fora da lista de permitidos: {nome} (buscador ou portal, pelo {programa})")
                    } else {
                        format!("Site fora da lista de permitidos: {nome} (pelo {programa})")
                    };
                    e.emitir_espacado(&format!("permitidos|{programa}|{raiz}"), Duration::from_secs(600), "site_nao_permitido", gravidade,
                        &texto, json!({"dominio": nome, "programa": programa, "pid": pid, "portal": portal, "via": v.via}));
                } else {
                    e.emitir_espacado(&format!("internet|{programa}|{raiz}"), Duration::from_secs(600), "internet", gravidade,
                        &format!("Acessou a internet: {nome} (pelo {programa})"), json!({"dominio": nome, "programa": programa, "pid": pid}));
                }
            }
        }
    }
}

/// "api.chat.exemplo.com.br" -> "exemplo.com.br" (aproximação: dois ou três últimos rótulos).
fn raiz_do_dominio(dominio: &str) -> String {
    let partes: Vec<&str> = dominio.split('.').collect();
    let n = partes.len();
    let composto = n >= 3 && partes[n - 1].len() == 2 && matches!(partes[n - 2], "com" | "edu" | "gov" | "org" | "net" | "co");
    partes[n.saturating_sub(if composto { 3 } else { 2 })..].join(".")
}

// ------------------------------------------------------------------ captura

struct Captura(i32);

impl Drop for Captura {
    fn drop(&mut self) {
        unsafe { libc::close(self.0) };
    }
}

impl Captura {
    fn abrir() -> Result<Captura, String> {
        unsafe {
            let fd = libc::socket(libc::AF_PACKET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, (libc::ETH_P_ALL as u16).to_be() as i32);
            if fd < 0 {
                let erro = std::io::Error::last_os_error();
                return Err(if erro.raw_os_error() == Some(libc::EPERM) {
                    "a captura de nomes de sites precisa do agente como root (serviço do sistema)".into()
                } else {
                    format!("captura: {erro}")
                });
            }
            let captura = Captura(fd);
            let instrucoes = filtro();
            let programa = libc::sock_fprog { len: instrucoes.len() as u16, filter: instrucoes.as_ptr() as *mut _ };
            if libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_ATTACH_FILTER, &programa as *const _ as *const libc::c_void,
                                std::mem::size_of::<libc::sock_fprog>() as u32) != 0 {
                return Err(format!("filtro BPF: {}", std::io::Error::last_os_error()));
            }
            let espera = libc::timeval { tv_sec: 0, tv_usec: 500_000 };
            libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_RCVTIMEO, &espera as *const _ as *const libc::c_void,
                             std::mem::size_of::<libc::timeval>() as u32);
            Ok(captura)
        }
    }

    /// Próximo pacote que passou pelo filtro; `None` quando o meio segundo passa sem nada.
    fn proximo<'a>(&self, buffer: &'a mut [u8]) -> Result<Option<&'a [u8]>, String> {
        let lidos = unsafe { libc::recv(self.0, buffer.as_mut_ptr() as *mut libc::c_void, buffer.len(), 0) };
        if lidos < 0 {
            let erro = std::io::Error::last_os_error();
            return match erro.raw_os_error() {
                Some(libc::EAGAIN) | Some(libc::EINTR) => Ok(None),
                _ => Err(erro.to_string()),
            };
        }
        Ok(Some(&buffer[..lidos as usize]))
    }
}

pub fn detector() -> Box<dyn Detector> {
    struct Rede(Option<Box<dyn Detector>>);
    impl Detector for Rede {
        fn nome(&self) -> &'static str {
            "rede"
        }
        fn iniciar(&mut self, contexto: Contexto) -> Result<(), String> {
            // Abre antes de ligar a thread: sem permissão, o núcleo avisa o professor.
            let captura = Captura::abrir()?;
            let mut corpo = EmThread::novo("rede", move |contexto: Contexto| {
                let mut monitor = Monitor { contexto: contexto.clone(), conhecidos: HashMap::new(), pedidos_ao_resolvedor: HashMap::new(),
                                            vistos_ha_pouco: HashMap::new(), eu: std::process::id() };
                let mut buffer = vec![0u8; 4096];
                while !contexto.parando() {
                    match captura.proximo(&mut buffer) {
                        Ok(Some(pacote)) => {
                            if let Some(visto) = ler_pacote(pacote) {
                                monitor.visto(visto);
                            }
                        }
                        Ok(None) => {}
                        Err(erro) => {
                            crate::estado::registrar(&format!("rede: a captura parou ({erro})"));
                            contexto.emissor.emitir("detector_indisponivel", AVISO,
                                &format!("Detector de rede parou nesta máquina: {erro}"), json!({"detector": "rede"}));
                            break;
                        }
                    }
                }
            });
            corpo.iniciar(contexto)?;
            self.0 = Some(corpo);
            Ok(())
        }
        fn parar(&mut self) {
            if let Some(mut corpo) = self.0.take() {
                corpo.parar();
            }
        }
    }
    Box::new(Rede(None))
}

#[cfg(test)]
mod testes {
    use super::*;

    /// Consulta DNS de "chatgpt.com" (tipo A), como o resolvedor do sistema manda.
    fn consulta(nome: &str) -> Vec<u8> {
        let mut dns = vec![0x12, 0x34, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0];
        for rotulo in nome.split('.') {
            dns.push(rotulo.len() as u8);
            dns.extend_from_slice(rotulo.as_bytes());
        }
        dns.extend_from_slice(&[0, 0, 1, 0, 1]);
        dns
    }

    fn ipv4(protocolo: u8, carga: &[u8]) -> Vec<u8> {
        let mut p = vec![0x45, 0, 0, 0, 0, 0, 0x40, 0, 64, protocolo, 0, 0, 127, 0, 0, 1, 127, 0, 0, 53];
        p.extend_from_slice(carga);
        p
    }

    fn client_hello(nome: &str) -> Vec<u8> {
        let mut extensoes = Vec::new();
        // uma extensão qualquer antes (como faz o Chrome, que embaralha a ordem)
        extensoes.extend_from_slice(&[0x00, 0x17, 0x00, 0x00]);
        let n = nome.len() as u16;
        extensoes.extend_from_slice(&[0x00, 0x00]);
        extensoes.extend_from_slice(&(n + 5).to_be_bytes());
        extensoes.extend_from_slice(&(n + 3).to_be_bytes());
        extensoes.push(0);
        extensoes.extend_from_slice(&n.to_be_bytes());
        extensoes.extend_from_slice(nome.as_bytes());
        let mut corpo = vec![0x03, 0x03];
        corpo.extend_from_slice(&[7u8; 32]);
        corpo.push(0);                                   // id da sessão
        corpo.extend_from_slice(&[0, 2, 0x13, 0x01]);    // uma cifra
        corpo.extend_from_slice(&[1, 0]);                // compressão
        corpo.extend_from_slice(&(extensoes.len() as u16).to_be_bytes());
        corpo.extend(extensoes);
        let mut hs = vec![0x01, 0, (corpo.len() >> 8) as u8, corpo.len() as u8];
        hs.extend(corpo);
        let mut tls = vec![0x16, 0x03, 0x01, (hs.len() >> 8) as u8, hs.len() as u8];
        tls.extend(hs);
        tls
    }

    #[test]
    fn le_a_consulta_dns() {
        let mut udp = vec![0xd4, 0x31, 0, 53, 0, 0, 0, 0];
        udp.extend(consulta("ChatGPT.com"));
        let v = ler_pacote(&ipv4(17, &udp)).unwrap();
        assert_eq!((v.dominio.as_str(), v.via, v.porta_local, v.tcp), ("chatgpt.com", "dns", 0xd431, false));
        // resposta não interessa
        let mut resposta = consulta("chatgpt.com");
        resposta[2] |= 0x80;
        assert_eq!(nome_consultado(&resposta), None);
    }

    #[test]
    fn le_o_nome_do_site_no_tls() {
        let mut tcp = vec![0xc0, 0x01, 0x01, 0xbb, 0, 0, 0, 1, 0, 0, 0, 0, 0x50, 0x18, 0, 0, 0, 0, 0, 0];
        tcp.extend(client_hello("gemini.google.com"));
        let v = ler_pacote(&ipv4(6, &tcp)).unwrap();
        assert_eq!((v.dominio.as_str(), v.via, v.porta_local), ("gemini.google.com", "tls", 0xc001));
        // ClientHello cortado antes do nome: nada, sem pânico
        let inteiro = client_hello("gemini.google.com");
        for corte in 0..inteiro.len() {
            let _ = sni(&inteiro[..corte]);
        }
    }

    #[test]
    fn filtro_monta_saltos_validos() {
        let f = filtro();
        assert!(f.len() < 64);
        // todo salto cai dentro do programa
        for (i, instrucao) in f.iter().enumerate() {
            if instrucao.code == JMP | JEQ {
                assert!(i + 1 + (instrucao.jt as usize) < f.len() && i + 1 + (instrucao.jf as usize) < f.len());
            }
        }
        assert_eq!(f.last().unwrap().code, RET);
    }

    #[test]
    fn raiz() {
        assert_eq!(raiz_do_dominio("api.chat.exemplo.com.br"), "exemplo.com.br");
        assert_eq!(raiz_do_dominio("gemini.google.com"), "google.com");
    }

    /// Só como root: o nome do site no TLS de uma conexão real, e o programa dono da porta.
    #[test]
    #[ignore]
    fn tls_de_verdade() {
        let captura = Captura::abrir().expect("rode como root");
        let mut buffer = vec![0u8; 4096];
        let mut curl = std::process::Command::new("curl").args(["-s", "-o", "/dev/null", "--max-time", "5", "https://example.com/"])
            .spawn().expect("curl");
        let fim = Instant::now() + Duration::from_secs(6);
        let mut achou = None;
        while Instant::now() < fim && achou.is_none() {
            if let Ok(Some(pacote)) = captura.proximo(&mut buffer) {
                if let Some(v) = ler_pacote(pacote).filter(|v| v.via == "tls" && v.dominio == "example.com") {
                    achou = Some((dono(v.tcp, v.v6, v.porta_local).and_then(|(pid, _)| ler_processo(pid)).map(|p| p.nome), v));
                }
            }
        }
        let _ = curl.wait();
        let (dono, _) = achou.expect("o TLS não chegou");
        assert_eq!(dono.as_deref(), Some("curl"));
    }

    /// Só como root: captura de verdade uma consulta DNS e acha o dono.
    #[test]
    #[ignore]
    fn captura_de_verdade() {
        let captura = Captura::abrir().expect("rode como root");
        let mut buffer = vec![0u8; 4096];
        let filho = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(200));
            // Como o glibc do Ubuntu faz: UDP para o resolvedor da máquina.
            let soquete = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
            let _ = soquete.send_to(&consulta("atalaia-teste-de-captura.example.com"), "127.0.0.53:53");
            std::thread::sleep(Duration::from_millis(300));
            soquete
        });
        let fim = Instant::now() + Duration::from_secs(5);
        let mut achou = None;
        while Instant::now() < fim && achou.is_none() {
            if let Ok(Some(pacote)) = captura.proximo(&mut buffer) {
                if let Some(v) = ler_pacote(pacote).filter(|v| v.dominio.contains("atalaia-teste-de-captura")) {
                    achou = Some(v);
                }
            }
        }
        let _soquete = filho.join();
        let v = achou.expect("a consulta não chegou");
        assert!(v.via == "dns" && v.para_a_maquina);
    }
}
