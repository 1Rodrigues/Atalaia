//! Cenas para capturas de tela: `ATALAIA_CENA=<nome>` abre o app direto em um estado.
//! Nomes: boas-vindas, vazio, painel, miniaturas, selecao, detalhes, detalhes-processos,
//! detalhes-tela, sites, programas, transmitir, mensagem, bloquear, relatorio, demo, toasts, encerrada.

use atalaia_core::{Demo, ModoTransmissao, Sala};
use chrono::Duration;
use slint::ComponentHandle;

use crate::{App, Estado, Sessao};

/// Avança a simulação `passos` segundos, envelhecendo os horários para que
/// o feed e a taxa de alertas pareçam uma sessão que já estava rodando.
fn avancar(sala: &mut Sala, passos: u32) {
    let um = Duration::seconds(1);
    for _ in 0..passos {
        for e in &mut sala.eventos {
            e.hora -= um;
        }
        for m in &mut sala.maquinas {
            if let Some(h) = &mut m.entrou_em {
                *h -= um;
            }
        }
        if let Some(h) = &mut sala.inicio {
            *h -= um;
        }
        sala.passo();
    }
}

fn ocupados(sala: &Sala) -> Vec<usize> {
    (0..sala.maquinas.len()).filter(|i| sala.maquinas[*i].aluno.is_some() && sala.maquinas[*i].online).collect()
}

pub fn montar(ui: &App, e: &mut Estado, cena: &str) {
    let s = ui.global::<Sessao>();
    if cena == "boas-vindas" {
        return;
    }
    e.abrir_turma(ui, 0);
    if cena == "vazio" {
        return;
    }

    let mut novos = Vec::new();
    let mut destaque = 0;
    if let Some(sala) = &mut e.sala {
        sala.iniciar();
        avancar(sala, 90);
        let livres = ocupados(sala);
        if let Some(&a) = livres.get(7) {
            destaque = a;
            sala.demo(Demo::Usb, Some(a));
            novos.extend(sala.demo(Demo::SiteIa, Some(a)));
        }
        if let Some(&a) = livres.get(15) {
            novos.extend(sala.demo(Demo::ProgramaMensagem, Some(a)));
        }
        if let Some(&a) = livres.get(22) {
            novos.extend(sala.demo(Demo::ExtensaoIde, Some(a)));
        }
    }

    match cena {
        "miniaturas" => {
            s.set_modo(1);
            if let Some(sala) = &mut e.sala {
                let o = ocupados(sala);
                let bloquear: Vec<usize> = o.iter().copied().skip(3).take(2).collect();
                sala.bloquear_telas(&bloquear, true);
                let transmitir: Vec<usize> = o.iter().copied().skip(26).take(3).collect();
                sala.iniciar_transmissao(&transmitir, ModoTransmissao::Janela);
            }
        }
        "selecao" => {
            if let Some(sala) = &mut e.sala {
                let o = ocupados(sala);
                e.v.selecao.extend(o.iter().copied().skip(2).take(4));
                sala.iniciar_transmissao(&o, ModoTransmissao::TelaCheia);
            }
            e.v.busca = "ma".into();
            s.set_busca("ma".into());
        }
        "detalhes" => e.abrir_detalhes(ui, destaque, 0),
        "detalhes-processos" => e.abrir_detalhes(ui, destaque, 1),
        "detalhes-tela" => e.abrir_detalhes(ui, destaque, 2),
        "sites" => e.abrir_modal(ui, 2),
        "programas" => e.abrir_modal(ui, 3),
        "transmitir" => {
            if let Some(sala) = &e.sala {
                e.v.selecao.extend(ocupados(sala).into_iter().skip(4).take(3));
            }
            e.abrir_modal(ui, 4);
        }
        "mensagem" => {
            e.abrir_modal(ui, 5);
            s.set_msg_texto("Faltam 10 minutos para o fim da avaliação.".into());
        }
        "bloquear" => e.abrir_modal(ui, 6),
        "relatorio" => e.abrir_modal(ui, 7),
        "demo" => e.abrir_modal(ui, 8),
        "toasts" => {
            e.avisar_eventos(&novos);
            e.info("camera", "Captura salva no histórico", "LAB03-PC08");
        }
        "encerrada" => {
            if let Some(sala) = &mut e.sala {
                sala.encerrar();
            }
        }
        _ => {}
    }
}
