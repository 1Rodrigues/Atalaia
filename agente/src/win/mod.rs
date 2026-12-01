//! Camada Windows do agente: serviço, vigia, ETW, detectores e auxiliar de sessão.

pub mod adaptadores;
pub mod auxiliar;
pub mod dispositivos;
pub mod etw;
pub mod ia_local;
pub mod monitor;
pub mod navegadores;
pub mod plataforma;
pub mod processo;
pub mod servico;
pub mod util;

/// Comandos que só existem no Windows.
pub fn comando(nome: &str, argumentos: &[String]) -> Result<(), String> {
    match nome {
        "instalar" => {
            let codigo = crate::opcao(argumentos, "--codigo").ok_or("faltou --codigo ATL1-...")?;
            servico::instalar(&codigo, crate::opcao(argumentos, "--painel").as_deref(), crate::local_das_opcoes(argumentos)?)
        }
        "desinstalar" => servico::desinstalar(),
        "preparar-desinstalacao" => servico::preparar_desinstalacao(),
        "cancelar-desinstalacao" => servico::cancelar_desinstalacao(),
        "servico-nucleo" => servico::rodar_como_servico(servico::NUCLEO),
        "servico-vigia" => servico::rodar_como_servico(servico::VIGIA),
        "auxiliar" => auxiliar::rodar(),
        _ => Err("uso: atalaia-agente instalar|desinstalar|estado|configurar|nucleo --console".into()),
    }
}
