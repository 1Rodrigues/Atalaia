//! Cenas (`ATALAIA_CENA`) para abrir o app direto em um estado e conferir o visual.

use std::rc::Rc;

use atalaia_core::suap;

use crate::{Ctx, Modo};

/// Sessão "em andamento" usada nas cenas: 00:42:13.
const DECORRIDO: u64 = 42 * 60 + 13;

pub fn aplicar(ctx: &Rc<Ctx>, nome: &str) {
    let app = ctx.app();
    let matricula = std::env::var("ATALAIA_MATRICULA")
        .ok()
        .or_else(|| {
            suap::turmas_de_hoje()
                .first()
                .and_then(|t| t.alunos.first().map(|a| a.matricula.clone()))
        })
        .unwrap_or_default();

    match nome {
        "matricula" => return,
        "demo-entrada" => {
            ctx.alternar_demo();
            return;
        }
        "matricula-encontrada" => {
            app.set_matricula(matricula.as_str().into());
            ctx.validar(&matricula);
            return;
        }
        "matricula-invalida" => {
            let invalida = "20251094099999";
            app.set_matricula(invalida.into());
            ctx.validar(invalida);
            return;
        }
        _ => {}
    }

    app.set_matricula(matricula.as_str().into());
    ctx.validar(&matricula);
    if nome == "consentimento" {
        app.set_passo(1);
        return;
    }

    let decorrido = std::env::var("ATALAIA_DECORRIDO")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DECORRIDO);
    ctx.iniciar_sessao(decorrido);
    ctx.mudar_modo(Modo::Pilula);
    match nome {
        "pilula" => {}
        "pilula-expandida" => ctx.expandir(true),
        "chamado" => {
            ctx.alternar_chamado();
            ctx.expandir(true);
        }
        "terminar" => ctx.pedir_termino(),
        "atendido" => ctx.executar("atendido"),
        "terminou" => ctx.terminar(),
        "site-bloqueado" => ctx.executar("site"),
        // O cartão que abre no início da prova: os sites permitidos (fechado e com todos).
        "sites" => ctx.ver_sites(),
        "sites-todos" => {
            ctx.ver_sites();
            app.set_sites_abertos(true);
        }
        "pagina-bloqueio" => ctx.executar("pagina-bloqueio"),
        "mensagem" => ctx.executar("mensagem"),
        "bloqueada" | "transmissao-cheia" | "transmissao-janela" | "encerrada" => {
            ctx.executar(nome)
        }
        "demo" => ctx.alternar_demo(),
        outro => eprintln!("ATALAIA_CENA desconhecida: {outro}"),
    }
}
