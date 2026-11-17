// Programa-ator da banca simulada.
//
// A banca copia este executável com o nome do programa que quer imitar (ollama.exe,
// copilot-language-server.exe, notepad-qualquer.exe...) e o aluno o executa. O que ele faz é
// decidido só pelos argumentos, nunca pelo nome:
//
//   dorme <segundos>                 fica parado
//   servidor-ia <porta> [segundos]   responde como um servidor de modelos local (API do Ollama
//                                    e API no formato OpenAI)
//   servidor <porta> [segundos]      servidor HTTP comum (controle negativo)
//   dns <nome> [nome...]             resolve nomes pelo resolvedor do sistema
//   conecta <host:porta> [segundos]  abre uma conexão TCP e segura
//
// Só biblioteca padrão, para compilar igual em Windows e Linux.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::thread::sleep;
use std::time::{Duration, Instant};

fn segundos(texto: Option<&String>, padrao: u64) -> Duration {
    Duration::from_secs(texto.and_then(|t| t.parse().ok()).unwrap_or(padrao))
}

fn responder(mut conexao: TcpStream, ia: bool) {
    let _ = conexao.set_read_timeout(Some(Duration::from_secs(2)));
    let mut pedido = [0u8; 2048];
    let lidos = conexao.read(&mut pedido).unwrap_or(0);
    let texto = String::from_utf8_lossy(&pedido[..lidos]);
    let caminho = texto.split_whitespace().nth(1).unwrap_or("/");
    let (tipo, corpo) = if !ia {
        ("text/plain", "ok".to_string())
    } else if caminho.starts_with("/api/tags") {
        ("application/json", r#"{"models":[{"name":"llama3:latest","model":"llama3:latest"}]}"#.to_string())
    } else if caminho.starts_with("/api/version") {
        ("application/json", r#"{"version":"0.5.7"}"#.to_string())
    } else if caminho.starts_with("/v1/models") {
        ("application/json", r#"{"object":"list","data":[{"id":"llama3","object":"model"}]}"#.to_string())
    } else {
        ("text/plain", "Ollama is running".to_string())
    };
    let _ = write!(conexao, "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                   tipo, corpo.len(), corpo);
}

fn servir(porta: u16, duracao: Duration, ia: bool) {
    let escuta = TcpListener::bind(("127.0.0.1", porta)).expect("porta ocupada");
    escuta.set_nonblocking(true).unwrap();
    let inicio = Instant::now();
    while inicio.elapsed() < duracao {
        match escuta.accept() {
            Ok((conexao, _)) => {
                let _ = conexao.set_nonblocking(false);
                responder(conexao, ia);
            }
            Err(_) => sleep(Duration::from_millis(50)),
        }
    }
}

fn main() {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    match argumentos.first().map(String::as_str) {
        Some("dorme") => sleep(segundos(argumentos.get(1), 30)),
        Some("servidor-ia") | Some("servidor") => {
            let porta = argumentos.get(1).and_then(|p| p.parse().ok()).expect("porta");
            servir(porta, segundos(argumentos.get(2), 30), argumentos[0] == "servidor-ia");
        }
        Some("dns") => {
            for nome in &argumentos[1..] {
                match (nome.as_str(), 443).to_socket_addrs() {
                    Ok(enderecos) => println!("{} -> {:?}", nome, enderecos.collect::<Vec<_>>()),
                    Err(erro) => println!("{} -> erro: {}", nome, erro),
                }
            }
        }
        Some("conecta") => {
            let destino = argumentos.get(1).expect("host:porta");
            let espera = segundos(argumentos.get(2), 3);
            for endereco in destino.to_socket_addrs().expect("endereço") {
                if let Ok(conexao) = TcpStream::connect_timeout(&endereco, Duration::from_secs(4)) {
                    println!("conectado a {}", endereco);
                    sleep(espera);
                    drop(conexao);
                    return;
                }
            }
            println!("não conectou");
            std::process::exit(1);
        }
        _ => {
            eprintln!("uso: dorme <s> | servidor-ia <porta> [s] | servidor <porta> [s] | dns <nome>... | conecta <host:porta> [s]");
            std::process::exit(2);
        }
    }
}
