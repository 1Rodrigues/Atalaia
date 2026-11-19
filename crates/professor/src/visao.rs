//! Converte o estado da `Sala` (núcleo) nos modelos que a interface Slint consome.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use atalaia_core::relatorio::{self, Agrupamento};
use atalaia_core::{Demo, Evento, FaseSessao, Lado, ModoTransmissao, Sala, Severidade, Status, Tela, Turma, suap};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};

use crate::janela;
use crate::{
    App, DemoData, EventoData, PendenciaData, PresetData, ProcessoData, ProgramaData, ResumoData, SeatData,
    Sessao, ToastData, TurmaData,
};

pub const MAX_FEED: usize = 80;

/// Modelos persistentes: as linhas são atualizadas no lugar para a interface
/// manter as instâncias (e as animações de mudança de status).
pub struct Modelos {
    pub assentos: Rc<VecModel<SeatData>>,
    pub eventos: Rc<VecModel<EventoData>>,
    pub det_eventos: Rc<VecModel<EventoData>>,
    pub det_processos: Rc<VecModel<ProcessoData>>,
    pub programas: Rc<VecModel<ProgramaData>>,
    pub relatorio: Rc<VecModel<ResumoData>>,
    pub pendencias: Rc<VecModel<PendenciaData>>,
    pub cronometro: Rc<VecModel<SharedString>>,
    pub toasts: Rc<VecModel<ToastData>>,
}

impl Modelos {
    pub fn novo(ui: &App) -> Self {
        let m = Modelos {
            assentos: Rc::default(),
            eventos: Rc::default(),
            det_eventos: Rc::default(),
            det_processos: Rc::default(),
            programas: Rc::default(),
            relatorio: Rc::default(),
            pendencias: Rc::default(),
            cronometro: Rc::default(),
            toasts: Rc::default(),
        };
        let s = ui.global::<Sessao>();
        s.set_assentos(m.assentos.clone().into());
        s.set_eventos(m.eventos.clone().into());
        s.set_detalhe_eventos(m.det_eventos.clone().into());
        s.set_detalhe_processos(m.det_processos.clone().into());
        s.set_programas(m.programas.clone().into());
        s.set_relatorio(m.relatorio.clone().into());
        s.set_resumo_pendencias(m.pendencias.clone().into());
        s.set_cronometro(m.cronometro.clone().into());
        s.set_toasts(m.toasts.clone().into());
        s.set_demos(ModelRc::new(VecModel::from(
            Demo::TODOS.iter().map(|d| DemoData { rotulo: d.rotulo().into(), icone: icone_demo(*d).into() }).collect::<Vec<_>>(),
        )));
        m
    }
}

/// Estado da interface que não pertence à `Sala`.
pub struct Visao {
    pub selecao: BTreeSet<usize>,
    pub busca: String,
    pub detalhe: Option<usize>,
    /// Mensagem aberta a partir dos detalhes: vai só para este assento.
    pub msg_unico: Option<usize>,
    /// Última captura pedida pelo professor, por assento: (tipo, texto, hora).
    pub capturas: HashMap<usize, (i32, String, String)>,
    /// Configurações que mudam o que a interface recebe.
    pub mostrar_janela: bool,
    pub captura_ligada: bool,
    status_ant: Vec<i32>,
    pulsos: Vec<i32>,
    sites_ant: Option<Vec<String>>,
}

impl Visao {
    pub fn nova() -> Self {
        Visao {
            selecao: BTreeSet::new(),
            busca: String::new(),
            detalhe: None,
            msg_unico: None,
            capturas: HashMap::new(),
            mostrar_janela: true,
            captura_ligada: true,
            status_ant: Vec::new(),
            pulsos: Vec::new(),
            sites_ant: None,
        }
    }
}

fn icone_demo(d: Demo) -> &'static str {
    match d {
        Demo::SiteIa => "globe",
        Demo::ExtensaoIde => "puzzle",
        Demo::ProgramaMensagem => "message-square",
        Demo::EncerrarAgente => "shield-alert",
        Demo::Desconectar => "wifi-off",
        Demo::Usb => "usb",
        Demo::MaquinaVirtual => "cpu",
        Demo::Chamar => "hand",
        Demo::Entregar => "circle-check",
    }
}

pub fn cod_status(s: Status) -> i32 {
    match s {
        Status::Livre => 0,
        Status::Normal => 1,
        Status::Alerta => 2,
        Status::Critico => 3,
        Status::Desconectada => 4,
        Status::Desligada => 5,
        Status::Entregue => 6,
    }
}

pub fn cod_severidade(s: Severidade) -> i32 {
    match s {
        Severidade::Info => 0,
        Severidade::Alerta => 1,
        Severidade::Critico => 2,
    }
}

/// Atualiza um modelo linha a linha, tocando só no que mudou.
pub fn sincronizar<T: Clone + PartialEq + 'static>(m: &VecModel<T>, novo: Vec<T>) {
    let n = m.row_count();
    for (i, v) in novo.iter().enumerate().take(n) {
        if m.row_data(i).as_ref() != Some(v) {
            m.set_row_data(i, v.clone());
        }
    }
    if novo.len() > n {
        for v in &novo[n..] {
            m.push(v.clone());
        }
    } else {
        for _ in novo.len()..n {
            m.remove(m.row_count() - 1);
        }
    }
}

/// Minúsculas sem acento, para a busca.
pub fn normalizar(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'ê' | 'è' | 'ë' => 'e',
            'í' | 'î' | 'ì' | 'ï' => 'i',
            'ó' | 'ô' | 'õ' | 'ò' | 'ö' => 'o',
            'ú' | 'û' | 'ù' | 'ü' => 'u',
            'ç' => 'c',
            o => o,
        })
        .collect()
}

pub fn turma_ui(t: &Turma) -> TurmaData {
    TurmaData {
        sigla: t.sigla.as_str().into(),
        disciplina: t.disciplina.as_str().into(),
        curso: t.curso.as_str().into(),
        horario: t.horario.as_str().into(),
        laboratorio: t.laboratorio.as_str().into(),
        codigo: t.codigo.as_str().into(),
        alunos: t.alunos.len() as i32,
        duracao: format!("{} min", t.duracao_min).into(),
    }
}

/// O que está na tela da máquina agora: (tipo da `TelaSimulada`, texto). Só para capturas.
pub fn tela_atual(sala: &Sala, i: usize) -> (i32, String) {
    let m = &sala.maquinas[i];
    if !m.online {
        (6, String::new())
    } else if m.bloqueada {
        (4, String::new())
    } else if m.recebendo_transmissao {
        (5, String::new())
    } else {
        match &m.tela {
            Tela::Ide { arquivo } => (0, arquivo.clone()),
            Tela::Terminal => (1, String::new()),
            Tela::Navegador { dominio, bloqueado } => (if *bloqueado { 3 } else { 2 }, dominio.clone()),
            Tela::Outra { titulo } => (7, titulo.clone()),
            Tela::Bloqueada => (4, String::new()),
            Tela::Transmissao => (5, String::new()),
            Tela::Desligada => (6, String::new()),
        }
    }
}

fn assento_ui(sala: &Sala, i: usize, v: &Visao, busca: &str) -> SeatData {
    let a = &sala.assentos[i];
    let m = &sala.maquinas[i];
    let aluno = sala.aluno_do_assento(i);
    let status = sala.status(i);
    // Quem terminou não é mais monitorado: nem o título da janela aparece.
    let janela_titulo = if !v.mostrar_janela || !m.online || aluno.is_none() || m.entregou_em.is_some() {
        String::new()
    } else if m.bloqueada {
        Tela::Bloqueada.titulo_janela()
    } else if m.recebendo_transmissao {
        Tela::Transmissao.titulo_janela()
    } else {
        m.tela.titulo_janela()
    };
    let janela_alerta = matches!(m.tela, Tela::Navegador { bloqueado: true, .. }) && !m.bloqueada && !m.recebendo_transmissao;
    let apagado = !busca.is_empty() && {
        let mut alvo = normalizar(&a.pc);
        if let Some(al) = aluno {
            alvo.push(' ');
            alvo.push_str(&normalizar(&al.nome));
            alvo.push(' ');
            alvo.push_str(&al.matricula);
        }
        !alvo.contains(busca)
    };
    SeatData {
        id: i as i32,
        ocupado: aluno.is_some(),
        nome: aluno.map(|x| x.nome_curto()).unwrap_or_default().into(),
        nome_completo: aluno.map(|x| x.nome.clone()).unwrap_or_default().into(),
        iniciais: aluno.map(|x| x.iniciais()).unwrap_or_default().into(),
        tint: aluno.map(|x| janela::cor_avatar(x.matiz)).unwrap_or_default(),
        matricula: aluno.map(|x| x.matricula.clone()).unwrap_or_default().into(),
        pc: a.pc.as_str().into(),
        pc_curto: a.pc.rsplit('-').next().unwrap_or(&a.pc).into(),
        status: cod_status(status),
        bloqueada: m.bloqueada,
        transmissao: m.recebendo_transmissao,
        selecionado: v.selecao.contains(&i),
        apagado,
        atrasado: m.atrasado,
        janela: janela_titulo.into(),
        janela_alerta,
        pulso: v.pulsos.get(i).copied().unwrap_or(0),
        ocorrencias: m.ocorrencias as i32,
        chamando: m.chamou_em.is_some(),
    }
}

/// "agora", "há 3 min", "há 1 h"
pub fn ha_quanto(desde: chrono::DateTime<chrono::Local>) -> String {
    let seg = (chrono::Local::now() - desde).num_seconds().max(0);
    match seg {
        0..=59 => "agora".into(),
        60..=3599 => format!("há {} min", seg / 60),
        _ => format!("há {} h", seg / 3600),
    }
}

pub fn evento_ui(sala: &Sala, e: &Evento) -> EventoData {
    let nome = e.assento.and_then(|a| sala.aluno_do_assento(a)).map(|al| al.nome_curto()).unwrap_or_default();
    let acao = if nome.is_empty() {
        String::new()
    } else {
        let resto = e.titulo.strip_prefix(&format!("{nome} ")).unwrap_or(&e.titulo);
        let mut c = resto.chars();
        c.next().map(|p| p.to_uppercase().chain(c).collect()).unwrap_or_default()
    };
    EventoData {
        nome: nome.into(),
        acao: acao.into(),
        id: e.id as i32,
        assento: e.assento.map(|a| a as i32).unwrap_or(-1),
        severidade: cod_severidade(e.severidade),
        icone: e.tipo.icone().into(),
        titulo: e.titulo.as_str().into(),
        detalhe: e.detalhe.as_str().into(),
        hora: e.hora.format("%H:%M:%S").to_string().into(),
        hora_curta: e.hora.format("%H:%M").to_string().into(),
    }
}

fn relogio(seg: i64) -> String {
    let s = seg.max(0);
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
}

/// Quebra itens em linhas pela largura estimada (o Slint não tem layout com quebra).
fn quebrar<T>(itens: Vec<T>, largura_max: f32, largura: impl Fn(&T) -> f32) -> Vec<Vec<T>> {
    let mut linhas: Vec<Vec<T>> = Vec::new();
    let mut usado = 0.0;
    for item in itens {
        let w = largura(&item) + 8.0;
        if linhas.is_empty() || usado + w > largura_max {
            linhas.push(Vec::new());
            usado = 0.0;
        }
        usado += w;
        linhas.last_mut().unwrap().push(item);
    }
    linhas
}

fn modelo_aninhado<T: Clone + 'static>(linhas: Vec<Vec<T>>) -> ModelRc<ModelRc<T>> {
    ModelRc::new(VecModel::from(linhas.into_iter().map(|l| ModelRc::new(VecModel::from(l))).collect::<Vec<_>>()))
}

/// Assentos que recebem uma ação em massa: todos os alunos ou só os selecionados.
/// Quem já terminou fica de fora: o monitoramento daquela máquina foi desligado.
pub fn alvos(sala: &Sala, v: &Visao, so_selecionados: bool) -> Vec<usize> {
    (0..sala.maquinas.len())
        .filter(|i| {
            let m = &sala.maquinas[*i];
            m.aluno.is_some() && m.entregou_em.is_none() && (!so_selecionados || v.selecao.contains(i))
        })
        .collect()
}

/// Recalcula tudo o que a interface mostra a partir da sala.
pub fn atualizar(ui: &App, sala: &Sala, v: &mut Visao, m: &Modelos) {
    let s = ui.global::<Sessao>();

    // ---- sessão
    s.set_turma(turma_ui(&sala.turma));
    s.set_fase(match sala.fase {
        FaseSessao::Preparando => 0,
        FaseSessao::EmAndamento => 1,
        FaseSessao::Pausada => 2,
        FaseSessao::Encerrada => 3,
    });
    s.set_fase_rotulo(sala.fase.rotulo().into());
    let restante = sala.restante_seg();
    let total = (sala.duracao_min as f32 * 60.0).max(1.0);
    let (texto, legenda) = match sala.fase {
        FaseSessao::Preparando => (relogio(restante), format!("{} min", sala.duracao_min)),
        FaseSessao::Encerrada => (relogio(sala.decorrido_seg as i64), "de avaliação".to_string()),
        _ if restante < 0 => (relogio(-restante), "além do tempo previsto".to_string()),
        FaseSessao::Pausada => (relogio(restante), "pausado".to_string()),
        FaseSessao::EmAndamento => (relogio(restante), format!("de {} min", sala.duracao_min)),
    };
    sincronizar(&m.cronometro, texto.chars().map(|c| SharedString::from(c.to_string())).collect());
    s.set_cronometro_legenda(legenda.into());
    s.set_tempo_esgotado(restante < 0 && sala.fase != FaseSessao::Encerrada && sala.fase != FaseSessao::Preparando);
    s.set_progresso((sala.decorrido_seg as f32 / total).clamp(0.0, 1.0));

    // ---- presença e máquinas
    let (presentes, total_alunos) = sala.presenca();
    s.set_presentes(presentes as i32);
    s.set_total_alunos(total_alunos as i32);
    let (online, alerta, desconectadas) = sala.resumo_maquinas();
    s.set_maq_online(online as i32);
    s.set_maq_alerta(alerta as i32);
    s.set_maq_desconectadas(desconectadas as i32);
    s.set_entregas(sala.entregas() as i32);
    s.set_chamados(sala.chamados().len() as i32);

    // ---- grade (um pulso a cada vez que o status piora para alerta/crítico)
    let n = sala.maquinas.len();
    v.status_ant.resize(n, 0);
    v.pulsos.resize(n, 0);
    for i in 0..n {
        let st = cod_status(sala.status(i));
        let antes = v.status_ant[i];
        if (st == 2 || st == 3) && st != antes && !(antes == 3 && st == 2) {
            v.pulsos[i] += 1;
        }
        v.status_ant[i] = st;
    }
    v.selecao.retain(|i| sala.maquinas[*i].aluno.is_some());
    let busca = normalizar(v.busca.trim());
    let assentos: Vec<SeatData> = (0..n).map(|i| assento_ui(sala, i, v, &busca)).collect();
    let encontrados = assentos.iter().filter(|a| a.ocupado && !a.apagado).count();
    sincronizar(&m.assentos, assentos);
    s.set_encontrados(if busca.is_empty() { -1 } else { encontrados as i32 });
    s.set_selecionados(v.selecao.len() as i32);
    s.set_ocupados(presentes as i32);

    // ---- feed
    let minimo = match s.get_filtro_feed() {
        1 => Severidade::Alerta,
        2 => Severidade::Critico,
        _ => Severidade::Info,
    };
    let filtrados = sala.eventos.iter().filter(|e| e.severidade >= minimo).count();
    s.set_total_eventos(filtrados as i32);
    sincronizar(
        &m.eventos,
        sala.eventos.iter().rev().filter(|e| e.severidade >= minimo).take(MAX_FEED).map(|e| evento_ui(sala, e)).collect(),
    );

    // ---- detalhes
    if let Some(a) = v.detalhe.filter(|a| sala.maquinas[*a].aluno.is_some()) {
        let maq = &sala.maquinas[a];
        let assento = &sala.assentos[a];
        s.set_detalhe(assento_ui(sala, a, v, ""));
        match v.capturas.get(&a) {
            Some((tipo, texto, hora)) => {
                s.set_detalhe_captura(true);
                s.set_detalhe_captura_tela(*tipo);
                s.set_detalhe_captura_texto(texto.as_str().into());
                s.set_detalhe_captura_hora(hora.as_str().into());
            }
            None => s.set_detalhe_captura(false),
        }
        s.set_captura_permitida(v.captura_ligada && matches!(sala.fase, FaseSessao::EmAndamento | FaseSessao::Pausada));
        let entrada = match maq.entrou_em {
            Some(h) if maq.atrasado => format!("{} · atrasado", h.format("%H:%M:%S")),
            Some(h) => h.format("%H:%M:%S").to_string(),
            None => "—".into(),
        };
        s.set_detalhe_entrada(entrada.into());
        s.set_detalhe_chamado(
            maq.chamou_em.map(|h| format!("Às {} · {}", h.format("%H:%M"), ha_quanto(h))).unwrap_or_default().into(),
        );
        s.set_detalhe_entrega(maq.entregou_em.map(|h| h.format("%H:%M:%S").to_string()).unwrap_or_default().into());
        let lado = if assento.lado == Lado::Esquerdo { "lado esquerdo" } else { "lado direito" };
        s.set_detalhe_lugar(format!("{} · fileira {} · {}", assento.pc, assento.fileira, lado).into());
        sincronizar(&m.det_eventos, sala.eventos_do_assento(a).take(MAX_FEED).map(|e| evento_ui(sala, e)).collect());
        sincronizar(
            &m.det_processos,
            maq.processos
                .iter()
                .map(|p| ProcessoData {
                    pid: p.pid as i32,
                    nome: p.nome.as_str().into(),
                    descricao: p.descricao.as_str().into(),
                    memoria: format!("{} MB", p.memoria_mb).into(),
                    suspeito: p.suspeito,
                    protegido: p.nome.starts_with("atalaia"),
                })
                .collect(),
        );
    }
    s.set_alvo_unico(
        v.msg_unico.and_then(|a| sala.aluno_do_assento(a)).map(|al| al.nome_curto()).unwrap_or_default().into(),
    );

    // ---- sites (só refaz quando a lista muda, para não recriar os chips a cada segundo)
    if v.sites_ant.as_ref() != Some(&sala.sites_permitidos) {
        v.sites_ant = Some(sala.sites_permitidos.clone());
        let chips: Vec<SharedString> = sala.sites_permitidos.iter().map(|x| x.as_str().into()).collect();
        s.set_sites(modelo_aninhado(quebrar(chips, 536.0, |t| 44.0 + t.chars().count() as f32 * 7.0)));
        s.set_total_sites(sala.sites_permitidos.len() as i32);
        let presets: Vec<PresetData> = suap::presets_de_sites()
            .into_iter()
            .map(|(rotulo, dominio)| PresetData {
                presente: sala.sites_permitidos.contains(&dominio),
                rotulo: rotulo.into(),
                dominio: dominio.into(),
            })
            .collect();
        s.set_presets(modelo_aninhado(quebrar(presets, 536.0, |p| 44.0 + p.rotulo.chars().count() as f32 * 7.4)));
    }

    // ---- programas
    let mut anterior = "";
    sincronizar(
        &m.programas,
        sala.programas
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let cabecalho = if p.categoria != anterior { p.categoria.to_uppercase() } else { String::new() };
                anterior = &p.categoria;
                ProgramaData {
                    indice: i as i32,
                    cabecalho: cabecalho.into(),
                    nome: p.nome.as_str().into(),
                    executavel: p.executavel.as_str().into(),
                    ativo: p.ativo,
                }
            })
            .collect(),
    );
    s.set_bloqueio_ativo(sala.bloqueio_ativo);

    // ---- transmissão
    s.set_transmitindo(sala.transmissao.is_some());
    let recebendo = sala.maquinas.iter().filter(|x| x.recebendo_transmissao).count();
    s.set_tx_rotulo(
        match sala.transmissao {
            Some(ModoTransmissao::TelaCheia) => format!("Ao vivo · {recebendo}"),
            Some(ModoTransmissao::Janela) => format!("Ao vivo · {recebendo}"),
            None => String::new(),
        }
        .into(),
    );

    // ---- relatório
    let por_aluno = relatorio::resumo(sala, Agrupamento::PorAluno);
    s.set_relatorio_total(por_aluno.iter().map(|l| l.ocorrencias).sum::<u32>() as i32);
    s.set_relatorio_criticos(por_aluno.iter().map(|l| l.criticos).sum::<u32>() as i32);
    s.set_relatorio_envolvidos(por_aluno.iter().filter(|l| l.ocorrencias > 0).count() as i32);
    let linhas = if s.get_relatorio_grupo() == 1 { relatorio::resumo(sala, Agrupamento::PorMaquina) } else { por_aluno };
    sincronizar(
        &m.relatorio,
        linhas
            .into_iter()
            .map(|l| ResumoData {
                assento: l.assento as i32,
                titulo: l.titulo.into(),
                subtitulo: l.subtitulo.into(),
                ocorrencias: l.ocorrencias as i32,
                criticos: l.criticos as i32,
                ultima: l.ultima.into(),
            })
            .collect(),
    );

    // ---- resumo ao encerrar
    if sala.fase == FaseSessao::Encerrada {
        let suspeitas: Vec<&Evento> = sala.eventos.iter().filter(|e| e.tipo.suspeito()).collect();
        s.set_resumo_ocorrencias(suspeitas.len() as i32);
        s.set_resumo_criticas(suspeitas.iter().filter(|e| e.severidade == Severidade::Critico).count() as i32);
        s.set_resumo_duracao(relogio(sala.decorrido_seg as i64).into());
        let fim = sala.eventos.iter().rev().find(|e| matches!(e.tipo, atalaia_core::TipoEvento::SessaoEncerrada)).map(|e| e.hora);
        let horario = match (sala.inicio, fim) {
            (Some(i), Some(f)) => format!("{} · das {} às {}", sala.turma.sigla, i.format("%H:%M"), f.format("%H:%M")),
            _ => sala.turma.sigla.clone(),
        };
        s.set_resumo_horario(horario.into());
        let mut pend: Vec<usize> = (0..sala.maquinas.len()).filter(|&i| sala.maquinas[i].pendente.is_some()).collect();
        pend.sort_by_key(|&i| std::cmp::Reverse(sala.maquinas[i].pendente));
        sincronizar(
            &m.pendencias,
            pend.into_iter()
                .filter_map(|i| {
                    let al = sala.aluno_do_assento(i)?;
                    let ultima = sala.eventos_do_assento(i).find(|e| e.severidade > Severidade::Info).map(|e| evento_ui(sala, e));
                    Some(PendenciaData {
                        assento: i as i32,
                        nome: al.nome_curto().into(),
                        iniciais: al.iniciais().into(),
                        tint: janela::cor_avatar(al.matiz),
                        severidade: cod_severidade(sala.maquinas[i].pendente.unwrap_or(Severidade::Alerta)),
                        resumo: ultima
                            .map(|e| format!("{} · {}", e.hora_curta, if e.acao.is_empty() { e.titulo } else { e.acao }))
                            .unwrap_or_default()
                            .into(),
                    })
                })
                .collect(),
        );
        let ausentes = sala.ausentes();
        s.set_resumo_ausentes_n(ausentes.len() as i32);
        s.set_resumo_ausentes(ausentes.iter().map(|a| a.nome.as_str()).collect::<Vec<_>>().join(", ").into());
    }

    // ---- demonstração
    let alvo_demo = v.selecao.iter().next().and_then(|a| sala.aluno_do_assento(*a).map(|al| (al.nome_curto(), &sala.assentos[*a].pc)));
    s.set_demo_alvo(
        match alvo_demo {
            Some((nome, pc)) => format!("Alvo: {nome} ({pc}), o primeiro selecionado"),
            None => "Alvo: um aluno ao acaso (selecione um na grade para escolher)".to_string(),
        }
        .into(),
    );
}
