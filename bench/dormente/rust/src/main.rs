// Agente dormindo, esperando o "prova iniciada" do painel. Só biblioteca padrão.
//   dormente-rs udp <porta>                 ouve um aviso UDP (broadcast) e não faz mais nada
//   dormente-rs tcp <painel> <pulso_s>      fica conectado ao painel; sinal de vida a cada pulso_s (0 = nunca)
// Ao receber "iniciar", imprime {"acordou_ns":...} e sai (o harness mede só a espera e o despertar).
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpStream, UdpSocket};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn agora() -> u128 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos() }

fn acordou() {
    println!("{{\"acordou_ns\": {}}}", agora());
    std::process::exit(0);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    println!("{{\"pronto\": true}}");
    match a[1].as_str() {
        "udp" => {
            let s = UdpSocket::bind(("0.0.0.0", a[2].parse::<u16>().unwrap())).expect("bind");
            let mut buf = [0u8; 512];
            loop {
                if let Ok((n, _)) = s.recv_from(&mut buf) {
                    if buf[..n].starts_with(b"iniciar") { acordou(); }
                }
            }
        }
        _ => {
            let pulso: u64 = a[3].parse().unwrap();
            let mut c = TcpStream::connect(&a[2]).expect("conectar");
            let mut leitor = BufReader::new(c.try_clone().unwrap());
            if pulso > 0 {
                c.set_read_timeout(Some(Duration::from_secs(pulso))).unwrap();
            }
            let mut linha = String::new();
            loop {
                linha.clear();
                match leitor.read_line(&mut linha) {
                    Ok(0) => std::process::exit(1),
                    Ok(_) if linha.starts_with("iniciar") => acordou(),
                    Ok(_) => {}
                    Err(_) => { let _ = c.write_all(b"pulso\n"); }
                }
            }
        }
    }
}
