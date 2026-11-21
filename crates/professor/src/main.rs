//! Atalaia — painel do professor (protótipo de interface).
//! Tudo é simulado: cada ação só altera a `Sala` em memória e mostra um toast.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cenas;
mod config;
#[path = "../../../ui/janela.rs"]
mod janela;
mod visao;

slint::include_modules!();

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use atalaia_core::historico::{self, Registro};
use atalaia_core::{exportar, relatorio};
use atalaia_core::{Demo, FaseSessao, ModoTransmissao, Sala, Severidade, TipoEvento, Turma, suap};
use chrono::{Datelike, Local, Timelike};
use slint::{ComponentHandle, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};

use visao::{Modelos, Visao, alvos, atualizar, cod_severidade, turma_ui};

const TOAST_MS: i32 = 4000;
const TOAST_CRITICO_MS: i32 = 7000;
const TOAST_SAIDA_MS: i32 = 400;
const TOAST_PASSO_MS: i32 = 100;
const MAX_TOASTS: usize = 5;

struct Torrada {
    id: i32,
    restante_ms: i32,
    /// `Some` enquanto a animação de saída roda; depois o toast sai da lista.
    saindo_ms: Option<i32>,
}

/// O que um "Desfazer" restaura. A ação já aconteceu; desfazer só a reverte.
enum Desfazer {
    /// Site removido da lista de permitidos, com a posição em que estava.
    Site { pos: usize, dominio: String },
    /// Seleção da grade que foi limpa.
    Selecao(std::collections::BTreeSet<usize>),
    /// Ocorrência marcada como vista.
    Visto { assento: usize, severidade: Severidade },
    /// Configurações antes de "Restaurar padrões".
    Config(config::Prefs),
    /// Avaliação anterior apagada, com a posição em que estava.
    Registro { pos: usize, registro: Registro },
}

/// Segundos que a entrada simulada no SUAP leva.
const ESPERA_SUAP: u8 = 1;
/// Duração da queda de conexão simulada.
const QUEDA_SEG: u32 = 8;

pub struct Estado {
    turmas: Vec<Turma>,
    sala: Option<Sala>,
    v: Visao,
    m: Modelos,
    toasts: Vec<Torrada>, // mais recente primeiro, espelha `m.toasts`
    prox_toast: i32,
    /// Ações que ainda podem ser desfeitas, pelo id do toast que as oferece.
    desfazer: Vec<(i32, Desfazer)>,
    prefs: config::Prefs,
    config_itens: Rc<VecModel<ConfigItem>>,
    /// As configurações mudaram fora de um callback com acesso à janela (desfazer).
    config_pendente: bool,
    /// Toasts de chamado com o botão "Atender": (toast, assento).
    atender: Vec<(i32, usize)>,
    /// Toasts com "Abrir": o arquivo exportado que o botão abre.
    abrir: Vec<(i32, std::path::PathBuf)>,
    /// Avaliações anteriores, da mais recente à mais antiga.
    historico: Vec<Registro>,
    prox_registro: u32,
    /// O histórico mudou fora de um callback com acesso à janela (desfazer).
    historico_pendente: bool,
    /// Modal que volta a abrir quando o atual fecha (ex.: sites abertos pela checagem).
    retorno: Option<i32>,
    /// Segundos até o SUAP "responder" na entrada simulada.
    espera_suap: Option<u8>,
    /// Entrou sem o SUAP: só o nome digitado, nenhuma turma pronta.
    sem_suap: bool,
    /// Nome completo de quem entrou (do SUAP ou digitado).
    professor_nome: String,
    /// Queda de conexão simulada: (segundos sem conexão, segundos até voltar, eventos guardados).
    queda: Option<(u32, u32, Vec<u64>)>,
}

impl Estado {
    /// Empilha um toast (0 info, 1 alerta, 2 crítico).
    fn toast(&mut self, severidade: i32, icone: &str, titulo: &str, corpo: &str) -> i32 {
        self.toast_com_acao(severidade, icone, titulo, corpo, "")
    }

    /// Toast de uma ação que pode ser desfeita: oferece "Desfazer" enquanto estiver na tela.
    fn feito(&mut self, icone: &str, titulo: &str, corpo: &str, desfazer: Desfazer) {
        let id = self.toast_com_acao(0, icone, titulo, corpo, "Desfazer");
        self.desfazer.push((id, desfazer));
    }

    fn toast_com_acao(&mut self, severidade: i32, icone: &str, titulo: &str, corpo: &str, acao: &str) -> i32 {
        let id = self.prox_toast;
        self.prox_toast += 1;
        let escala = match self.prefs.get("duracao_avisos") {
            0 => 0.7,
            2 => 1.8,
            _ => 1.0,
        };
        let vida = ((if severidade >= 2 { TOAST_CRITICO_MS } else { TOAST_MS }) as f32 * escala) as i32;
        self.toasts.insert(0, Torrada { id, restante_ms: vida, saindo_ms: None });
        self.m.toasts.insert(
            0,
            ToastData {
                id,
                title: titulo.into(),
                body: corpo.into(),
                severity: severidade,
                icon: icone.into(),
                leaving: false,
                action: acao.into(),
            },
        );
        let ativos: Vec<i32> = self.toasts.iter().filter(|t| t.saindo_ms.is_none()).map(|t| t.id).collect();
        for id in ativos.into_iter().skip(MAX_TOASTS) {
            self.dispensar(id);
        }
        id
    }

    /// Reverte a ação ligada ao toast `id` (ou a mais recente, com `None`) e tira o toast.
    fn desfazer(&mut self, id: Option<i32>) {
        let pos = match id {
            Some(id) => self.desfazer.iter().position(|(t, _)| *t == id),
            None => self.desfazer.len().checked_sub(1),
        };
        let Some(pos) = pos else { return };
        let (toast, acao) = self.desfazer.remove(pos);
        self.dispensar(toast);
        match acao {
            Desfazer::Site { pos, dominio } => {
                if let Some(sala) = &mut self.sala {
                    if !sala.sites_permitidos.contains(&dominio) {
                        let pos = pos.min(sala.sites_permitidos.len());
                        sala.sites_permitidos.insert(pos, dominio);
                    }
                }
            }
            Desfazer::Selecao(sel) => self.v.selecao = sel,
            Desfazer::Visto { assento, severidade } => {
                if let Some(sala) = &mut self.sala {
                    sala.restaurar_pendente(assento, severidade);
                }
            }
            Desfazer::Config(antes) => {
                self.prefs.substituir(&antes);
                self.config_pendente = true;
            }
            Desfazer::Registro { pos, registro } => {
                let pos = pos.min(self.historico.len());
                self.historico.insert(pos, registro);
                self.historico_pendente = true;
            }
        }
    }

    /// Leva as configurações para o tema, a sala e a interface.
    fn aplicar_prefs(&mut self, ui: &App) {
        let p = &self.prefs;
        let tema = ui.global::<Theme>();
        if std::env::var_os("ATALAIA_TEMA").is_none() {
            tema.set_modo(p.get("tema"));
        }
        tema.set_reduzir_movimento(p.liga("reduzir_movimento"));
        let s = ui.global::<Sessao>();
        s.set_pulso_ativo(p.liga("pulso"));
        s.set_captura_ligada(p.liga("captura"));
        s.set_tempo_extra(p.get("tempo_extra"));
        self.v.mostrar_janela = p.liga("janela");
        self.v.captura_ligada = p.liga("captura");
        if let Some(sala) = &mut self.sala {
            sala.detectar = atalaia_core::Detectar {
                usb: p.liga("usb"),
                maquina_virtual: p.liga("vm"),
                extensao_ide: p.liga("ide"),
                colagem: p.liga("colagem"),
            };
        }
    }

    /// Monta as linhas das configurações: a seção atual ou os resultados da busca.
    /// `recriar` troca o modelo inteiro (outra seção, busca, restaurar); sem ele, as linhas
    /// são atualizadas no lugar e o foco do teclado fica onde estava.
    /// Valor mostrado à direita da linha (info) ou no botão (ação), conforme a conta.
    fn texto_config(&self, it: &config::Item) -> String {
        match it.id {
            "professor" => self.professor_nome.clone(),
            "suap" if self.sem_suap => "Sem SUAP".into(),
            "sincronizar" if self.sem_suap => "Entrar com o SUAP".into(),
            _ => config::texto_info(it),
        }
    }

    fn dica_config(&self, it: &config::Item) -> String {
        match it.id {
            "sincronizar" if self.sem_suap => "Sem o SUAP, as turmas não vêm sozinhas.".into(),
            _ => it.dica.into(),
        }
    }

    pub fn config_ui(&mut self, ui: &App, recriar: bool) {
        use config::{SECOES, Tipo};
        let s = ui.global::<Sessao>();
        let busca = s.get_config_busca().to_string();
        let buscando = !busca.trim().is_empty();
        let secao = s.get_config_secao().clamp(0, SECOES.len() as i32 - 1) as usize;
        let itens: Vec<&config::Item> = if buscando {
            config::buscar(&busca, visao::normalizar)
        } else {
            config::ITENS.iter().filter(|i| i.secao == secao).collect()
        };
        let grupo_de = |it: &config::Item| if buscando { SECOES[it.secao].titulo } else { it.grupo };
        let com_turma = self.sala.is_some();
        let linhas: Vec<ConfigItem> = itens
            .iter()
            .enumerate()
            .map(|(i, it)| {
                let g = grupo_de(it);
                let primeiro = i == 0 || grupo_de(itens[i - 1]) != g;
                let ultimo = i + 1 == itens.len() || grupo_de(itens[i + 1]) != g;
                let precisa_turma = matches!(it.id, "sites" | "programas");
                let (min, max, passo, unidade) = it.faixa;
                ConfigItem {
                    id: it.id.into(),
                    titulo: it.titulo.into(),
                    descricao: if precisa_turma && !com_turma { "Abra uma turma para editar a lista.".into() } else { it.aviso.into() },
                    dica: self.dica_config(it).into(),
                    tipo: it.tipo as i32,
                    opcoes: ModelRc::new(VecModel::from(it.opcoes.iter().map(|o| SharedString::from(*o)).collect::<Vec<_>>())),
                    valor: if matches!(it.tipo, Tipo::Interruptor | Tipo::Opcoes | Tipo::Passo) { self.prefs.get(it.id) } else { 0 },
                    minimo: min,
                    maximo: max,
                    passo,
                    unidade: unidade.into(),
                    texto: self.texto_config(it).into(),
                    perigo: it.perigo,
                    habilitado: !precisa_turma || com_turma,
                    grupo: if primeiro { g.into() } else { SharedString::new() },
                    posicao: match (primeiro, ultimo) {
                        (true, true) => 0,
                        (true, false) => 1,
                        (false, false) => 2,
                        (false, true) => 3,
                    },
                }
            })
            .collect();
        if recriar {
            self.config_itens = Rc::new(VecModel::from(linhas));
            s.set_config_itens(self.config_itens.clone().into());
        } else {
            visao::sincronizar(&self.config_itens, linhas);
        }
    }

    fn marcar_visto(&mut self, a: usize) {
        let Some(sala) = &mut self.sala else { return };
        if a >= sala.maquinas.len() {
            return;
        }
        if let Some(severidade) = sala.marcar_visto(a) {
            let nome = sala.aluno_do_assento(a).map(|x| x.nome_curto()).unwrap_or_default();
            self.feito("check", "Marcado como visto", &nome, Desfazer::Visto { assento: a, severidade });
        }
    }

    /// Avisa onde o arquivo foi gravado e oferece abrir.
    fn exportado(&mut self, r: std::io::Result<std::path::PathBuf>) {
        match r {
            Ok(caminho) => {
                let nome = caminho.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let pasta = caminho.parent().map(|p| p.display().to_string()).unwrap_or_default();
                let id = self.toast_com_acao(0, "file-down", &format!("{nome} salvo"), &pasta, "Abrir");
                self.abrir.push((id, caminho));
            }
            Err(err) => { self.toast(2, "triangle-alert", "Não foi possível salvar", &err.to_string()); }
        }
    }

    fn info(&mut self, icone: &str, titulo: &str, corpo: &str) {
        self.toast(0, icone, titulo, corpo);
    }

    fn dispensar(&mut self, id: i32) {
        if let Some(i) = self.toasts.iter().position(|t| t.id == id) {
            if self.toasts[i].saindo_ms.is_none() {
                self.toasts[i].saindo_ms = Some(TOAST_SAIDA_MS);
                if let Some(mut d) = self.m.toasts.row_data(i) {
                    d.leaving = true;
                    self.m.toasts.set_row_data(i, d);
                }
            }
        }
    }

    /// Avança o tempo de vida dos toasts; parado enquanto o cursor está sobre a pilha.
    fn passo_toasts(&mut self, pausado: bool) {
        let mut vencidos = Vec::new();
        for t in &mut self.toasts {
            match &mut t.saindo_ms {
                Some(ms) => *ms -= TOAST_PASSO_MS,
                None if !pausado => {
                    t.restante_ms -= TOAST_PASSO_MS;
                    if t.restante_ms <= 0 {
                        vencidos.push(t.id);
                    }
                }
                None => {}
            }
        }
        for id in vencidos {
            self.dispensar(id);
        }
        for i in (0..self.toasts.len()).rev() {
            if self.toasts[i].saindo_ms.is_some_and(|ms| ms <= 0) {
                let id = self.toasts[i].id;
                self.toasts.remove(i);
                self.m.toasts.remove(i);
                // Passou a chance de desfazer: a ação fica valendo.
                self.desfazer.retain(|(t, _)| *t != id);
            }
        }
    }

    /// Toasts para as ocorrências novas (alerta/crítico) vindas do simulador.
    fn avisar_eventos(&mut self, ids: &[u64]) {
        let Some(sala) = &self.sala else { return };
        let minimo = match self.prefs.get("avisos") {
            0 => Severidade::Alerta,
            1 => Severidade::Critico,
            _ => return,
        };
        let novos: Vec<(i32, String, String, String)> = ids
            .iter()
            .filter_map(|id| sala.evento(*id))
            .filter(|e| e.severidade >= minimo)
            .map(|e| (cod_severidade(e.severidade), e.tipo.icone().to_string(), e.titulo.clone(), e.detalhe.clone()))
            .collect();
        // Chamados: um aviso com "Atender" (o "Nenhum" das configurações também cala estes).
        let chamados: Vec<(usize, String, String)> = ids
            .iter()
            .filter_map(|id| sala.evento(*id))
            .filter(|e| e.tipo == TipoEvento::Chamado)
            .filter_map(|e| {
                let a = e.assento?;
                let nome = sala.aluno_do_assento(a).map(|x| x.nome_curto()).unwrap_or_default();
                Some((a, nome, format!("Chamou o professor · {}", sala.assentos[a].pc)))
            })
            .collect();
        let pular = novos.len().saturating_sub(3);
        for (sev, icone, titulo, detalhe) in novos.into_iter().skip(pular) {
            self.toast(sev, &icone, &titulo, &detalhe);
        }
        for (a, titulo, pc) in chamados {
            let id = self.toast_com_acao(0, "hand", &titulo, &pc, "Atender");
            self.atender.push((id, a));
        }
    }

    fn redesenhar(&mut self, ui: &App) {
        if std::mem::take(&mut self.config_pendente) {
            self.aplicar_prefs(ui);
            self.config_ui(ui, true);
        }
        if std::mem::take(&mut self.historico_pendente) {
            self.historico_ui(ui);
        }
        let s = ui.global::<Sessao>();
        s.set_iniciar_com_checagem(self.prefs.liga("revisar_inicio"));
        match &self.queda {
            // Sem conexão, o painel fica parado no último estado recebido.
            Some((seg, _, _)) => {
                s.set_sem_conexao(true);
                s.set_sem_conexao_texto(
                    format!("Tentando reconectar há {seg} s. Os eventos ficam guardados nas máquinas e chegam quando ela voltar.").into(),
                );
            }
            None => {
                s.set_sem_conexao(false);
                if let Some(sala) = &self.sala {
                    atualizar(ui, sala, &mut self.v, &self.m);
                }
            }
        }
        if s.get_modal() == 10 {
            self.checagens(ui);
        }
    }

    /// Avaliações anteriores dentro do prazo de guarda, com o filtro de turma.
    fn historico_ui(&mut self, ui: &App) {
        let s = ui.global::<Sessao>();
        let dias = [30, 90, 365][self.prefs.get("retencao").clamp(0, 2) as usize];
        let hoje = Local::now().date_naive();
        let siglas: Vec<String> = self.turmas.iter().map(|t| t.sigla.clone()).collect();
        let filtro = s.get_historico_filtro().clamp(0, siglas.len() as i32) as usize;
        let mut filtros = vec![SharedString::from("Todas")];
        filtros.extend(siglas.iter().map(|x| SharedString::from(x.as_str())));
        s.set_historico_filtros(ModelRc::new(VecModel::from(filtros)));
        let dia_semana = ["Seg", "Ter", "Qua", "Qui", "Sex", "Sáb", "Dom"];
        let meses = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];
        let linhas: Vec<RegistroData> = self
            .historico
            .iter()
            .filter(|r| (hoje - r.data).num_days() <= dias)
            .filter(|r| filtro == 0 || r.sigla == siglas[filtro - 1])
            .map(|r| RegistroData {
                id: r.id as i32,
                data: if r.data == hoje {
                    "Hoje".into()
                } else {
                    format!("{}, {} {}", dia_semana[r.data.weekday().num_days_from_monday() as usize], r.data.day(), meses[r.data.month0() as usize]).into()
                },
                sigla: r.sigla.as_str().into(),
                disciplina: r.disciplina.as_str().into(),
                detalhe: format!("{} · {}", r.laboratorio, r.horario).into(),
                duracao: format!("{} min", r.duracao_seg / 60).into(),
                presenca: format!("{}/{}", r.presentes, r.matriculados).into(),
                entregas: r.entregas as i32,
                ocorrencias: r.ocorrencias as i32,
                criticas: r.criticas as i32,
                desta_sessao: r.desta_sessao,
            })
            .collect();
        s.set_historico(ModelRc::new(VecModel::from(linhas)));
        s.set_historico_retencao(format!("Apagadas depois de {}.", ["30 dias", "90 dias", "1 ano"][self.prefs.get("retencao").clamp(0, 2) as usize]).into());
    }

    /// O que conferir antes de iniciar: máquinas, listas, detecções e captura.
    fn checagens(&self, ui: &App) {
        let Some(sala) = &self.sala else { return };
        let p = &self.prefs;
        let total = sala.maquinas.len();
        let desligadas: Vec<&str> = (0..total)
            .filter(|&i| !sala.maquinas[i].online)
            .map(|i| sala.assentos[i].pc.rsplit('-').next().unwrap_or(&sala.assentos[i].pc))
            .collect();
        let matriculados = sala.turma.alunos.len();
        let ligadas = total - desligadas.len();
        let ativos = sala.programas.iter().filter(|x| x.ativo).count();
        let deteccoes: Vec<&str> = [("usb", "pendrives"), ("vm", "máquinas virtuais"), ("ide", "extensões de IA"), ("colagem", "texto colado")]
            .into_iter()
            .filter(|(id, _)| p.liga(id))
            .map(|(_, nome)| nome)
            .collect();
        let item = |id: &str, icone: &str, titulo: String, detalhe: String, estado: i32, acao: &str| ChecagemData {
            id: id.into(),
            icone: icone.into(),
            titulo: titulo.into(),
            detalhe: detalhe.into(),
            estado,
            acao: acao.into(),
        };
        let mut v = vec![
            if desligadas.is_empty() {
                item("maquinas", "monitor", format!("{total} máquinas prontas"), "Todas ligadas, com o agente respondendo.".into(), 0, "")
            } else {
                item(
                    "maquinas",
                    "monitor",
                    format!("{ligadas} de {total} máquinas prontas"),
                    format!("Desligadas: {}.{}", desligadas.join(", "), if ligadas < matriculados { " Faltam máquinas para todos os matriculados." } else { "" }),
                    1,
                    "",
                )
            },
            item(
                "sites",
                "globe",
                format!("{} sites permitidos", sala.sites_permitidos.len()),
                sala.sites_permitidos.iter().take(3).cloned().collect::<Vec<_>>().join(", ") + if sala.sites_permitidos.len() > 3 { "…" } else { "" },
                if sala.sites_permitidos.is_empty() { 1 } else { 0 },
                "Editar",
            ),
            item(
                "programas",
                "ban",
                format!("{ativos} programas bloqueados"),
                if sala.bloqueio_ativo { "Fechados assim que abrem.".into() } else { "Bloqueio desligado: as tentativas só ficam registradas.".to_string() },
                if sala.bloqueio_ativo { 0 } else { 1 },
                "Editar",
            ),
        ];
        v.push(if deteccoes.is_empty() {
            item("deteccoes", "scan-eye", "Nenhuma detecção extra".into(), "Só sites, programas e conexão serão observados.".into(), 1, "Configurar")
        } else {
            let mut t = deteccoes.join(", ");
            if let Some(c) = t.get(0..1) {
                t = c.to_uppercase() + &t[1..];
            }
            item("deteccoes", "scan-eye", "Detecções ligadas".into(), format!("{t}."), 0, "Configurar")
        });
        v.push(item(
            "captura",
            "camera",
            if p.liga("captura") { "Captura de tela sob demanda".into() } else { "Captura de tela desligada".into() },
            if p.liga("captura") { "Só quando você pedir, nos detalhes do aluno.".into() } else { "O painel mostra no máximo o título da janela.".into() },
            2,
            "",
        ));
        v.push(item(
            "tempo",
            "timer",
            format!("{} minutos", sala.duracao_min),
            if p.get("ao_acabar") == 1 { "A avaliação encerra sozinha quando o tempo acabar.".into() } else { "Quando o tempo acabar, o painel avisa e você encerra.".into() },
            2,
            "",
        ));
        let atencao = v.iter().filter(|c| c.estado == 1).count();
        let s = ui.global::<Sessao>();
        s.set_checagens(ModelRc::new(VecModel::from(v)));
        s.set_checagens_atencao(atencao as i32);
    }

    /// "Iniciar": abre a checagem ou, se ela estiver desligada, inicia direto.
    fn pedir_inicio(&mut self, ui: &App) {
        if self.sala.as_ref().is_none_or(|s| s.fase != FaseSessao::Preparando) {
            return;
        }
        if self.prefs.liga("revisar_inicio") {
            self.abrir_modal(ui, 10);
        } else {
            self.iniciar_avaliacao(ui);
        }
    }

    fn iniciar_avaliacao(&mut self, ui: &App) {
        if let Some(sala) = &mut self.sala {
            sala.iniciar();
            ui.global::<Sessao>().set_modal(0);
            self.retorno = None;
            self.info("play", "Avaliação iniciada", "Monitoramento ativo em todas as máquinas");
        }
    }

    /// Encerra, guarda nas avaliações anteriores e mostra o resumo.
    fn encerrar_avaliacao(&mut self, ui: &App, automatico: bool) {
        let Some(sala) = &mut self.sala else { return };
        if !matches!(sala.fase, FaseSessao::EmAndamento | FaseSessao::Pausada) {
            return;
        }
        sala.encerrar();
        self.prox_registro += 1;
        let registro = historico::de_sala(sala, self.prox_registro, Local::now());
        self.historico.insert(0, registro);
        self.historico_ui(ui);
        self.retorno = None;
        self.v.detalhe = None;
        ui.global::<Sessao>().set_modal(11);
        if automatico {
            self.info("circle-stop", "Tempo esgotado", "Avaliação encerrada automaticamente");
        }
    }

    /// Abre os detalhes do chamado mais antigo.
    fn proximo_chamado(&mut self, ui: &App) {
        let primeiro = self.sala.as_ref().and_then(|s| s.chamados().first().copied());
        if let Some(a) = primeiro {
            self.abrir_detalhes(ui, a, 0);
        }
    }

    /// Volta para a tela de entrada. Não sai com uma avaliação em andamento.
    fn sair(&mut self, ui: &App) {
        if self.sala.as_ref().is_some_and(|s| matches!(s.fase, FaseSessao::EmAndamento | FaseSessao::Pausada)) {
            self.info("info", "Avaliação em andamento", "Encerre a avaliação antes de sair");
            return;
        }
        self.sala = None;
        self.retorno = None;
        let s = ui.global::<Sessao>();
        s.set_modal(0);
        s.set_login_fase(0);
        s.set_tela(2);
    }

    fn atender(&mut self, a: usize) {
        let Some(sala) = &mut self.sala else { return };
        if sala.atender(a) {
            let nome = sala.aluno_do_assento(a).map(|x| x.nome_curto()).unwrap_or_default();
            self.info("hand", "Chamado atendido", &format!("{nome} vê que você está a caminho"));
        }
        self.atender.retain(|(_, x)| *x != a);
    }

    pub fn abrir_turma(&mut self, ui: &App, indice: usize) {
        let Some(turma) = self.turmas.get(indice).cloned() else { return };
        self.abrir_sala(ui, turma);
    }

    /// Sem o SUAP: abre o laboratório sem turma. Na versão real a lista se forma com quem
    /// entra pela matrícula; no protótipo os alunos simulados vêm da primeira turma fictícia.
    pub fn abrir_sem_turma(&mut self, ui: &App) {
        let alunos = suap::turmas_de_hoje().into_iter().next().map(|t| t.alunos).unwrap_or_default();
        let turma = Turma {
            codigo: String::new(),
            disciplina: "Avaliação sem turma".into(),
            sigla: "LAB".into(),
            curso: "Os alunos entram pela matrícula".into(),
            professor: self.professor_nome.clone(),
            horario: Local::now().format("%H:%M").to_string(),
            laboratorio: suap::LABORATORIO.into(),
            duracao_min: 90,
            alunos,
        };
        self.abrir_sala(ui, turma);
    }

    /// Troca a conta: com o SUAP vêm o nome e as turmas de hoje; sem ele, só o nome digitado.
    fn definir_conta(&mut self, ui: &App, nome: &str, sem_suap: bool) {
        let s = ui.global::<Sessao>();
        self.sem_suap = sem_suap;
        self.professor_nome = nome.to_string();
        self.turmas = if sem_suap { Vec::new() } else { suap::turmas_de_hoje() };
        let primeiro = nome.split_whitespace().next().unwrap_or(nome);
        s.set_professor(format!("Prof. {primeiro}").into());
        s.set_sem_suap(sem_suap);
        s.set_turmas(ModelRc::new(VecModel::from(self.turmas.iter().map(turma_ui).collect::<Vec<_>>())));
    }

    fn abrir_sala(&mut self, ui: &App, turma: Turma) {
        self.sala = Some(Sala::nova(turma));
        self.v = Visao::nova();
        if let Some(sala) = &mut self.sala {
            sala.bloqueio_ativo = self.prefs.liga("bloqueio");
        }
        self.aplicar_prefs(ui);
        let s = ui.global::<Sessao>();
        s.set_busca("".into());
        s.set_filtro_feed(self.prefs.get("filtro"));
        s.set_modal(0);
        s.set_tela(1);
    }

    pub fn abrir_detalhes(&mut self, ui: &App, assento: usize, aba: i32) {
        let ocupado = self.sala.as_ref().is_some_and(|s| assento < s.maquinas.len() && s.maquinas[assento].aluno.is_some());
        if ocupado {
            self.v.detalhe = Some(assento);
            let s = ui.global::<Sessao>();
            self.lembrar_retorno(s.get_modal(), 1);
            s.set_detalhe_aba(aba);
            s.set_modal(1);
        }
    }

    /// Checagem, resumo e avaliações anteriores voltam a abrir depois do modal aberto a partir deles.
    fn lembrar_retorno(&mut self, atual: i32, novo: i32) {
        if matches!(atual, 10..=12) && atual != novo {
            self.retorno = Some(atual);
        }
    }

    pub fn abrir_modal(&mut self, ui: &App, modal: i32) {
        let s = ui.global::<Sessao>();
        self.lembrar_retorno(s.get_modal(), modal);
        if modal == 12 {
            self.historico_ui(ui);
        }
        if modal == 10 {
            self.checagens(ui);
        }
        if modal == 9 {
            s.set_config_busca("".into());
            self.config_ui(ui, true);
        }
        if matches!(modal, 4 | 5 | 6) {
            self.v.msg_unico = None;
            s.set_alvo(if self.v.selecao.is_empty() { 0 } else { 1 });
        }
        if modal == 5 {
            s.set_msg_texto("".into());
        }
        s.set_modal(modal);
    }
}

fn saudacao() -> &'static str {
    match Local::now().hour() {
        5..=11 => "Bom dia",
        12..=17 => "Boa tarde",
        _ => "Boa noite",
    }
}

fn data_de_hoje() -> String {
    let agora = Local::now();
    let dia = ["Segunda-feira", "Terça-feira", "Quarta-feira", "Quinta-feira", "Sexta-feira", "Sábado", "Domingo"]
        [agora.weekday().num_days_from_monday() as usize];
    let mes = [
        "janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro",
        "dezembro",
    ][agora.month0() as usize];
    format!("{dia}, {} de {mes}", agora.day())
}

fn plural(n: usize, um: &str, varios: &str) -> String {
    if n == 1 { format!("1 {um}") } else { format!("{n} {varios}") }
}

fn normalizar_dominio(texto: &str) -> String {
    let t = texto.trim().to_lowercase();
    let t = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://")).unwrap_or(&t);
    t.trim_start_matches("www.").trim_end_matches('/').to_string()
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = App::new()?;
    let s = ui.global::<Sessao>();

    match std::env::var("ATALAIA_TEMA").as_deref() {
        Ok("claro") => ui.global::<Theme>().set_modo(0),
        Ok("escuro") => ui.global::<Theme>().set_modo(1),
        _ => {}
    }

    let turmas = suap::turmas_de_hoje();
    let anteriores = historico::anteriores(&turmas, Local::now().date_naive(), 16);
    let primeiro_nome = suap::PROFESSOR.split_whitespace().next().unwrap_or(suap::PROFESSOR);
    s.set_saudacao(saudacao().into());
    s.set_professor(format!("Prof. {primeiro_nome}").into());
    s.set_data_hoje(data_de_hoje().into());
    s.set_turmas(ModelRc::new(VecModel::from(turmas.iter().map(turma_ui).collect::<Vec<_>>())));

    let estado = Rc::new(RefCell::new(Estado {
        turmas,
        sala: None,
        v: Visao::nova(),
        m: Modelos::novo(&ui),
        toasts: Vec::new(),
        prox_toast: 1,
        desfazer: Vec::new(),
        // As cenas de captura não leem nem gravam as preferências do usuário.
        prefs: config::Prefs::carregar(std::env::var_os("ATALAIA_CENA").is_none()),
        config_itens: Rc::new(VecModel::default()),
        config_pendente: false,
        atender: Vec::new(),
        abrir: Vec::new(),
        historico: anteriores,
        prox_registro: 1000,
        historico_pendente: false,
        retorno: None,
        espera_suap: None,
        sem_suap: false,
        professor_nome: suap::PROFESSOR.to_string(),
        queda: None,
    }));
    {
        let mut e = estado.borrow_mut();
        e.aplicar_prefs(&ui);
    }

    // ---- janela sem moldura
    {
        let f = ui.as_weak();
        ui.on_janela_arrastar(move || { if let Some(u) = f.upgrade() { janela::arrastar(u.window()); } });
        let f = ui.as_weak();
        ui.on_janela_minimizar(move || { if let Some(u) = f.upgrade() { janela::minimizar(u.window()); } });
        let f = ui.as_weak();
        ui.on_janela_maximizar(move || { if let Some(u) = f.upgrade() { janela::alternar_maximizar(u.window()); } });
        let f = ui.as_weak();
        ui.on_janela_fechar(move || { if let Some(u) = f.upgrade() { janela::fechar(u.window()); } });
    }

    // ---- modalidade da última entrada: ações de teclado (Esc, Ctrl+Shift+D, Enter) não animam modais
    {
        use slint::winit_030::winit::event::{ElementState, WindowEvent};
        use slint::winit_030::{EventResult, WinitWindowAccessor};
        let fraco = ui.as_weak();
        ui.window().on_winit_window_event(move |_, evento| {
            let teclado = match evento {
                WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => Some(true),
                WindowEvent::MouseInput { state: ElementState::Pressed, .. } | WindowEvent::Touch(_) => Some(false),
                _ => None,
            };
            if let (Some(teclado), Some(u)) = (teclado, fraco.upgrade()) {
                let s = u.global::<Sessao>();
                if s.get_via_teclado() != teclado {
                    s.set_via_teclado(teclado);
                }
            }
            EventResult::Propagate
        });
    }

    // Liga um callback da interface: `e` é o estado, `u` a janela; redesenha ao final.
    macro_rules! ligar {
        ($metodo:ident, |$e:ident, $u:ident $(, $arg:ident)*| $corpo:block) => {{
            let fraco = ui.as_weak();
            let estado = estado.clone();
            s.$metodo(move |$($arg),*| {
                let Some($u) = fraco.upgrade() else { return };
                let mut guarda = estado.borrow_mut();
                let $e = &mut *guarda;
                $corpo
                $e.redesenhar(&$u);
            });
        }};
    }

    // ---- entrar (SUAP simulado)
    ligar!(on_entrar, |e, u| {
        let s = u.global::<Sessao>();
        // Simulação: matrícula só com dígitos e senha com 4+ caracteres passam.
        let mat = s.get_login_matricula().trim().to_string();
        let ok = !mat.is_empty() && mat.chars().all(|c| c.is_ascii_digit()) && s.get_login_senha().chars().count() >= 4;
        s.set_login_fase(1);
        e.espera_suap = Some(if ok { ESPERA_SUAP } else { ESPERA_SUAP + 100 });
    });
    ligar!(on_entrar_sem_suap, |e, u| {
        let s = u.global::<Sessao>();
        let nome = s.get_login_nome().split_whitespace().collect::<Vec<_>>().join(" ");
        if nome.is_empty() {
            return;
        }
        e.espera_suap = None;
        e.definir_conta(&u, &nome, true);
        s.set_login_fase(0);
        s.set_login_senha("".into());
        s.set_tela(0);
    });
    ligar!(on_abrir_sem_turma, |e, u| { e.abrir_sem_turma(&u); });
    ligar!(on_cancelar_entrada, |e, u| {
        u.global::<Sessao>().set_login_fase(0);
        e.espera_suap = None;
    });
    ligar!(on_sair, |e, u| { e.sair(&u); });

    // ---- navegação
    ligar!(on_escolher_turma, |e, u, i| { e.abrir_turma(&u, i as usize); });
    ligar!(on_trocar_turma, |e, u| {
        let ativa = e.sala.as_ref().is_some_and(|s| matches!(s.fase, FaseSessao::EmAndamento | FaseSessao::Pausada));
        if ativa {
            e.info("info", "Avaliação em andamento", "Encerre a avaliação antes de trocar de turma");
        } else {
            e.sala = None;
            e.retorno = None;
            let s = u.global::<Sessao>();
            s.set_modal(0);
            s.set_tela(0);
        }
    });
    ligar!(on_abrir_modal, |e, u, n| { e.abrir_modal(&u, n); });
    ligar!(on_fechar_modal, |e, u| {
        let s = u.global::<Sessao>();
        // Mensagem aberta a partir dos detalhes volta para os detalhes.
        if s.get_modal() == 5 && e.v.msg_unico.take().is_some() {
            s.set_modal(1);
        } else if let Some(r) = e.retorno.take().filter(|r| *r != s.get_modal()) {
            s.set_modal(r);
        } else {
            s.set_modal(0);
        }
    });

    // ---- sessão
    ligar!(on_iniciar, |e, u| { e.pedir_inicio(&u); });
    ligar!(on_confirmar_inicio, |e, u| { e.iniciar_avaliacao(&u); });
    ligar!(on_checagem_acao, |e, u, id| {
        match id.as_str() {
            "sites" => e.abrir_modal(&u, 2),
            "programas" => e.abrir_modal(&u, 3),
            "deteccoes" => {
                u.global::<Sessao>().set_config_secao(3);
                e.abrir_modal(&u, 9);
            }
            _ => {}
        }
    });
    ligar!(on_pausar, |e, _u| {
        if let Some(sala) = &mut e.sala {
            sala.pausar();
            e.info("pause", "Avaliação pausada", "O cronômetro parou; o monitoramento continua");
        }
    });
    ligar!(on_retomar, |e, _u| {
        if let Some(sala) = &mut e.sala {
            sala.retomar();
            e.info("play", "Avaliação retomada", "");
        }
    });
    ligar!(on_encerrar, |e, u| { e.encerrar_avaliacao(&u, false); });
    ligar!(on_mais_tempo, |e, _u| {
        if let Some(sala) = &mut e.sala {
            let min = e.prefs.get("tempo_extra");
            sala.adicionar_tempo(min as u32);
            e.info("clock-plus", &format!("+{min} minutos"), "Tempo de avaliação estendido");
        }
    });

    // ---- chamados
    ligar!(on_proximo_chamado, |e, u| { e.proximo_chamado(&u); });
    ligar!(on_atender_chamado, |e, _u| {
        if let Some(a) = e.v.detalhe {
            e.atender(a);
        }
    });

    // ---- avaliações anteriores
    ligar!(on_historico_filtrar, |e, u, _i| { e.historico_ui(&u); });
    ligar!(on_historico_exportar, |e, _u, id| {
        if let Some(r) = e.historico.iter().find(|r| r.id == id as u32).cloned() {
            let nome = format!("{} {}", r.sigla, r.data.format("%Y-%m-%d"));
            // A avaliação desta sessão ainda tem os eventos: sai o relatório completo.
            let dados = match &e.sala {
                Some(sala) if r.desta_sessao && sala.turma.sigla == r.sigla => exportar::relatorio_pdf(sala),
                _ => exportar::registro_pdf(&r),
            };
            e.exportado(exportar::gravar(&nome, "pdf", &dados));
        }
    });
    ligar!(on_historico_apagar, |e, u, id| {
        if let Some(pos) = e.historico.iter().position(|r| r.id == id as u32) {
            let registro = e.historico.remove(pos);
            let corpo = format!("{} · {}", registro.sigla, registro.data.format("%d/%m/%Y"));
            e.historico_ui(&u);
            e.feito("trash2", "Avaliação apagada", &corpo, Desfazer::Registro { pos, registro });
        }
    });

    // ---- grade
    ligar!(on_assento_clicado, |e, u, id, multi| {
        let a = id as usize;
        if multi {
            if !e.v.selecao.remove(&a) {
                e.v.selecao.insert(a);
            }
        } else {
            e.abrir_detalhes(&u, a, 0);
        }
    });
    ligar!(on_limpar_selecao, |e, _u| {
        if !e.v.selecao.is_empty() {
            let antes = std::mem::take(&mut e.v.selecao);
            let n = antes.len();
            e.feito("x", "Seleção limpa", &plural(n, "aluno", "alunos"), Desfazer::Selecao(antes));
        }
    });
    ligar!(on_busca_editada, |e, _u, texto| { e.v.busca = texto.to_string(); });

    // ---- feed
    ligar!(on_filtro_feed_mudou, |_e, _u, _i| {});
    ligar!(on_abrir_detalhes, |e, u, a| {
        if a >= 0 {
            e.abrir_detalhes(&u, a as usize, 0);
        }
    });

    // ---- detalhes do aluno
    ligar!(on_marcar_visto, |e, _u| {
        if let Some(a) = e.v.detalhe {
            e.marcar_visto(a);
        }
    });
    ligar!(on_encerrar_processo, |e, _u, pid| {
        if let (Some(sala), Some(a)) = (&mut e.sala, e.v.detalhe) {
            let nome = sala.maquinas[a].processos.iter().find(|p| p.pid == pid as u32).map(|p| p.nome.clone());
            if let Some(nome) = nome {
                sala.encerrar_processo(a, pid as u32);
                let pc = sala.assentos[a].pc.clone();
                e.info("circle-x", &format!("{nome} encerrado"), &pc);
            }
        }
    });
    ligar!(on_capturar_tela, |e, _u| {
        if let (Some(sala), Some(a)) = (&mut e.sala, e.v.detalhe) {
            // Sob demanda e só durante a avaliação (edital, 3.3 b).
            if !e.prefs.liga("captura") || !matches!(sala.fase, FaseSessao::EmAndamento | FaseSessao::Pausada) {
                return;
            }
            sala.capturar_tela(a);
            let (tipo, texto) = visao::tela_atual(sala, a);
            let hora = Local::now().format("%H:%M:%S").to_string();
            e.v.capturas.insert(a, (tipo, texto, hora));
            let pc = sala.assentos[a].pc.clone();
            e.info("camera", "Captura salva no histórico", &pc);
        }
    });
    ligar!(on_mensagem_para_detalhe, |e, u| {
        if let Some(a) = e.v.detalhe {
            e.abrir_modal(&u, 5);
            e.v.msg_unico = Some(a);
        }
    });
    ligar!(on_alternar_bloqueio_detalhe, |e, _u| {
        if let (Some(sala), Some(a)) = (&mut e.sala, e.v.detalhe) {
            let bloquear = !sala.maquinas[a].bloqueada;
            sala.bloquear_telas(&[a], bloquear);
            let nome = sala.aluno_do_assento(a).map(|x| x.nome_curto()).unwrap_or_default();
            if bloquear {
                e.info("lock", "Tela bloqueada", &nome);
            } else {
                e.info("lock-open", "Tela desbloqueada", &nome);
            }
        }
    });

    // ---- sites permitidos
    ligar!(on_adicionar_site, |e, _u, texto| {
        let dominio = normalizar_dominio(&texto);
        if let Some(sala) = &mut e.sala {
            if dominio.is_empty() {
            } else if sala.sites_permitidos.contains(&dominio) {
                e.info("info", "Esse site já está na lista", &dominio);
            } else {
                sala.sites_permitidos.push(dominio.clone());
                e.info("globe", "Site permitido", &dominio);
            }
        }
    });
    ligar!(on_remover_site, |e, _u, dominio| {
        if let Some(sala) = &mut e.sala {
            if let Some(pos) = sala.sites_permitidos.iter().position(|d| d.as_str() == dominio.as_str()) {
                sala.sites_permitidos.remove(pos);
                e.feito("globe", "Site removido da lista", &dominio, Desfazer::Site { pos, dominio: dominio.to_string() });
            }
        }
    });

    // ---- programas bloqueados
    ligar!(on_alternar_programa, |e, _u, i, ativo| {
        if let Some(p) = e.sala.as_mut().and_then(|s| s.programas.get_mut(i as usize)) {
            p.ativo = ativo;
            let nome = p.nome.clone();
            e.info("ban", &nome, if ativo { "Bloqueio ativado" } else { "Bloqueio desativado" });
        }
    });
    ligar!(on_bloqueio_ativo_mudou, |e, _u, ativo| {
        if let Some(sala) = &mut e.sala {
            sala.bloqueio_ativo = ativo;
            if ativo {
                e.info("zap", "Bloqueio ativo", "Processos da lista são encerrados automaticamente");
            } else {
                e.info("zap", "Bloqueio desativado", "As ocorrências são apenas registradas");
            }
        }
    });

    // ---- transmissão
    ligar!(on_iniciar_transmissao, |e, u| {
        let s = u.global::<Sessao>();
        if let Some(sala) = &mut e.sala {
            let lista = alvos(sala, &e.v, s.get_alvo() == 1);
            if lista.is_empty() {
                e.info("info", "Nenhum aluno para receber a transmissão", "Selecione alunos na grade ou aguarde as entradas");
            } else {
                let modo = if s.get_tx_modo() == 0 { ModoTransmissao::TelaCheia } else { ModoTransmissao::Janela };
                sala.encerrar_transmissao();
                sala.iniciar_transmissao(&lista, modo);
                s.set_modal(0);
                e.info("screen-share", "Transmissão iniciada", &format!("Para {}", plural(lista.len(), "aluno", "alunos")));
            }
        }
    });
    ligar!(on_encerrar_transmissao, |e, _u| {
        if let Some(sala) = &mut e.sala {
            sala.encerrar_transmissao();
            e.info("screen-share-off", "Transmissão encerrada", "");
        }
    });

    // ---- mensagem / bloqueio
    ligar!(on_enviar_mensagem, |e, u, texto| {
        let s = u.global::<Sessao>();
        let texto = texto.trim().to_string();
        if let Some(sala) = &mut e.sala {
            let lista = match e.v.msg_unico {
                Some(a) => vec![a],
                None => alvos(sala, &e.v, s.get_alvo() == 1),
            };
            if texto.is_empty() {
            } else if lista.is_empty() {
                e.info("info", "Nenhum aluno para receber a mensagem", "Selecione alunos na grade ou aguarde as entradas");
            } else {
                sala.enviar_mensagem(&lista, &texto);
                s.set_modal(if e.v.msg_unico.take().is_some() { 1 } else { 0 });
                s.set_msg_texto("".into());
                e.info("send", "Mensagem enviada", &format!("Para {}", plural(lista.len(), "aluno", "alunos")));
            }
        }
    });
    ligar!(on_bloquear_telas, |e, u, bloquear| {
        let s = u.global::<Sessao>();
        if let Some(sala) = &mut e.sala {
            let lista = alvos(sala, &e.v, s.get_alvo() == 1);
            if lista.is_empty() {
                e.info("info", "Nenhum aluno para bloquear", "Selecione alunos na grade ou aguarde as entradas");
            } else {
                sala.bloquear_telas(&lista, bloquear);
                s.set_modal(0);
                let quantos = plural(lista.len(), "aluno", "alunos");
                if bloquear {
                    e.info("lock", "Telas bloqueadas", &quantos);
                } else {
                    e.info("lock-open", "Telas desbloqueadas", &quantos);
                }
            }
        }
    });

    // ---- relatório
    ligar!(on_relatorio_agrupar, |_e, _u, _i| {});
    ligar!(on_exportar, |e, _u, formato| {
        let Some(sala) = &e.sala else { return };
        let nome = format!("{} {}", sala.turma.sigla, chrono::Local::now().format("%Y-%m-%d %Hh%M"));
        let r = if formato.as_str() == "CSV" {
            // BOM para o Excel reconhecer os acentos.
            let mut b = "\u{feff}".as_bytes().to_vec();
            b.extend(relatorio::csv(sala).into_bytes());
            exportar::gravar(&nome, "csv", &b)
        } else {
            exportar::gravar(&nome, "pdf", &exportar::relatorio_pdf(sala))
        };
        e.exportado(r);
    });

    // ---- demonstração
    ligar!(on_demo, |e, _u, i| {
        let alvo = e.v.selecao.iter().next().copied();
        if let (Some(sala), Some(tipo)) = (&mut e.sala, Demo::TODOS.get(i as usize)) {
            match sala.demo(*tipo, alvo) {
                Some(id) => e.avisar_eventos(&[id]),
                None => e.info("info", "Nenhum aluno na sala", "Inicie a avaliação e aguarde as entradas"),
            }
        }
    });
    ligar!(on_simular_queda, |e, u| {
        if e.sala.is_some() && e.queda.is_none() {
            e.queda = Some((0, QUEDA_SEG, Vec::new()));
            u.global::<Sessao>().set_modal(0);
        }
    });
    ligar!(on_avancar_60, |e, _u| {
        if let Some(sala) = &mut e.sala {
            let ids: Vec<u64> = (0..60).flat_map(|_| sala.passo()).collect();
            e.avisar_eventos(&ids);
            e.info("timer", "Simulação avançada em 60 s", "");
        }
    });

    // ---- toasts
    ligar!(on_dispensar_toast, |e, _u, id| { e.dispensar(id); });
    // ---- configurações
    ligar!(on_config_buscar, |e, u, _t| { e.config_ui(&u, true); });
    ligar!(on_config_ir, |e, u, i| {
        let s = u.global::<Sessao>();
        s.set_config_secao(i);
        s.set_config_busca("".into());
        e.config_ui(&u, true);
    });
    ligar!(on_config_mudar, |e, u, id, valor| {
        if e.prefs.set(&id, valor) {
            e.aplicar_prefs(&u);
        }
        e.config_ui(&u, false);
    });
    ligar!(on_config_acao, |e, u, id| {
        match id.as_str() {
            "sites" | "programas" if e.sala.is_some() => {
                e.abrir_modal(&u, if id == "sites" { 2 } else { 3 });
            }
            "sincronizar" if e.sem_suap => {
                e.sair(&u);
                u.global::<Sessao>().set_login_modo(0);
            }
            "sobre" => {
                e.abrir_modal(&u, 13);
            }
            "sincronizar" => {
                let n = e.turmas.len();
                e.info("rotate-ccw", "Turmas sincronizadas", &format!("{n} turmas hoje no SUAP"));
            }
            "apagar" => {
                e.historico.retain(|r| r.desta_sessao);
                e.historico_ui(&u);
                e.info("trash2", "Dados apagados", "Relatórios e capturas removidos deste computador");
            }
            "sair" => {
                e.sair(&u);
            }
            "restaurar" => {
                let antes = e.prefs.clone();
                e.prefs.restaurar();
                e.aplicar_prefs(&u);
                e.config_ui(&u, true);
                e.feito("rotate-ccw", "Configurações restauradas", "Todas as opções voltaram ao padrão", Desfazer::Config(antes));
            }
            _ => {}
        }
    });
    ligar!(on_acao_toast, |e, u, id| {
        if let Some(pos) = e.abrir.iter().position(|(t, _)| *t == id) {
            let (toast, caminho) = e.abrir.remove(pos);
            e.dispensar(toast);
            exportar::abrir(&caminho);
            return;
        }
        match e.atender.iter().position(|(t, _)| *t == id) {
            Some(pos) => {
                let (toast, a) = e.atender.remove(pos);
                e.dispensar(toast);
                e.atender(a);
                e.abrir_detalhes(&u, a, 0);
            }
            None => e.desfazer(Some(id)),
        }
    });
    ligar!(on_desfazer, |e, _u| { e.desfazer(None); });

    // ---- cena inicial (capturas de tela) ou boas-vindas
    if let Ok(cena) = std::env::var("ATALAIA_CENA") {
        let mut e = estado.borrow_mut();
        cenas::montar(&ui, &mut e, &cena);
        e.redesenhar(&ui);
    }

    // ---- simulação: um passo por segundo
    let simulador = Timer::default();
    {
        let fraco = ui.as_weak();
        let estado = estado.clone();
        simulador.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            let Some(u) = fraco.upgrade() else { return };
            let mut e = estado.borrow_mut();
            // Entrada simulada: o SUAP "responde" depois de alguns segundos.
            if let Some(n) = e.espera_suap {
                if n == 101 {
                    // Credenciais recusadas: a senha sai, a matrícula fica.
                    e.espera_suap = None;
                    let s = u.global::<Sessao>();
                    s.set_login_fase(2);
                    s.set_login_senha("".into());
                } else if n <= 1 {
                    e.espera_suap = None;
                    e.definir_conta(&u, suap::PROFESSOR, false);
                    let s = u.global::<Sessao>();
                    s.set_login_fase(0);
                    s.set_login_senha("".into());
                    s.set_tela(0);
                } else {
                    e.espera_suap = Some(n - 1);
                }
            }
            let Some(sala) = &mut e.sala else { return };
            let ids = sala.passo();
            let esgotou = sala.fase == FaseSessao::EmAndamento && sala.restante_seg() <= 0;
            // Sem conexão: a sala segue, o painel só guarda os eventos até ela voltar.
            if let Some((seg, resta, guardados)) = &mut e.queda {
                *seg += 1;
                guardados.extend(ids);
                if *resta > 1 {
                    *resta -= 1;
                    e.redesenhar(&u);
                    return;
                }
                let guardados = e.queda.take().map(|q| q.2).unwrap_or_default();
                e.info("wifi", "Conexão restabelecida", &format!("{} sincronizados", plural(guardados.len(), "evento", "eventos")));
                e.avisar_eventos(&guardados);
            } else {
                e.avisar_eventos(&ids);
            }
            if esgotou && e.prefs.get("ao_acabar") == 1 {
                e.encerrar_avaliacao(&u, true);
            }
            e.redesenhar(&u);
        });
    }

    // ---- tempo de vida dos toasts
    let relogio_toasts = Timer::default();
    {
        let fraco = ui.as_weak();
        let estado = estado.clone();
        relogio_toasts.start(TimerMode::Repeated, Duration::from_millis(TOAST_PASSO_MS as u64), move || {
            let Some(u) = fraco.upgrade() else { return };
            let mut e = estado.borrow_mut();
            if !e.toasts.is_empty() {
                e.passo_toasts(u.global::<Sessao>().get_toasts_hover());
            }
        });
    }

    ui.run()
}
