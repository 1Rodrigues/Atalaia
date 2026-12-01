//! Agente do estudante do Atalaia.
//!
//!   atalaia-agente instalar --codigo ATL1-... [--painel HOST[:PORTA]] [--laboratorio LAB3 --pc 12]
//!                                                  (Windows: administrador; Ubuntu: sudo, e [--manter-wayland])
//!   atalaia-agente desinstalar
//!   atalaia-agente estado
//!   atalaia-agente configurar --codigo ATL1-... [--painel HOST[:PORTA]] [--laboratorio LAB3 --pc 12]
//!   atalaia-agente nucleo --console        roda em primeiro plano (desenvolvimento)
//!
//! Os papéis `servico-nucleo` e `servico-vigia` são iniciados pelo sistema (serviços do Windows ou
//! unidades do systemd); `auxiliar`, só no Windows.

// Partes da política só usadas pelo lado Windows (listas de rede por endereço, abas).
#![cfg_attr(not(windows), allow(dead_code))]

mod canal;
mod detectores;
mod estado;
mod fila;
mod navegadores;
mod nucleo;
mod pareamento;
mod plataforma;
mod politica;
mod protocolo;
#[cfg(windows)]
mod win;

pub(crate) fn opcao(argumentos: &[String], nome: &str) -> Option<String> {
    argumentos.iter().position(|a| a == nome).and_then(|i| argumentos.get(i + 1)).cloned()
        .or_else(|| argumentos.iter().find_map(|a| a.strip_prefix(&format!("{nome}=")).map(str::to_string)))
}

/// `--laboratorio` e `--pc`: o lugar da máquina na planta do laboratório.
pub(crate) fn local_das_opcoes(argumentos: &[String]) -> Result<Option<estado::Local>, String> {
    estado::Local::das_opcoes(opcao(argumentos, "--laboratorio").as_deref(), opcao(argumentos, "--pc").as_deref())
}

fn principal() -> Result<(), String> {
    let argumentos: Vec<String> = std::env::args().skip(1).collect();
    match argumentos.first().map(String::as_str) {
        Some("--versao") | Some("--version") | Some("-V") => {
            println!("atalaia-agente {} ({})", nucleo::VERSAO, std::env::consts::OS);
            Ok(())
        }
        Some("configurar") => {
            let codigo = opcao(&argumentos, "--codigo").ok_or("faltou --codigo ATL1-...")?;
            let cfg = estado::configurar(&codigo, opcao(&argumentos, "--painel").as_deref(), local_das_opcoes(&argumentos)?)?;
            let lugar = cfg.local.as_ref().map_or("sem lugar".to_string(), |l| format!("{}, PC {}", l.laboratorio, l.pc));
            println!("Agente configurado. Painel: {}, porta {}. Lugar: {lugar}.",
                     cfg.painel.as_deref().unwrap_or("descoberto na rede local"), cfg.porta);
            Ok(())
        }
        Some("nucleo") => {
            let cfg = estado::Config::carregar()?;
            let nucleo = nucleo::Nucleo::novo(cfg);
            nucleo.rodar()
        }
        Some("estado") => {
            let cfg = estado::Config::carregar()?;
            println!("{}", serde_json::json!({
                "versao": nucleo::VERSAO, "maquina_id": cfg.maquina_id(), "painel": cfg.painel, "porta": cfg.porta,
                "local": cfg.local_valor(), "recursos": protocolo::recursos(),
                "sessao_em_andamento": estado::ler_sessao().is_some(),
                "pulso_nucleo": estado::ler_pulso("nucleo"), "pulso_vigia": estado::ler_pulso("vigia"),
            }));
            Ok(())
        }
        #[cfg(windows)]
        Some(outro) => win::comando(outro, &argumentos),
        #[cfg(target_os = "linux")]
        Some(outro) => plataforma::comando(outro, &argumentos),
        _ => Err("uso: atalaia-agente instalar|desinstalar|estado|configurar|nucleo --console  (veja docs/instalacao.md)".into()),
    }
}

fn main() {
    // Qualquer falha interna fica anotada antes de o processo cair (o serviço é reerguido).
    std::panic::set_hook(Box::new(|falha| {
        estado::registrar(&format!("FALHA INTERNA em {}: {falha}",
                                   std::thread::current().name().unwrap_or("?")));
    }));
    if let Err(erro) = principal() {
        eprintln!("atalaia-agente: {erro}");
        std::process::exit(1);
    }
}
