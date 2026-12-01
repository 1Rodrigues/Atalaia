//! Central com o modo de depuração ligado: liga sem travar e anota a partida no registro.
//! (Arquivo próprio: o modo é lido uma vez por processo.)

use atalaia_central::{Central, Configuracao};
use std::time::Duration;

#[test]
fn central_liga_com_a_depuracao_ligada() {
    let pasta =
        std::env::temp_dir().join(format!("atalaia-teste-depuracao-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&pasta);
    std::env::set_var("ATALAIA_DEPURACAO", "1");
    std::env::set_var("ATALAIA_DEPURACAO_PASTA", pasta.join("registros"));
    let (tx, rx) = std::sync::mpsc::channel();
    let dados = pasta.join("painel");
    std::thread::spawn(move || {
        let central = Central::iniciar(Configuracao {
            pasta: dados,
            porta_agentes: 0,
            porta_descoberta: None,
            laboratorio: Some("LAB03".into()),
        });
        let _ = tx.send(central.is_ok());
    });
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(10)),
        Ok(true),
        "a central travou ou falhou ao ligar"
    );
    let registro = std::fs::read_to_string(atalaia_core::depuracao::arquivo("central")).unwrap();
    assert!(
        registro.contains("central ligada") && registro.contains("LAB03"),
        "{registro}"
    );
    let _ = std::fs::remove_dir_all(&pasta);
}
