//! "Gerar nova chave" desliga a central e liga outra logo em seguida, com as mesmas portas.
//! A central nova só serve se subir também com o farol (descoberta UDP); senão os agentes não
//! acham a mesa. Este teste reproduz o religar imediato e confere que, tentando de novo por
//! alguns instantes (como o painel faz), a central volta com o farol.

use atalaia_central::{Central, Configuracao};
use std::time::{Duration, Instant};

fn configuracao(pasta: &std::path::Path, porta_tcp: u16, porta_udp: u16) -> Configuracao {
    Configuracao {
        pasta: pasta.to_path_buf(),
        porta_agentes: porta_tcp,
        porta_descoberta: Some(porta_udp),
        laboratorio: None,
    }
}

#[test]
fn religar_logo_depois_volta_com_o_farol() {
    let pasta = std::env::temp_dir().join(format!("atalaia-religar-{}", std::process::id()));
    let base = 40_000 + (std::process::id() % 5_000) as u16 * 2;
    let (tcp, udp) = (base, base + 1);
    let primeira = Central::iniciar(configuracao(&pasta, tcp, udp)).expect("primeira central");
    assert!(
        primeira.farol().is_ok(),
        "a primeira central sobe com o farol"
    );
    atalaia_central::trocar_segredo(&pasta).unwrap();
    drop(primeira);

    // O mesmo laço do painel (gerar_nova_chave): até 15 tentativas de 200 ms.
    let comeco = Instant::now();
    let mut tentativas = 0;
    let nova = loop {
        match Central::iniciar(configuracao(&pasta, tcp, udp)) {
            Ok(central) if central.farol().is_err() && tentativas < 15 => {
                drop(central);
                tentativas += 1;
                std::thread::sleep(Duration::from_millis(200));
            }
            Ok(central) => break central,
            Err(_) if tentativas < 15 => {
                tentativas += 1;
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(erro) => panic!("a central não religou: {erro}"),
        }
    };
    assert!(
        nova.farol().is_ok(),
        "a central nova precisa do farol (tentativas: {tentativas})"
    );
    assert!(comeco.elapsed() < Duration::from_secs(4));
    eprintln!(
        "religou em {:?} com {tentativas} tentativa(s) a mais",
        comeco.elapsed()
    );
    drop(nova);
    let _ = std::fs::remove_dir_all(&pasta);
}
