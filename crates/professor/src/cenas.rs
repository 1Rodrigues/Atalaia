//! Cenas para capturas de tela: `ATALAIA_CENA=<nome>` abre o app direto em um estado.
//! Nomes: entrar, entrar-aguardando, entrar-erro, boas-vindas, sem-turmas, historico, vazio,
//! painel, chamado, entregas, resumo, sem-conexao, janelas, selecao, detalhes, detalhes-processos,
//! detalhes-tela, detalhes-captura, sites, programas, transmitir, mensagem, bloquear, relatorio, demo, toasts,
//! encerrada, configuracoes, configuracoes-avaliacao, configuracoes-monitoramento, configuracoes-busca,
//! configuracoes-vazia, menu-avaliacao, menu-alunos, menu-ajuda,
//! atividade-alertas, entrar-manual, modo-manual, outra-turma, outra-turma-manual, preparar,
//! preparar-lab, preparar-lugares, preparar-regras, lab-editor, lab-novo, faltando, grade-busca,
//! sobre, sobre-entrar, configuracoes-sobre, configuracoes-sem-suap, relatorio-anterior,
//! relatorio-anterior-aluno, iniciar-confirmar, aluno-cancelado, aluno-cancelado-grade.
//! Pior caso (nomes longos, 42 máquinas em alerta, 500+ eventos): estresse,
//! estresse-detalhes, estresse-relatorio, estresse-toasts, estresse-selecao.

use atalaia_core::{Demo, ModoTransmissao, Sala, Turma};
use chrono::Duration;
use slint::ComponentHandle;

use crate::visao::Captura;
use crate::{App, Estado, Sessao};

/// Avança a simulação `passos` segundos, envelhecendo os horários para que
/// a atividade pareça de uma sessão que já estava rodando.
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
    (0..sala.maquinas.len())
        .filter(|i| sala.maquinas[*i].aluno.is_some() && sala.maquinas[*i].online)
        .collect()
}

/// Turma de pior caso: nomes muito longos, sem espaços, de uma letra, com sufixos.
fn turma_estresse(base: &Turma) -> Turma {
    const NOMES: [&str; 8] = [
        "Maria Antonieta Clementina de Albuquerque Cavalcanti Vasconcelos e Sá Neta",
        "Wolfeschlegelsteinhausenbergerdorff Bartholomew",
        "Ana",
        "Þórgunnur Guðmundsdóttir Sigurðardóttir",
        "João Pedro Francisco de Assis Bragança e Orléans Montenegro Filho",
        "Lu Wu",
        "Chukwuemeka Oluwaseun Adebayo-Okonkwo Nascimento",
        "Francisca Auxiliadora das Graças Bezerra de Menezes Pinheiro Júnior",
    ];
    let mut t = base.clone();
    t.disciplina =
        "Laboratório de Programação Orientada a Objetos e Padrões de Projeto Avançados".into();
    t.sigla = "LPOOPPA".into();
    t.curso = "Tecnologia em Análise e Desenvolvimento de Sistemas para Internet das Coisas".into();
    t.laboratorio = "Laboratório de Informática 03 · Bloco Anexo".into();
    // 46 matriculados: mesmo com as faltas simuladas, as 42 máquinas ficam ocupadas.
    let modelo = t.alunos.clone();
    t.alunos = (0..46)
        .map(|i| {
            let mut a = modelo[i % modelo.len()].clone();
            a.nome = NOMES[i % NOMES.len()].to_string();
            a.matricula = format!("2024109400{:04}", 1000 + i * 37);
            a.matiz = ((i * 47) % 360) as u16;
            a
        })
        .collect();
    t
}

/// Sala lotada, todas as máquinas em alerta/crítico e mais de 500 eventos no feed.
fn montar_estresse(ui: &App, e: &mut Estado, cena: &str) {
    let turma = turma_estresse(&e.turmas[0]);
    e.turmas.push(turma);
    e.abrir_turma(ui, e.turmas.len() - 1);
    ui.global::<Sessao>().set_tela(1);
    let mut novos = Vec::new();
    if let Some(sala) = &mut e.sala {
        for m in &mut sala.maquinas {
            m.online = true;
        }
        sala.iniciar();
        avancar(sala, 80);
        let burlas = [
            Demo::SiteIa,
            Demo::ProgramaMensagem,
            Demo::Usb,
            Demo::ExtensaoIde,
            Demo::MaquinaVirtual,
        ];
        for rodada in 0..12 {
            for a in ocupados(sala) {
                let tipo = burlas[(a + rodada) % burlas.len()];
                novos.extend(sala.demo(tipo, Some(a)));
            }
            avancar(sala, 5);
        }
        // Algumas sem conexão, para o contador e os cartões desconectados.
        for a in [9, 20] {
            sala.demo(Demo::Desconectar, Some(a));
        }
        sala.adicionar_tempo(600);
    }
    match cena {
        "estresse-detalhes" => e.abrir_detalhes(ui, 0, 0),
        "estresse-processos" => e.abrir_detalhes(ui, 0, 1),
        "estresse-relatorio" => e.abrir_modal(ui, 7),
        "estresse-selecao" => {
            if let Some(sala) = &mut e.sala {
                let o = ocupados(sala);
                e.v.selecao.extend(o.iter().copied());
                sala.iniciar_transmissao(&o, ModoTransmissao::TelaCheia);
            }
        }
        "estresse-toasts" => {
            let ultimos: Vec<u64> = novos.iter().rev().take(3).copied().collect();
            e.avisar_eventos(&ultimos);
            e.info(
                "send",
                "Mensagem enviada para todos os alunos presentes no Laboratório de Informática 03",
                "Faltam 10 minutos para o fim da avaliação; salvem o trabalho e confiram o envio no AVA antes de sair.",
            );
        }
        _ => {}
    }
}

pub fn montar(ui: &App, e: &mut Estado, cena: &str) {
    let s = ui.global::<Sessao>();
    match cena {
        "entrar" => return,
        "entrar-aguardando" => return s.set_login_fase(1),
        "entrar-navegador" => return s.set_login_fase(5),
        "entrar-negado" => return s.set_login_fase(6),
        "entrar-erro" => {
            s.set_login_matricula("20231094010".into());
            return s.set_login_fase(2);
        }
        "boas-vindas" => return s.set_tela(0),
        "sobre-entrar" => return s.set_modal(15),
        "configuracoes-sem-suap" => {
            e.entrar_sem_suap(ui, "Ricardo Andrade");
            s.set_config_secao(5);
            return e.abrir_modal(ui, 9);
        }
        "sobre" => {
            s.set_tela(0);
            return e.abrir_modal(ui, 15);
        }
        "configuracoes-sobre" => {
            s.set_tela(0);
            s.set_config_secao(7);
            return e.abrir_modal(ui, 9);
        }
        "sem-turmas" => {
            e.turmas.clear();
            s.set_turmas(slint::ModelRc::default());
            return s.set_tela(0);
        }
        "historico" => {
            s.set_tela(0);
            return e.abrir_modal(ui, 12);
        }
        "entrar-manual" => {
            s.set_login_manual(true);
            return s.set_login_nome("Ricardo Andrade".into());
        }
        "modo-manual" => return e.entrar_sem_suap(ui, "Ricardo Andrade"),
        "outra-turma" => {
            s.set_tela(0);
            return e.abrir_modal(ui, 13);
        }
        "outra-turma-manual" => {
            s.set_tela(0);
            e.abrir_modal(ui, 13);
            s.set_outra_aba(1);
            s.set_manual_sigla("POO".into());
            s.set_manual_disciplina("Programação Orientada a Objetos · segunda chamada".into());
            let lista = "20251094000123  Ana Beatriz Lima\n20251094000456  João Pedro Fernandes\n20251094000789  Maria Eduarda Souza";
            s.set_manual_lista(lista.into());
            return s
                .set_manual_reconhecidos(atalaia_core::suap::ler_lista(lista, "").len() as i32);
        }
        _ => {}
    }
    if cena.starts_with("preparar") || cena.starts_with("lab-") {
        e.abrir_turma(ui, 0);
        s.set_prep_titulo("Prova 2 · Herança e polimorfismo".into());
        if let Some(sala) = &mut e.sala {
            sala.titulo = "Prova 2 · Herança e polimorfismo".into();
        }
        match cena {
            "preparar-lab" => s.set_prep_secao(1),
            "preparar-lugares" => {
                s.set_prep_secao(0);
                if let Some(sala) = &mut e.sala {
                    sala.distribuir(atalaia_core::Distribuicao::Espacada);
                    // Um aluno escolhido para trocar de lugar.
                    e.v.lugar_aluno = sala.lugares.iter().flatten().nth(3).copied();
                }
            }
            "preparar-regras" => s.set_prep_etapa(1),
            "lab-editor" => {
                s.set_prep_secao(1);
                e.editar_lab(ui, 1);
            }
            "lab-novo" => {
                s.set_prep_secao(1);
                e.editar_lab(ui, -1);
            }
            _ => {}
        }
        return;
    }
    if cena.starts_with("estresse") {
        montar_estresse(ui, e, cena);
        return;
    }
    e.abrir_turma(ui, 0);
    s.set_tela(1);
    if cena == "faltando" {
        // Lugares marcados, a turma ainda chegando: as máquinas guardadas mostram quem falta.
        if let Some(sala) = &mut e.sala {
            sala.distribuir(atalaia_core::Distribuicao::Alfabetica);
            sala.iniciar();
            avancar(sala, 6);
        }
        return s.set_ver_faltando(true);
    }
    if cena == "grade-busca" {
        if let Some(sala) = &mut e.sala {
            sala.iniciar();
            avancar(sala, 40);
        }
        s.set_busca("ana".into());
        e.v.busca = "ana".into();
        return;
    }
    if cena == "vazio" {
        return;
    }
    // Sala de espera com o "Iniciar avaliação" já clicado: Confirmar e Cancelar no lugar.
    if cena == "iniciar-confirmar" {
        return e.pedir_inicio(ui);
    }

    let mut novos = Vec::new();
    let mut destaque = 0;
    if let Some(sala) = &mut e.sala {
        sala.iniciar();
        // Cinco minutos de sessão (ou `ATALAIA_MINUTOS`): ocorrências espontâneas na atividade.
        let minutos = std::env::var("ATALAIA_MINUTOS")
            .ok()
            .and_then(|m| m.parse::<u32>().ok())
            .unwrap_or(5);
        avancar(sala, minutos * 60);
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
        "janelas" => {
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
        "chamado" => {
            if let Some(sala) = &mut e.sala {
                let o = ocupados(sala);
                novos.extend(sala.chamar(o[3]));
                novos.extend(sala.chamar(destaque));
            }
            e.avisar_eventos(&novos);
            e.abrir_detalhes(ui, destaque, 0);
        }
        "entregas" | "resumo" => {
            if let Some(sala) = &mut e.sala {
                // Perto do fim: a maioria já avisou que terminou.
                avancar(sala, 70 * 60);
                if cena == "entregas" {
                    let o = ocupados(sala);
                    if let Some(a) = o
                        .iter()
                        .copied()
                        .find(|&a| sala.maquinas[a].entregou_em.is_none())
                    {
                        sala.chamar(a);
                    }
                }
            }
            if cena == "resumo" {
                e.encerrar_avaliacao(ui, false);
            }
        }
        "sem-conexao" => {
            // Primeiro o painel recebe o estado; depois a conexão cai.
            e.redesenhar(ui);
            e.queda = Some((6, 999, Vec::new()));
        }
        "detalhes" => e.abrir_detalhes(ui, destaque, 0),
        // Prova de um aluno cancelada: o cartão desativado e o modal do aluno.
        "aluno-cancelado" | "aluno-cancelado-grade" => {
            if let Some(sala) = &mut e.sala {
                sala.cancelar_prova(destaque);
            }
            if cena == "aluno-cancelado" {
                e.abrir_detalhes(ui, destaque, 0);
            }
        }
        "detalhes-processos" => e.abrir_detalhes(ui, destaque, 1),
        "detalhes-tela" => e.abrir_detalhes(ui, destaque, 2),
        "configuracoes" => e.abrir_modal(ui, 9),
        "atividade-alertas" => ui.global::<Sessao>().set_filtro_feed(1),
        "menu-avaliacao" | "menu-alunos" | "menu-ajuda" => {
            // Abre depois do primeiro quadro, quando a barra de título já existe.
            let fraco = ui.as_weak();
            let alvo = match cena {
                "menu-avaliacao" => 0,
                "menu-alunos" => 1,
                _ => 2,
            };
            slint::Timer::single_shot(std::time::Duration::from_millis(400), move || {
                if let Some(u) = fraco.upgrade() {
                    let s = u.global::<Sessao>();
                    s.set_menu_alvo(alvo);
                    s.set_menu_gatilho(s.get_menu_gatilho() + 1);
                }
            });
        }
        "configuracoes-monitoramento" | "configuracoes-avaliacao" => {
            ui.global::<Sessao>()
                .set_config_secao(if cena.ends_with("monitoramento") {
                    3
                } else {
                    1
                });
            e.abrir_modal(ui, 9);
        }
        "configuracoes-busca" | "configuracoes-vazia" => {
            e.abrir_modal(ui, 9);
            let s = ui.global::<Sessao>();
            s.set_config_busca(
                if cena.ends_with("busca") {
                    "captura"
                } else {
                    "xyz"
                }
                .into(),
            );
            e.config_ui(ui, true);
        }
        "detalhes-captura" => {
            if let Some(sala) = &mut e.sala {
                sala.capturar_tela(destaque);
                let (tipo, texto) = crate::visao::tela_atual(sala, destaque);
                // Três capturas, a mais recente primeiro, para a faixa de miniaturas.
                let agora = chrono::Local::now();
                let hora = |min: i64| {
                    (agora - chrono::Duration::minutes(min))
                        .format("%H:%M:%S")
                        .to_string()
                };
                e.v.capturas.insert(
                    destaque,
                    vec![
                        Captura::simulada(tipo, texto, hora(0)),
                        Captura::simulada(1, "Terminal".into(), hora(6)),
                        Captura::simulada(2, "docs.oracle.com".into(), hora(14)),
                    ],
                );
            }
            e.abrir_detalhes(ui, destaque, 2);
        }
        "sites" => e.abrir_modal(ui, 2),
        "programas" => e.abrir_modal(ui, 3),
        "transmitir" => {
            if let Some(sala) = &e.sala {
                e.v.selecao
                    .extend(ocupados(sala).into_iter().skip(4).take(3));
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
        // O relatório de uma avaliação já guardada, aberto a partir de "Avaliações anteriores".
        "relatorio-anterior" | "relatorio-anterior-aluno" => {
            let Some(sala) = &mut e.sala else { return };
            sala.encerrar();
            let registro = atalaia_core::historico::de_sala(sala, 9_000, chrono::Local::now());
            let id = registro.id;
            e.historico.insert(0, registro);
            s.set_tela(0);
            e.abrir_relatorio_anterior(ui, id);
            if cena == "relatorio-anterior-aluno" {
                e.relatorio_anterior.escolher(ui, 0);
            }
        }
        // Encerrada e com um modal do menu "Avaliação" aberto por cima.
        "encerrada-sites" | "encerrada-programas" => {
            if let Some(sala) = &mut e.sala {
                sala.encerrar();
            }
            e.abrir_modal(ui, if cena == "encerrada-sites" { 2 } else { 3 });
        }
        _ => {}
    }
}
