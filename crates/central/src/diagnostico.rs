//! Diagnóstico de rede do modo de depuração: um retrato do computador e da conexão com o
//! Atalaia, gravado em `<COMPUTADOR> diagnostico.log` na pasta de depuração.
//!
//! O Setup de depuração agenda `atalaia.exe --diagnostico` (mesa) ou
//! `atalaia-instalador.exe --diagnostico` (aluno) para rodar na partida do Windows e a cada
//! 5 minutos, como SYSTEM. Também roda à mão, fora do modo de depuração.
//!
//! O que entra: placas de rede, rotas, ARP, portas do Atalaia, firewall, serviços do agente, DNS e
//! conexão com o SUAP, e a descoberta da mesa feita do mesmo jeito que o agente faz. O que não
//! entra: o segredo do laboratório, tokens e senhas.

use crate::pareamento;
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Roda o diagnóstico inteiro e grava no registro. Devolve o texto (também para a tela).
pub fn rodar(versao: &str) -> String {
    let mut t = String::new();
    let _ = writeln!(
        t,
        "================ diagnóstico · Atalaia {versao} ================"
    );
    let _ = writeln!(
        t,
        "computador {} · usuário {} · hora local {} · UTC {}",
        atalaia_core::depuracao::computador(),
        std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_default(),
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S %:z"),
        chrono::Utc::now().format("%Y-%m-%d %H:%M:%S")
    );
    let _ = writeln!(
        t,
        "modo de depuração {}",
        if atalaia_core::depuracao::ativo() {
            "ligado"
        } else {
            "desligado"
        }
    );

    secao(&mut t, "rede do computador");
    if cfg!(windows) {
        comando(&mut t, "ipconfig /all", None);
        comando(&mut t, "route print -4", None);
        comando(&mut t, "arp -a", None);
        comando(&mut t, "netsh wlan show interfaces", None);
    } else {
        comando(&mut t, "ip -br addr", None);
        comando(&mut t, "ip route", None);
        comando(&mut t, "ip neigh", None);
    }
    let _ = writeln!(
        t,
        "placa de saída para a rede local: {}",
        crate::endereco_local().unwrap_or_else(|| "nenhuma".into())
    );

    secao(&mut t, "portas do Atalaia (8443 TCP, 48555 UDP)");
    if cfg!(windows) {
        comando(
            &mut t,
            "netstat -ano",
            Some(&|l: &str| l.contains(":8443") || l.contains(":48555")),
        );
    } else {
        comando(
            &mut t,
            "ss -tulpn",
            Some(&|l: &str| l.contains(":8443") || l.contains(":48555")),
        );
    }

    if cfg!(windows) {
        secao(&mut t, "firewall do Windows");
        comando(&mut t, "netsh advfirewall show allprofiles state", None);
        regras_do_firewall(&mut t);
        secao(&mut t, "serviços do agente");
        comando(&mut t, "sc query AtalaiaNucleo", None);
        comando(&mut t, "sc query AtalaiaVigia", None);
        comando(
            &mut t,
            "tasklist",
            Some(&|l: &str| l.to_lowercase().contains("atalaia")),
        );
    }

    secao(&mut t, "internet e SUAP");
    resolver(&mut t, "suap.ifrn.edu.br");
    resolver(&mut t, "github.com");
    conectar(&mut t, "suap.ifrn.edu.br:443");
    if cfg!(windows) {
        comando(&mut t, "nslookup suap.ifrn.edu.br", None);
    }

    mesa(&mut t);
    aluno(&mut t);

    let _ = writeln!(t, "================ fim do diagnóstico ================");
    atalaia_core::depuracao::anotar_sempre("diagnostico", &t);
    t
}

fn secao(t: &mut String, titulo: &str) {
    let _ = writeln!(t, "\n---- {titulo}");
}

/// Roda um comando do sistema e anota a saída (em UTF-8: no Windows, pelo `chcp 65001`).
/// Com `filtro`, só as linhas que passam.
fn comando(t: &mut String, linha: &str, filtro: Option<&dyn Fn(&str) -> bool>) {
    let inicio = Instant::now();
    let saida = if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.args(["/d", "/c", &format!("chcp 65001 >nul & {linha}")]);
        esconder_janela(&mut c);
        c.output()
    } else {
        std::process::Command::new("sh")
            .args(["-c", linha])
            .output()
    };
    match saida {
        Ok(s) => {
            let texto = format!("{}{}", decodificar(&s.stdout), decodificar(&s.stderr));
            let linhas: Vec<&str> = texto
                .lines()
                .filter(|l| filtro.map_or(!l.trim().is_empty(), |f| f(l)))
                .collect();
            let _ = writeln!(
                t,
                "$ {linha}   ({} ms, código {})",
                inicio.elapsed().as_millis(),
                s.status.code().unwrap_or(-1)
            );
            if linhas.is_empty() {
                let _ = writeln!(t, "  (nada)");
            }
            for l in linhas.iter().take(400) {
                let _ = writeln!(t, "  {}", l.trim_end());
            }
        }
        Err(e) => {
            let _ = writeln!(t, "$ {linha}   não rodou: {e}");
        }
    }
}

/// Página de código 850 (a do console do Windows em português), de 0x80 a 0xFF.
const CP850: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜø£Ø×ƒáíóúñÑªº¿®¬½¼¡«»░▒▓│┤ÁÂÀ©╣║╗╝¢¥┐└┴┬├─┼ãÃ╚╔╩╦╠═╬¤ðÐÊËÈıÍÎÏ┘┌█▄¦Ì▀ÓßÔÒõÕµþÞÚÛÙýÝ¯´\u{ad}±‗¾¶§÷¸°¨·¹³²■ ";

/// Saída de um comando: UTF-8 quando for; senão, CP850 (o `ipconfig` redirecionado ignora o
/// `chcp 65001` e escreve na página do console).
fn decodificar(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(texto) => texto.to_string(),
        Err(_) => bytes
            .iter()
            .map(|&b| {
                if b < 0x80 {
                    b as char
                } else {
                    CP850.chars().nth((b - 0x80) as usize).unwrap_or('?')
                }
            })
            .collect(),
    }
}

#[cfg(test)]
mod testes {
    #[test]
    fn saida_do_console_em_cp850() {
        // "Configuração" em CP850: ç = 0x87, ã = 0xC6.
        let bytes = b"Configura\x87\xc6o";
        assert_eq!(super::decodificar(bytes), "Configuração");
        assert_eq!(super::decodificar("já em UTF-8".as_bytes()), "já em UTF-8");
    }
}

#[cfg(windows)]
fn esconder_janela(c: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
}

#[cfg(not(windows))]
fn esconder_janela(_: &mut std::process::Command) {}

/// Só as regras do firewall com "Atalaia" no nome ou no programa (a lista inteira é enorme).
fn regras_do_firewall(t: &mut String) {
    let mut c = std::process::Command::new("cmd");
    c.args([
        "/d",
        "/c",
        "chcp 65001 >nul & netsh advfirewall firewall show rule name=all verbose",
    ]);
    esconder_janela(&mut c);
    let Ok(saida) = c.output() else { return };
    let texto = decodificar(&saida.stdout);
    let _ = writeln!(
        t,
        "$ netsh advfirewall firewall show rule name=all verbose   (só as regras do Atalaia)"
    );
    let mut achou = false;
    for bloco in texto.replace("\r\n", "\n").split("\n\n") {
        if bloco.to_lowercase().contains("atalaia") {
            achou = true;
            for l in bloco.lines().filter(|l| !l.trim().is_empty()) {
                let _ = writeln!(t, "  {}", l.trim_end());
            }
            let _ = writeln!(t);
        }
    }
    if !achou {
        let _ = writeln!(t, "  nenhuma regra do Atalaia");
    }
}

fn resolver(t: &mut String, nome: &str) {
    let inicio = Instant::now();
    match (nome, 443).to_socket_addrs() {
        Ok(enderecos) => {
            let lista: Vec<String> = enderecos.map(|a| a.ip().to_string()).collect();
            let _ = writeln!(
                t,
                "DNS {nome}: {} ({} ms)",
                lista.join(", "),
                inicio.elapsed().as_millis()
            );
        }
        Err(e) => {
            let _ = writeln!(
                t,
                "DNS {nome}: FALHOU ({e}, {} ms)",
                inicio.elapsed().as_millis()
            );
        }
    }
}

fn conectar(t: &mut String, destino: &str) -> bool {
    let inicio = Instant::now();
    let Some(endereco) = destino.to_socket_addrs().ok().and_then(|mut a| a.next()) else {
        let _ = writeln!(t, "TCP {destino}: sem endereço");
        return false;
    };
    match TcpStream::connect_timeout(&endereco, Duration::from_secs(5)) {
        Ok(_) => {
            let _ = writeln!(
                t,
                "TCP {destino} ({endereco}): conectou em {} ms",
                inicio.elapsed().as_millis()
            );
            true
        }
        Err(e) => {
            let _ = writeln!(
                t,
                "TCP {destino} ({endereco}): FALHOU em {} ms ({e})",
                inicio.elapsed().as_millis()
            );
            false
        }
    }
}

/// PC da mesa: o laboratório, a central guardada e se o painel está escutando.
fn mesa(t: &mut String) {
    let Some(pasta) = crate::pasta_da_mesa().filter(|p| p.join("atalaia.db").is_file()) else {
        return;
    };
    secao(t, "PC da mesa do professor");
    let _ = writeln!(t, "pasta da central: {}", pasta.display());
    let _ = writeln!(
        t,
        "laboratório desta mesa: {}",
        crate::laboratorio_da_mesa().unwrap_or_else(|| "nenhum (aceita qualquer um)".into())
    );
    match crate::banco::Banco::abrir(&pasta.join("atalaia.db")).and_then(|b| b.token()) {
        Ok(token) => {
            let _ = writeln!(
                t,
                "segredo do laboratório: presente (impressão {})",
                &pareamento::sha256_hex(token.as_bytes())[..12]
            );
            // A porta UDP livre quer dizer que o painel não está aberto (ou o farol não subiu).
            match UdpSocket::bind(("0.0.0.0", crate::PORTA_DESCOBERTA)) {
                Ok(_) => {
                    let _ = writeln!(
                        t,
                        "porta UDP {} livre: o painel não está aberto, ou abriu sem a descoberta",
                        crate::PORTA_DESCOBERTA
                    );
                }
                Err(_) => {
                    let _ = writeln!(
                        t,
                        "porta UDP {} ocupada (o painel está aberto)",
                        crate::PORTA_DESCOBERTA
                    );
                }
            }
            let respostas = perguntar(
                &token,
                &["127.0.0.1".to_string()],
                Duration::from_millis(1500),
            );
            descrever(t, &respostas, "a própria mesa (127.0.0.1)");
            // A central anota esta conexão de teste como "TLS/WebSocket não fechou".
            conectar(t, &format!("127.0.0.1:{}", crate::PORTA_AGENTES));
        }
        Err(e) => {
            let _ = writeln!(t, "não consegui abrir o banco da central: {e}");
        }
    }
    for arquivo in ["laboratorios.txt", "laboratorio.txt"] {
        if let Ok(texto) = std::fs::read_to_string(pasta.join(arquivo)) {
            let _ = writeln!(t, "{arquivo}:");
            for l in texto.lines() {
                let _ = writeln!(t, "  {l}");
            }
        }
    }
}

fn pasta_do_agente() -> PathBuf {
    if let Some(dados) = std::env::var_os("ATALAIA_DADOS") {
        return dados.into();
    }
    let base = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\ProgramData".into());
    base.join("Atalaia").join("agente")
}

/// Computador de aluno: a configuração do agente (sem o segredo), a descoberta da mesa como o
/// agente faz e a cópia do `agente.log`.
fn aluno(t: &mut String) {
    let pasta = pasta_do_agente();
    let Ok(texto) = std::fs::read_to_string(pasta.join("config.json")) else {
        return;
    };
    secao(t, "computador de aluno (agente)");
    let config: Value = serde_json::from_str(&texto).unwrap_or(Value::Null);
    let token = config["token"].as_str().unwrap_or("").to_string();
    let porta = config["porta"]
        .as_u64()
        .unwrap_or(crate::PORTA_AGENTES as u64);
    let _ = writeln!(
        t,
        "lugar na planta: {} PC {}",
        config["local"]["laboratorio"].as_str().unwrap_or("?"),
        config["local"]["pc"]
    );
    let _ = writeln!(
        t,
        "mesa fixada na instalação: {}",
        config["painel"]
            .as_str()
            .unwrap_or("nenhuma (procura pela rede)")
    );
    let _ = writeln!(
        t,
        "porta da mesa: {porta} · certificado da mesa {}…",
        config["impressao_digital"]
            .as_str()
            .unwrap_or("?")
            .chars()
            .take(12)
            .collect::<String>()
    );
    let _ = writeln!(
        t,
        "segredo do laboratório: {}",
        if token.is_empty() {
            "AUSENTE".to_string()
        } else {
            format!(
                "presente (impressão {})",
                &pareamento::sha256_hex(token.as_bytes())[..12]
            )
        }
    );
    for marca in ["manutencao", "sessao.json"] {
        if pasta.join(marca).exists() {
            let _ = writeln!(t, "{marca}: existe");
        }
    }
    if !token.is_empty() {
        let mut destinos = vec!["255.255.255.255".to_string()];
        if let Some(ip) = crate::endereco_local() {
            // Difusão da sub-rede, supondo máscara /24 (a mais comum nos laboratórios).
            if let Some((rede, _)) = ip.rsplit_once('.') {
                destinos.push(format!("{rede}.255"));
            }
        }
        if let Some(painel) = config["painel"].as_str().filter(|p| !p.is_empty()) {
            destinos.push(painel.split(':').next().unwrap_or(painel).to_string());
        }
        let respostas = perguntar(&token, &destinos, Duration::from_secs(3));
        descrever(t, &respostas, &format!("a rede ({})", destinos.join(", ")));
        for r in respostas.iter().filter(|r| r.assinatura_ok) {
            conectar(t, &format!("{}:{}", r.origem.ip(), r.porta));
        }
    }
    // O registro do próprio agente, copiado ao lado dos outros.
    for nome in ["agente.log", "agente.log.1"] {
        let origem = pasta.join(nome);
        if origem.is_file() {
            let destino = atalaia_core::depuracao::pasta()
                .join(format!("{} {nome}", atalaia_core::depuracao::computador()));
            let _ = std::fs::create_dir_all(atalaia_core::depuracao::pasta());
            match std::fs::copy(&origem, &destino) {
                Ok(_) => {
                    let _ = writeln!(t, "{nome} copiado para {}", destino.display());
                }
                Err(e) => {
                    let _ = writeln!(t, "{nome}: não consegui copiar ({e})");
                }
            }
        }
    }
}

struct Resposta {
    origem: SocketAddr,
    porta: u16,
    assinatura_ok: bool,
    ms: u128,
}

/// A pergunta da descoberta, igual à do agente, e todas as respostas que chegarem no prazo.
fn perguntar(token: &str, destinos: &[String], espera: Duration) -> Vec<Resposta> {
    let Ok(soquete) = UdpSocket::bind(("0.0.0.0", 0)) else {
        return vec![];
    };
    let _ = soquete.set_broadcast(true);
    let _ = soquete.set_read_timeout(Some(Duration::from_millis(200)));
    let nonce = pareamento::aleatorio_hex(8);
    let pergunta =
        json!({"atalaia": crate::VERSAO_PROTOCOLO, "q": "onde", "nonce": nonce}).to_string();
    let inicio = Instant::now();
    for destino in destinos {
        let _ = soquete.send_to(
            pergunta.as_bytes(),
            (destino.as_str(), crate::PORTA_DESCOBERTA),
        );
    }
    let mut respostas = Vec::new();
    let mut buffer = [0u8; 2048];
    while inicio.elapsed() < espera {
        let Ok((lidos, origem)) = soquete.recv_from(&mut buffer) else {
            continue;
        };
        let Ok(v) = serde_json::from_slice::<Value>(&buffer[..lidos]) else {
            continue;
        };
        let porta = v["porta"].as_u64().unwrap_or(0) as u16;
        let assinatura_ok = v["nonce"] == nonce.as_str()
            && pareamento::conferir(
                token,
                &format!("{nonce}|{porta}"),
                v["mac"].as_str().unwrap_or(""),
            );
        respostas.push(Resposta {
            origem,
            porta,
            assinatura_ok,
            ms: inicio.elapsed().as_millis(),
        });
    }
    respostas
}

fn descrever(t: &mut String, respostas: &[Resposta], para: &str) {
    let _ = writeln!(t, "descoberta: pergunta para {para}");
    if respostas.is_empty() {
        let _ = writeln!(t, "  nenhuma mesa respondeu (painel fechado, outra sub-rede ou UDP 48555 bloqueado no firewall)");
    }
    for r in respostas {
        let _ = writeln!(
            t,
            "  resposta de {} em {} ms: porta {}, {}",
            r.origem,
            r.ms,
            r.porta,
            if r.assinatura_ok {
                "assinatura certa (é a mesa deste computador)"
            } else {
                "assinatura de outra mesa (outro laboratório ou chave antiga)"
            }
        );
    }
}
