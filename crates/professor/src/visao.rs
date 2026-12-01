//! Converte o estado da `Sala` (núcleo) nos modelos que a interface Slint consome.

use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use atalaia_core::relatorio::{self, Agrupamento};
use atalaia_core::{
    Demo, Evento, FaseSessao, Lado, ModoTransmissao, Sala, Severidade, Status, Tela, TipoEvento,
    Turma, suap,
};
use slint::{Color, ComponentHandle, Image, Model, ModelRc, SharedString, VecModel};

use crate::janela;
use crate::{
    AbaData, App, BasicoData, CapturaData, CategoriaData, DemoData, EventoData, FaltaData, LabData,
    LugarData, PendenciaData, PresetData, ProcessoData, ProgramaData, ResumoData, SeatData, Sessao,
    ToastData, TurmaData, VisitaData,
};

thread_local! {
    static MARCAS: HashMap<&'static str, Image> = [
        ("amp", include_bytes!("../../../ui/marcas/amp.svg").as_slice()),
        ("anydesk", include_bytes!("../../../ui/marcas/anydesk.svg").as_slice()),
        ("chromeremotedesktop", include_bytes!("../../../ui/marcas/chromeremotedesktop.svg").as_slice()),
        ("claude", include_bytes!("../../../ui/marcas/claude.svg").as_slice()),
        ("claudecode", include_bytes!("../../../ui/marcas/claudecode.svg").as_slice()),
        ("cline", include_bytes!("../../../ui/marcas/cline.svg").as_slice()),
        ("codesandbox", include_bytes!("../../../ui/marcas/codesandbox.svg").as_slice()),
        ("cursor", include_bytes!("../../../ui/marcas/cursor.svg").as_slice()),
        ("deepseek", include_bytes!("../../../ui/marcas/deepseek.svg").as_slice()),
        ("discord", include_bytes!("../../../ui/marcas/discord.svg").as_slice()),
        ("duckai", include_bytes!("../../../ui/marcas/duckai.svg").as_slice()),
        ("element", include_bytes!("../../../ui/marcas/element.svg").as_slice()),
        ("geminiassist", include_bytes!("../../../ui/marcas/geminiassist.svg").as_slice()),
        ("geminicli", include_bytes!("../../../ui/marcas/geminicli.svg").as_slice()),
        ("githubcopilot", include_bytes!("../../../ui/marcas/githubcopilot.svg").as_slice()),
        ("googlegemini", include_bytes!("../../../ui/marcas/googlegemini.svg").as_slice()),
        ("huggingface", include_bytes!("../../../ui/marcas/huggingface.svg").as_slice()),
        ("jetbrains", include_bytes!("../../../ui/marcas/jetbrains.svg").as_slice()),
        ("kde", include_bytes!("../../../ui/marcas/kde.svg").as_slice()),
        ("kimi", include_bytes!("../../../ui/marcas/kimi.svg").as_slice()),
        ("lmstudio", include_bytes!("../../../ui/marcas/lmstudio.svg").as_slice()),
        ("messenger", include_bytes!("../../../ui/marcas/messenger.svg").as_slice()),
        ("meta", include_bytes!("../../../ui/marcas/meta.svg").as_slice()),
        ("mistralai", include_bytes!("../../../ui/marcas/mistralai.svg").as_slice()),
        ("monica", include_bytes!("../../../ui/marcas/monica.svg").as_slice()),
        ("ollama", include_bytes!("../../../ui/marcas/ollama.svg").as_slice()),
        ("opencode", include_bytes!("../../../ui/marcas/opencode.svg").as_slice()),
        ("openrouter", include_bytes!("../../../ui/marcas/openrouter.svg").as_slice()),
        ("perplexity", include_bytes!("../../../ui/marcas/perplexity.svg").as_slice()),
        ("pi", include_bytes!("../../../ui/marcas/pi.svg").as_slice()),
        ("poe", include_bytes!("../../../ui/marcas/poe.svg").as_slice()),
        ("qemu", include_bytes!("../../../ui/marcas/qemu.svg").as_slice()),
        ("qwen", include_bytes!("../../../ui/marcas/qwen.svg").as_slice()),
        ("replicate", include_bytes!("../../../ui/marcas/replicate.svg").as_slice()),
        ("replit", include_bytes!("../../../ui/marcas/replit.svg").as_slice()),
        ("rustdesk", include_bytes!("../../../ui/marcas/rustdesk.svg").as_slice()),
        ("signal", include_bytes!("../../../ui/marcas/signal.svg").as_slice()),
        ("stackblitz", include_bytes!("../../../ui/marcas/stackblitz.svg").as_slice()),
        ("teamviewer", include_bytes!("../../../ui/marcas/teamviewer.svg").as_slice()),
        ("telegram", include_bytes!("../../../ui/marcas/telegram.svg").as_slice()),
        ("thunderbird", include_bytes!("../../../ui/marcas/thunderbird.svg").as_slice()),
        ("trae", include_bytes!("../../../ui/marcas/trae.svg").as_slice()),
        ("v0", include_bytes!("../../../ui/marcas/v0.svg").as_slice()),
        ("virtualbox", include_bytes!("../../../ui/marcas/virtualbox.svg").as_slice()),
        ("vmware", include_bytes!("../../../ui/marcas/vmware.svg").as_slice()),
        ("whatsapp", include_bytes!("../../../ui/marcas/whatsapp.svg").as_slice()),
        ("windsurf", include_bytes!("../../../ui/marcas/windsurf.svg").as_slice()),
        ("wolfram", include_bytes!("../../../ui/marcas/wolfram.svg").as_slice()),
        ("zedindustries", include_bytes!("../../../ui/marcas/zedindustries.svg").as_slice()),
        ("zoom", include_bytes!("../../../ui/marcas/zoom.svg").as_slice()),
    ].into_iter().filter_map(|(id, dados)| Image::load_from_svg_data(dados).ok().map(|imagem| (id, imagem))).collect();
}

fn marca_do_catalogo(id: &str) -> Option<Image> {
    MARCAS.with(|marcas| marcas.get(id).cloned())
}

pub const MAX_FEED: usize = 80;

/// Modelos persistentes: as linhas são atualizadas no lugar para a interface
/// manter as instâncias (e as animações de mudança de status).
pub struct Modelos {
    pub assentos: Rc<VecModel<SeatData>>,
    pub eventos: Rc<VecModel<EventoData>>,
    pub det_eventos: Rc<VecModel<EventoData>>,
    pub det_processos: Rc<VecModel<ProcessoData>>,
    pub det_abas: Rc<VecModel<AbaData>>,
    pub basicos: Rc<VecModel<BasicoData>>,
    pub det_sites: Rc<VecModel<VisitaData>>,
    pub programas: Rc<VecModel<ProgramaData>>,
    pub relatorio: Rc<VecModel<ResumoData>>,
    pub pendencias: Rc<VecModel<PendenciaData>>,
    pub cronometro: Rc<VecModel<SharedString>>,
    pub toasts: Rc<VecModel<ToastData>>,
    pub celulas: Rc<VecModel<i32>>,
    pub faltando: Rc<VecModel<FaltaData>>,
    pub lugares: Rc<VecModel<LugarData>>,
    pub sem_lugar: Rc<VecModel<FaltaData>>,
    pub capturas: Rc<VecModel<CapturaData>>,
}

impl Modelos {
    pub fn novo(ui: &App) -> Self {
        let m = Modelos {
            assentos: Rc::default(),
            eventos: Rc::default(),
            det_eventos: Rc::default(),
            det_processos: Rc::default(),
            det_abas: Rc::default(),
            basicos: Rc::default(),
            det_sites: Rc::default(),
            programas: Rc::default(),
            relatorio: Rc::default(),
            pendencias: Rc::default(),
            cronometro: Rc::default(),
            toasts: Rc::default(),
            celulas: Rc::default(),
            faltando: Rc::default(),
            lugares: Rc::default(),
            sem_lugar: Rc::default(),
            capturas: Rc::default(),
        };
        let s = ui.global::<Sessao>();
        s.set_assentos(m.assentos.clone().into());
        s.set_eventos(m.eventos.clone().into());
        s.set_detalhe_eventos(m.det_eventos.clone().into());
        s.set_detalhe_processos(m.det_processos.clone().into());
        s.set_detalhe_abas(m.det_abas.clone().into());
        s.set_sites_basicos(m.basicos.clone().into());
        s.set_detalhe_sites(m.det_sites.clone().into());
        s.set_programas(m.programas.clone().into());
        s.set_relatorio(m.relatorio.clone().into());
        s.set_resumo_pendencias(m.pendencias.clone().into());
        s.set_cronometro(m.cronometro.clone().into());
        s.set_toasts(m.toasts.clone().into());
        s.set_celulas(m.celulas.clone().into());
        s.set_faltando(m.faltando.clone().into());
        s.set_lugares(m.lugares.clone().into());
        s.set_sem_lugar(m.sem_lugar.clone().into());
        s.set_detalhe_capturas(m.capturas.clone().into());
        s.set_demos(ModelRc::new(VecModel::from(
            Demo::TODOS
                .iter()
                .map(|d| DemoData {
                    rotulo: d.rotulo().into(),
                    icone: icone_demo(*d).into(),
                })
                .collect::<Vec<_>>(),
        )));
        m
    }
}

/// O que o cartão do pedido de volta diz: onde o aluno pede e por que a prova parou.
pub fn texto_do_pedido(p: &atalaia_central::PedidoDeVolta) -> String {
    let onde = if p.de == p.para {
        format!("No mesmo computador ({})", p.para)
    } else {
        format!("No {} · estava no {}", p.para, p.de)
    };
    let mut motivo = p.motivo.clone();
    if let Some(primeira) = motivo.get(..1) {
        motivo = primeira.to_uppercase() + &motivo[1..];
    }
    if p.autorizado {
        return format!(
            "{onde}. Autorizado: a avaliação continua quando o {} reconectar.",
            p.para
        );
    }
    if motivo.is_empty() {
        onde
    } else {
        format!("{onde}. {motivo}.")
    }
}

/// Uma captura de tela nos detalhes do aluno. Ao vivo, `imagem` é o JPEG que o agente mandou
/// (gravado em `arquivo`); na demonstração, a tela simulada (`tela`, `texto`).
#[derive(Clone)]
pub struct Captura {
    pub tela: i32,
    pub texto: String,
    pub hora: String,
    pub imagem: Option<slint::Image>,
    pub arquivo: Option<std::path::PathBuf>,
}

impl Captura {
    pub fn simulada(tela: i32, texto: String, hora: String) -> Captura {
        Captura {
            tela,
            texto,
            hora,
            imagem: None,
            arquivo: None,
        }
    }
}

/// Estado da interface que não pertence à `Sala`.
pub struct Visao {
    pub selecao: BTreeSet<usize>,
    pub busca: String,
    pub detalhe: Option<usize>,
    /// Mensagem aberta a partir dos detalhes: vai só para este assento.
    pub msg_unico: Option<usize>,
    /// Capturas pedidas pelo professor, por assento, da mais recente à mais antiga.
    pub capturas: HashMap<usize, Vec<Captura>>,
    /// Máquina sendo posta em outro lugar da planta: o próximo clique na grade é o destino.
    pub movendo: Option<usize>,
    /// Aluno escolhido no mapa de lugares para mudar de máquina.
    pub lugar_aluno: Option<usize>,
    /// Busca da janela de programas bloqueados.
    pub busca_programas: String,
    /// Configurações que mudam o que a interface recebe.
    pub mostrar_janela: bool,
    pub captura_ligada: bool,
    /// O que o agente da máquina aberta nos detalhes sabe fazer. `None` = demonstração (tudo).
    pub recursos: Option<Vec<String>>,
    /// Pedido de volta à avaliação ligado à máquina aberta nos detalhes (só ao vivo).
    pub pedido: Option<atalaia_central::PedidoDeVolta>,
    status_ant: Vec<i32>,
    /// Planta já enviada à interface (só reenvia quando muda).
    lab_ant: Option<atalaia_core::Laboratorio>,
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
            movendo: None,
            lugar_aluno: None,
            busca_programas: String::new(),
            mostrar_janela: true,
            captura_ligada: true,
            recursos: None,
            pedido: None,
            status_ant: Vec::new(),
            lab_ant: None,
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
        Status::Cancelada => 7,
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
        alunos: t.total_esperado() as i32,
        lista_aberta: t.alunos_esperados.is_some(),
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
            Tela::Navegador { dominio, bloqueado } => {
                (if *bloqueado { 3 } else { 2 }, dominio.clone())
            }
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
    let (app, janela_titulo) =
        if !v.mostrar_janela || !m.online || aluno.is_none() || m.entregou_em.is_some() {
            (0, String::new())
        } else if m.bloqueada {
            Tela::Bloqueada.programa()
        } else if m.recebendo_transmissao {
            Tela::Transmissao.programa()
        } else {
            m.tela.programa()
        };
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
        primeiro_nome: aluno
            .and_then(|x| x.nome.split_whitespace().next())
            .unwrap_or_default()
            .into(),
        iniciais: aluno.map(|x| x.iniciais()).unwrap_or_default().into(),
        tint: aluno
            .map(|x| janela::cor_avatar(x.matiz))
            .unwrap_or_default(),
        matricula: aluno
            .map(|x| x.matricula.clone())
            .unwrap_or_default()
            .into(),
        pc: a.pc.as_str().into(),
        pc_curto: a.pc.rsplit('-').next().unwrap_or(&a.pc).into(),
        status: cod_status(status),
        bloqueada: m.bloqueada,
        transmissao: m.recebendo_transmissao,
        selecionado: v.selecao.contains(&i),
        apagado,
        atrasado: m.atrasado,
        janela: janela_titulo.into(),
        app,
        pulso: v.pulsos.get(i).copied().unwrap_or(0),
        ocorrencias: m.ocorrencias as i32,
        chamando: m.chamou_em.is_some(),
        // Lugar marcado e o aluno ainda não chegou: a máquina mostra quem é esperado ali.
        reservado: match (
            aluno,
            sala.lugares_marcados,
            sala.lugares.get(i).copied().flatten(),
        ) {
            (None, true, Some(esperado)) if m.online && sala.fase != FaseSessao::Encerrada => {
                sala.turma.alunos[esperado].nome_curto().into()
            }
            _ => SharedString::new(),
        },
    }
}

/// Aluno para as listas de quem falta e de quem está sem lugar.
fn falta_ui(sala: &Sala, aluno: usize, lugar: Option<usize>) -> FaltaData {
    let a = &sala.turma.alunos[aluno];
    FaltaData {
        aluno: aluno as i32,
        nome: a.nome.as_str().into(),
        iniciais: a.iniciais().into(),
        matricula: a.matricula.as_str().into(),
        pc: lugar
            .map(|l| {
                sala.assentos[l]
                    .pc
                    .rsplit('-')
                    .next()
                    .unwrap_or(&sala.assentos[l].pc)
                    .to_string()
            })
            .unwrap_or_default()
            .into(),
    }
}

/// Um laboratório para a lista da preparação e para o editor.
/// Posição da mesa para a interface: 0 esquerda, 1 centro, 2 direita.
pub fn mesa_ui(m: atalaia_core::Mesa) -> i32 {
    match m {
        atalaia_core::Mesa::Esquerda => 0,
        atalaia_core::Mesa::Centro => 1,
        atalaia_core::Mesa::Direita => 2,
    }
}

pub fn lab_ui(l: &atalaia_core::Laboratorio) -> LabData {
    LabData {
        id: l.id as i32,
        nome: l.nome.as_str().into(),
        prefixo: l.prefixo.as_str().into(),
        resumo: l.resumo().into(),
        fileiras: l.fileiras as i32,
        esquerda: l.esquerda as i32,
        direita: l.direita as i32,
        maquinas: l.maquinas() as i32,
        // 1 com máquina, 0 lugar sem máquina, 2 não é lugar (o meio do U).
        celulas: ModelRc::new(VecModel::from(
            l.celulas()
                .iter()
                .map(|&c| {
                    if c >= 0 {
                        1
                    } else if c == -1 {
                        0
                    } else {
                        2
                    }
                })
                .collect::<Vec<_>>(),
        )),
        em_u: l.formato == atalaia_core::Formato::U,
        mesa: mesa_ui(l.mesa),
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
    let nome = e
        .assento
        .and_then(|a| sala.aluno_do_assento(a))
        .map(|al| al.nome_curto())
        .unwrap_or_default();
    let acao = if nome.is_empty() {
        String::new()
    } else {
        let resto = e
            .titulo
            .strip_prefix(&format!("{nome} "))
            .unwrap_or(&e.titulo);
        let mut c = resto.chars();
        c.next()
            .map(|p| p.to_uppercase().chain(c).collect())
            .unwrap_or_default()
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
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
    } else {
        format!("{:02}:{:02}", s / 60, s % 60)
    }
}

/// Assentos que recebem uma ação em massa: todos os alunos ou só os selecionados.
/// Quem já terminou fica de fora: o monitoramento daquela máquina foi desligado.
pub fn alvos(sala: &Sala, v: &Visao, so_selecionados: bool) -> Vec<usize> {
    (0..sala.maquinas.len())
        .filter(|i| {
            let m = &sala.maquinas[*i];
            m.aluno.is_some()
                && m.entregou_em.is_none()
                && (!so_selecionados || v.selecao.contains(i))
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
        FaseSessao::Encerrada => (
            relogio(sala.decorrido_seg as i64),
            "de avaliação".to_string(),
        ),
        _ if restante < 0 => (relogio(-restante), "além do tempo previsto".to_string()),
        FaseSessao::Pausada => (relogio(restante), "pausado".to_string()),
        FaseSessao::EmAndamento => (relogio(restante), format!("de {} min", sala.duracao_min)),
    };
    sincronizar(
        &m.cronometro,
        texto
            .chars()
            .map(|c| SharedString::from(c.to_string()))
            .collect(),
    );
    s.set_cronometro_legenda(legenda.into());
    s.set_tempo_esgotado(
        restante < 0 && sala.fase != FaseSessao::Encerrada && sala.fase != FaseSessao::Preparando,
    );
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

    // ---- planta do laboratório, lugares e quem falta
    if s.get_lab_fileiras() != sala.lab.fileiras as i32
        || s.get_lab_esquerda() != sala.lab.esquerda as i32
        || s.get_lab_direita() != sala.lab.direita as i32
        || m.celulas.row_count() != sala.lab.fileiras as usize * sala.lab.colunas() as usize
        || v.lab_ant.as_ref() != Some(&sala.lab)
    {
        sincronizar(&m.celulas, sala.lab.celulas());
        s.set_lab_fileiras(sala.lab.fileiras as i32);
        s.set_lab_esquerda(sala.lab.esquerda as i32);
        s.set_lab_mesa(mesa_ui(sala.lab.mesa));
        s.set_lab_direita(sala.lab.direita as i32);
        v.lab_ant = Some(sala.lab.clone());
    }
    let faltando: Vec<FaltaData> = sala
        .faltando()
        .into_iter()
        .map(|(a, l)| falta_ui(sala, a, l))
        .collect();
    sincronizar(&m.faltando, faltando);
    s.set_lugares_marcados(sala.lugares_marcados);
    if sala.fase == FaseSessao::Preparando {
        if v.lugar_aluno.is_some_and(|a| a >= sala.turma.alunos.len()) {
            v.lugar_aluno = None;
        }
        let lugares: Vec<LugarData> = (0..sala.assentos.len())
            .map(|i| {
                let esperado = sala.lugares[i];
                LugarData {
                    pc: sala.assentos[i]
                        .pc
                        .rsplit('-')
                        .next()
                        .unwrap_or(&sala.assentos[i].pc)
                        .into(),
                    nome: esperado
                        .map(|a| sala.turma.alunos[a].nome_curto())
                        .unwrap_or_default()
                        .into(),
                    iniciais: esperado
                        .map(|a| sala.turma.alunos[a].iniciais())
                        .unwrap_or_default()
                        .into(),
                    ligada: sala.maquinas[i].online,
                    escolhido: esperado.is_some() && esperado == v.lugar_aluno,
                }
            })
            .collect();
        sincronizar(&m.lugares, lugares);
        let mut sem: Vec<usize> = (0..sala.turma.alunos.len())
            .filter(|&a| sala.lugar_de(a).is_none())
            .collect();
        sem.sort_by_key(|&a| atalaia_core::chave_ordem(&sala.turma.alunos[a].nome));
        s.set_com_lugar((sala.turma.alunos.len() - sem.len()) as i32);
        sincronizar(
            &m.sem_lugar,
            sem.into_iter().map(|a| falta_ui(sala, a, None)).collect(),
        );
        s.set_lugar_aluno(v.lugar_aluno.map(|a| a as i32).unwrap_or(-1));
        s.set_lugar_aluno_sentado(v.lugar_aluno.is_some_and(|a| sala.lugar_de(a).is_some()));
        s.set_prep_duracao(sala.duracao_min as i32);
        let fim = chrono::Local::now() + chrono::Duration::minutes(sala.duracao_min as i64);
        s.set_prep_fim(format!("Se começar agora, termina às {}", fim.format("%H:%M")).into());
    }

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
    s.set_encontrados(if busca.is_empty() {
        -1
    } else {
        encontrados as i32
    });
    s.set_selecionados(v.selecao.len() as i32);
    let contar = |so_sel: bool| {
        let lista = alvos(sala, v, so_sel);
        (
            lista.len() as i32,
            lista
                .iter()
                .filter(|&&a| sala.maquinas[a].bloqueada)
                .count() as i32,
        )
    };
    let ((n_todos, b_todos), (n_sel, b_sel)) = (contar(false), contar(true));
    s.set_alvos_todos(n_todos);
    s.set_bloq_todos(b_todos);
    s.set_alvos_sel(n_sel);
    s.set_bloq_sel(b_sel);
    s.set_ocupados(presentes as i32);

    // ---- feed
    let minimo = match s.get_filtro_feed() {
        1 => Severidade::Alerta,
        2 => Severidade::Critico,
        _ => Severidade::Info,
    };
    let filtrados = sala
        .eventos
        .iter()
        .filter(|e| e.severidade >= minimo)
        .count();
    s.set_total_eventos(filtrados as i32);
    sincronizar(
        &m.eventos,
        sala.eventos
            .iter()
            .rev()
            .filter(|e| e.severidade >= minimo)
            .take(MAX_FEED)
            .map(|e| evento_ui(sala, e))
            .collect(),
    );

    // ---- detalhes
    if let Some(a) = v.detalhe.filter(|a| sala.maquinas[*a].aluno.is_some()) {
        let maq = &sala.maquinas[a];
        let assento = &sala.assentos[a];
        s.set_detalhe(assento_ui(sala, a, v, ""));
        let capturas = v.capturas.get(&a).cloned().unwrap_or_default();
        match capturas.first() {
            Some(c) => {
                s.set_detalhe_captura(true);
                s.set_detalhe_captura_tela(c.tela);
                s.set_detalhe_captura_texto(c.texto.as_str().into());
                s.set_detalhe_captura_hora(c.hora.as_str().into());
            }
            None => s.set_detalhe_captura(false),
        }
        if s.get_detalhe_captura_sel() >= capturas.len() as i32 {
            s.set_detalhe_captura_sel(0);
        }
        sincronizar(
            &m.capturas,
            capturas
                .iter()
                .map(|c| CapturaData {
                    tela: c.tela,
                    texto: c.texto.as_str().into(),
                    hora: c.hora.as_str().into(),
                    real: c.imagem.is_some(),
                    imagem: c.imagem.clone().unwrap_or_default(),
                })
                .collect(),
        );
        let sabe = |recurso: &str| {
            v.recursos
                .as_ref()
                .is_none_or(|r| r.iter().any(|x| x == recurso))
        };
        let em_avaliacao = matches!(sala.fase, FaseSessao::EmAndamento | FaseSessao::Pausada);
        s.set_captura_permitida(v.captura_ligada && em_avaliacao && sabe("captura"));
        s.set_detalhe_pode_mensagem(sabe("mensagem"));
        s.set_detalhe_pode_bloquear(sabe("bloquear_tela"));
        s.set_detalhe_pode_encerrar(sabe("encerrar"));
        let entrada = match maq.entrou_em {
            // O atraso já aparece no estado, ao lado do ponto.
            Some(h) => h.format("%H:%M:%S").to_string(),
            None => "Ainda não entrou".into(),
        };
        s.set_detalhe_entrada(entrada.into());
        s.set_detalhe_origem(maq.nome_origem.as_str().into());
        s.set_detalhe_chamado(
            maq.chamou_em
                .map(|h| format!("Às {} · {}", h.format("%H:%M"), ha_quanto(h)))
                .unwrap_or_default()
                .into(),
        );
        s.set_detalhe_entrega(
            maq.entregou_em
                .map(|h| h.format("%H:%M:%S").to_string())
                .unwrap_or_default()
                .into(),
        );
        s.set_detalhe_cancelada(
            maq.cancelada_em
                .map(|h| h.format("%H:%M:%S").to_string())
                .unwrap_or_default()
                .into(),
        );
        let (pedido, autorizado) = match &v.pedido {
            Some(p) => (texto_do_pedido(p), p.autorizado),
            None => (String::new(), false),
        };
        s.set_detalhe_pedido(pedido.into());
        s.set_detalhe_pedido_autorizado(autorizado);
        let lado = if assento.lado == Lado::Esquerdo {
            "esquerda"
        } else {
            "direita"
        };
        s.set_detalhe_lugar(
            format!("{} · Fileira {}, à {}", assento.pc, assento.fileira, lado).into(),
        );
        let busca = normalizar(s.get_detalhe_busca().trim());
        let contem = |texto: &str| busca.is_empty() || normalizar(texto).contains(&busca);
        sincronizar(
            &m.det_eventos,
            sala.eventos_do_assento(a)
                .map(|e| evento_ui(sala, e))
                .filter(|e| contem(&format!("{} {} {} {}", e.hora, e.titulo, e.acao, e.detalhe)))
                .take(MAX_FEED)
                .collect(),
        );
        sincronizar(
            &m.det_processos,
            maq.processos
                .iter()
                .filter(|p| contem(&format!("{} {} {}", p.nome, p.descricao, p.pid)))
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
        sincronizar(
            &m.det_abas,
            maq.abas
                .iter()
                .filter(|x| contem(&format!("{} {}", x.dominio, x.titulo)))
                .map(|x| AbaData {
                    dominio: x.dominio.as_str().into(),
                    titulo: x.titulo.as_str().into(),
                    bloqueada: x.bloqueada,
                    ativa: x.ativa,
                })
                .collect(),
        );
        // Histórico de sites: sai dos próprios eventos da máquina, do mais recente ao mais antigo.
        sincronizar(
            &m.det_sites,
            sala.eventos_do_assento(a)
                .filter_map(|e| match &e.tipo {
                    TipoEvento::SitePermitido(d) => Some((d, e, true)),
                    TipoEvento::SiteBloqueado(d) => Some((d, e, false)),
                    _ => None,
                })
                .filter(|(d, _, _)| contem(d))
                .take(MAX_FEED)
                .map(|(d, e, permitido)| VisitaData {
                    dominio: d.as_str().into(),
                    titulo: atalaia_core::titulo_do_site(d).into(),
                    hora: e.hora.format("%H:%M").to_string().into(),
                    permitido,
                })
                .collect(),
        );
    }
    s.set_alvo_unico(
        v.msg_unico
            .and_then(|a| sala.aluno_do_assento(a))
            .map(|al| al.nome_curto())
            .unwrap_or_default()
            .into(),
    );

    // ---- sites básicos (quatro grupos: barato refazer)
    sincronizar(
        &m.basicos,
        sala.sites_basicos
            .iter()
            .map(|b| BasicoData {
                nome: b.nome.as_str().into(),
                dominios: b
                    .dominios
                    .iter()
                    .map(|d| d.trim_start_matches('.'))
                    .collect::<Vec<_>>()
                    .join(" · ")
                    .into(),
                ligado: b.ligado,
            })
            .collect(),
    );

    // ---- sites (só refaz quando a lista muda, para não recriar os chips a cada segundo)
    if v.sites_ant.as_ref() != Some(&sala.sites_permitidos) {
        v.sites_ant = Some(sala.sites_permitidos.clone());
        let chips: Vec<SharedString> = sala
            .sites_permitidos
            .iter()
            .map(|x| x.as_str().into())
            .collect();
        s.set_sites(ModelRc::new(VecModel::from(chips)));
        s.set_total_sites(sala.sites_permitidos.len() as i32);
        let presets: Vec<PresetData> = suap::presets_de_sites()
            .into_iter()
            .map(|(rotulo, dominio)| PresetData {
                presente: sala.sites_permitidos.contains(&dominio),
                rotulo: rotulo.into(),
                dominio: dominio.into(),
            })
            .collect();
        s.set_presets(ModelRc::new(VecModel::from(presets)));
    }

    // A busca inclui as formas pelas quais o serviço é detectado.
    let mut anterior = "";
    let busca = normalizar(v.busca_programas.trim());
    sincronizar(
        &m.programas,
        sala.programas
            .iter()
            .enumerate()
            .filter_map(|(i, p)| {
                let item = atalaia_core::catalogo::item_da_regra(&p.executavel);
                let termos = item.into_iter().flat_map(|item| {
                    item.processos
                        .iter()
                        .chain(item.dominios)
                        .chain(item.extensoes)
                });
                if !busca.is_empty()
                    && !normalizar(&format!("{} {} {}", p.nome, p.executavel, p.categoria))
                        .contains(&busca)
                    && !termos
                        .into_iter()
                        .any(|termo| normalizar(termo).contains(&busca))
                {
                    return None;
                }
                let cabecalho = if p.categoria != anterior {
                    p.categoria.clone()
                } else {
                    String::new()
                };
                anterior = &p.categoria;
                let marca = item.and_then(|item| marca_do_catalogo(item.id));
                let (texto, monograma, cor) = match item {
                    Some(item) => {
                        let partes = [
                            (!item.dominios.is_empty()).then_some("Sites"),
                            (!item.processos.is_empty()).then_some("Programas"),
                            (!item.extensoes.is_empty()).then_some("Extensões"),
                        ];
                        let texto = partes.into_iter().flatten().collect::<Vec<_>>().join(" · ");
                        let monograma: String = p
                            .nome
                            .split_whitespace()
                            .take(2)
                            .filter_map(|palavra| palavra.chars().next())
                            .flat_map(char::to_uppercase)
                            .collect();
                        let cor = Color::from_argb_encoded(0xff000000 | item.cor);
                        (texto, monograma, cor)
                    }
                    None => (p.executavel.clone(), String::new(), Color::default()),
                };
                Some(ProgramaData {
                    indice: i as i32,
                    cabecalho: cabecalho.into(),
                    nome: p.nome.as_str().into(),
                    executavel: texto.into(),
                    ativo: p.ativo,
                    removivel: item.is_none(),
                    tem_marca: marca.is_some(),
                    marca: marca.unwrap_or_default(),
                    monograma: monograma.into(),
                    cor,
                })
            })
            .collect(),
    );
    s.set_bloqueio_ativo(sala.bloqueio_ativo);
    s.set_politica_navegador(sala.politica_navegador);
    s.set_internet_livre(sala.internet_livre);
    let mut categorias: Vec<(CategoriaData, Vec<&str>)> = Vec::new();
    for p in &sala.programas {
        match categorias
            .iter_mut()
            .find(|(c, _)| c.nome.as_str() == p.categoria)
        {
            Some((c, nomes)) => {
                c.ligada |= p.ativo;
                nomes.push(&p.nome);
            }
            None => categorias.push((
                CategoriaData {
                    nome: p.categoria.as_str().into(),
                    ligada: p.ativo,
                    itens: SharedString::new(),
                },
                vec![&p.nome],
            )),
        }
    }
    let categorias: Vec<CategoriaData> = categorias
        .into_iter()
        .map(|(mut c, nomes)| {
            c.itens = nomes.join(", ").into();
            c
        })
        .collect();
    s.set_categorias(ModelRc::new(VecModel::from(categorias)));
    s.set_programas_ativos(sala.programas.iter().filter(|p| p.ativo).count() as i32);
    s.set_programas_total(sala.programas.len() as i32);

    // ---- transmissão
    s.set_transmitindo(sala.transmissao.is_some());
    let recebendo = sala
        .maquinas
        .iter()
        .filter(|x| x.recebendo_transmissao)
        .count();
    s.set_tx_rotulo(
        match sala.transmissao {
            Some(ModoTransmissao::TelaCheia) => format!("Ao vivo · {recebendo}"),
            Some(ModoTransmissao::Janela) => format!("Ao vivo · {recebendo}"),
            None => String::new(),
        }
        .into(),
    );

    // ---- mudar máquina de lugar
    s.set_movendo(match v.movendo.filter(|a| *a < sala.assentos.len()) {
        Some(a) => {
            let quem = sala
                .aluno_do_assento(a)
                .map(|x| format!(" de {}", x.nome_curto()))
                .unwrap_or_default();
            format!(
                "Clique no lugar onde está a máquina{quem} (hoje em {})",
                sala.assentos[a].pc
            )
            .into()
        }
        None => SharedString::new(),
    });

    // ---- relatório
    match &sala.lacre {
        Some(l) => {
            s.set_relatorio_registro(if l.integro { "Íntegro" } else { "Alterado" }.into());
            let hash: String = l.hash.chars().take(16).collect();
            s.set_relatorio_registro_detalhe(format!("{} eventos", l.eventos).into());
            s.set_relatorio_registro_hash(hash.into());
            s.set_relatorio_registro_ok(l.integro);
        }
        None => {
            s.set_relatorio_registro(SharedString::new());
            s.set_relatorio_registro_detalhe(SharedString::new());
        }
    }
    let por_aluno = relatorio::resumo(sala, Agrupamento::PorAluno);
    s.set_relatorio_total(por_aluno.iter().map(|l| l.ocorrencias).sum::<u32>() as i32);
    s.set_relatorio_criticos(por_aluno.iter().map(|l| l.criticos).sum::<u32>() as i32);
    s.set_relatorio_envolvidos(por_aluno.iter().filter(|l| l.ocorrencias > 0).count() as i32);
    let linhas = if s.get_relatorio_grupo() == 1 {
        relatorio::resumo(sala, Agrupamento::PorMaquina)
    } else {
        por_aluno
    };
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
        s.set_resumo_criticas(
            suspeitas
                .iter()
                .filter(|e| e.severidade == Severidade::Critico)
                .count() as i32,
        );
        s.set_resumo_duracao(relogio(sala.decorrido_seg as i64).into());
        let fim = sala
            .eventos
            .iter()
            .rev()
            .find(|e| matches!(e.tipo, atalaia_core::TipoEvento::SessaoEncerrada))
            .map(|e| e.hora);
        let horario = match (sala.inicio, fim) {
            (Some(i), Some(f)) => format!(
                "{} · das {} às {}",
                sala.turma.sigla,
                i.format("%H:%M"),
                f.format("%H:%M")
            ),
            _ => sala.turma.sigla.clone(),
        };
        s.set_resumo_horario(horario.into());
        let mut pend: Vec<usize> = (0..sala.maquinas.len())
            .filter(|&i| sala.maquinas[i].pendente.is_some())
            .collect();
        pend.sort_by_key(|&i| std::cmp::Reverse(sala.maquinas[i].pendente));
        sincronizar(
            &m.pendencias,
            pend.into_iter()
                .filter_map(|i| {
                    let al = sala.aluno_do_assento(i)?;
                    let ultima = sala
                        .eventos_do_assento(i)
                        .find(|e| e.severidade > Severidade::Info)
                        .map(|e| evento_ui(sala, e));
                    Some(PendenciaData {
                        assento: i as i32,
                        nome: al.nome_curto().into(),
                        iniciais: al.iniciais().into(),
                        tint: janela::cor_avatar(al.matiz),
                        severidade: cod_severidade(
                            sala.maquinas[i].pendente.unwrap_or(Severidade::Alerta),
                        ),
                        resumo: ultima
                            .map(|e| {
                                format!(
                                    "{} · {}",
                                    e.hora_curta,
                                    if e.acao.is_empty() { e.titulo } else { e.acao }
                                )
                            })
                            .unwrap_or_default()
                            .into(),
                    })
                })
                .collect(),
        );
        let ausentes = sala.ausentes();
        s.set_resumo_ausentes_n(ausentes.len() as i32);
        let resumo = if sala.turma.alunos_esperados.is_some() {
            format!(
                "Sem lista nominal: {} aluno(s) identificado(s), {} esperado(s). Não é possível determinar quem faltou.",
                sala.turma.alunos.len(),
                sala.turma.alunos_esperados.unwrap_or(0)
            )
        } else if ausentes.is_empty() {
            "Todos os matriculados compareceram.".into()
        } else {
            ausentes
                .iter()
                .map(|a| a.nome.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        s.set_resumo_ausentes(resumo.into());
    }

    // ---- demonstração
    let alvo_demo = v.selecao.iter().next().and_then(|a| {
        sala.aluno_do_assento(*a)
            .map(|al| (al.nome_curto(), &sala.assentos[*a].pc))
    });
    s.set_demo_alvo(
        match alvo_demo {
            Some((nome, pc)) => format!("{nome} · {pc}"),
            None => "Um aluno ao acaso".to_string(),
        }
        .into(),
    );
}
