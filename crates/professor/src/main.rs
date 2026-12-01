//! Atalaia — painel do professor.
//!
//! A `Sala` é o modelo da tela; com a central ligada (`ao_vivo`), ela mostra as máquinas de
//! verdade, e as avaliações anteriores vêm do banco da central. Turmas, alunos, avaliações
//! anteriores e ocorrências simulados existem só na versão de demonstração (`--features
//! demonstracao`, "Atalaia Demo"), que leva o selo na barra de título.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod acesso;
mod ao_vivo;
#[cfg(feature = "demonstracao")]
mod cenas;
mod config;
mod diarios;
#[path = "../../../ui/janela.rs"]
mod janela;
mod relatorio_anterior;
mod simulacao;
mod visao;

#[path = "../../../ui/renderizador.rs"]
mod renderizador;

slint::include_modules!();

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use atalaia_core::historico::{self, Registro};
use atalaia_core::{
    Demo, Distribuicao, FaseSessao, Formato, Laboratorio, Mesa, ModoTransmissao, Sala, Severidade,
    TipoEvento, Turma, lab, suap,
};
use atalaia_core::{exportar, importar, relatorio};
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
    ocorrencia: Option<(u64, chrono::DateTime<Local>)>,
}

/// O que um "Desfazer" restaura. A ação já aconteceu; desfazer só a reverte.
enum Desfazer {
    /// Site removido da lista de permitidos, com a posição em que estava.
    Site { pos: usize, dominio: String },
    /// Seleção da grade que foi limpa.
    Selecao(std::collections::BTreeSet<usize>),
    /// Ocorrência marcada como vista.
    Visto {
        assento: usize,
        severidade: Severidade,
    },
    /// Configurações antes de "Restaurar padrões".
    Config(config::Prefs),
    /// Avaliação anterior apagada, com a posição em que estava.
    Registro { pos: usize, registro: Registro },
}

/// Versão de demonstração: turmas, alunos, histórico e ocorrências simulados.
const DEMONSTRACAO: bool = cfg!(feature = "demonstracao");

/// Segundos que a entrada simulada no SUAP leva.
const ESPERA_SUAP: u8 = 1;
/// A janela perdeu o foco enquanto esperava o SUAP no navegador (ver o evento `Focused`).
static FOI_AO_NAVEGADOR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A entrada no SUAP de verdade e o registro (sem dados pessoais) do que ele respondeu.
type RespostaSuap = (
    Result<atalaia_suap::Coleta, (atalaia_suap::Falha, Vec<atalaia_suap::Chamada>)>,
    serde_json::Value,
);

/// `ATALAIA_SUAP=simulado` (só na demonstração): a entrada que aceita qualquer matrícula, sem internet.
fn suap_simulado() -> bool {
    DEMONSTRACAO && std::env::var("ATALAIA_SUAP").is_ok_and(|v| v == "simulado")
}

/// Turmas antes de entrar: as de demonstração na versão Demo; na normal, nenhuma (vêm do SUAP
/// ou são criadas à mão).
fn turmas_iniciais() -> Vec<Turma> {
    if DEMONSTRACAO {
        suap::turmas_de_hoje()
    } else {
        Vec::new()
    }
}

/// Avaliações anteriores inventadas, só na versão Demo. As de verdade vêm do banco da central.
fn historico_de_demonstracao(_turmas: &[Turma]) -> Vec<Registro> {
    #[cfg(feature = "demonstracao")]
    return historico::anteriores(_turmas, Local::now().date_naive(), 16);
    #[cfg(not(feature = "demonstracao"))]
    Vec::new()
}

/// Nome do professor antes de entrar: o fictício na demonstração; na normal, vem da entrada.
fn professor_inicial() -> &'static str {
    if DEMONSTRACAO { suap::PROFESSOR } else { "" }
}
/// Duração da queda de conexão simulada.
const QUEDA_SEG: u32 = 8;

pub struct Estado {
    turmas: Vec<Turma>,
    turmas_manuais: config::TurmasManuais,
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
    /// Toasts de pedido de volta à avaliação: (toast, assento dos detalhes, pedido). Sem assento
    /// com o aluno, o botão autoriza direto.
    ver_pedido: Vec<(i32, Option<usize>, String)>,
    /// Toasts com "Abrir": o arquivo exportado que o botão abre.
    abrir: Vec<(i32, std::path::PathBuf)>,
    /// Avaliações anteriores, da mais recente à mais antiga.
    historico: Vec<Registro>,
    relatorio_anterior: relatorio_anterior::RelatorioAnterior,
    prox_registro: u32,
    /// O histórico mudou fora de um callback com acesso à janela (desfazer).
    historico_pendente: bool,
    /// Modal que volta a abrir quando o atual fecha (ex.: sites abertos pela checagem).
    retorno: Option<i32>,
    /// Segundos até o SUAP "responder" na entrada simulada.
    espera_suap: Option<u8>,
    /// Entrada no SUAP de verdade em andamento: a resposta chega por aqui.
    suap_real: Option<std::sync::mpsc::Receiver<RespostaSuap>>,
    /// Entrada pelo navegador em andamento: `true` faz a espera desistir (botão "Cancelar").
    cancelar_suap: Option<Arc<AtomicBool>>,
    /// Token OAuth de quem entrou pelo navegador, para encerrá-lo no SUAP ao sair.
    token_suap: Option<atalaia_suap::Segredo>,
    /// Nome completo de quem entrou (do SUAP ou digitado).
    professor_nome: String,
    /// Queda de conexão simulada: (segundos sem conexão, segundos até voltar, eventos guardados).
    queda: Option<(u32, u32, Vec<u64>)>,
    /// Laboratórios cadastrados (gravados em `laboratorios.txt`, fora das cenas).
    labs: Vec<Laboratorio>,
    labs_arquivo: Option<std::path::PathBuf>,
    /// Laboratório aberto no editor: a posição em `labs` (None = novo) e o rascunho.
    editando: Option<(Option<usize>, Laboratorio)>,
    /// Diários de outros dias mostrados na janela "Outra turma" (já filtrados pela busca).
    outras: Vec<Turma>,
    /// Entrou sem o SUAP: sem turmas do dia, só turmas criadas à mão.
    modo_manual: bool,
    /// Central ligada: máquinas de verdade. `None` = demonstração com a sala simulada.
    ao_vivo: Option<ao_vivo::AoVivo>,
    /// Laboratório deste PC da mesa (escolhido no Setup). Com ele, `labs` só tem esse laboratório
    /// e a central só aceita os computadores instalados nele.
    lab_fixo: Option<String>,
    /// Matrícula digitada na entrada com o SUAP (para conferir se é da equipe do Atalaia).
    login_matricula: String,
    /// Diários do professor no SUAP que não são de hoje ("Outra turma").
    outras_suap: Vec<Turma>,
    /// Equipe do Atalaia e turmas simuladas (`simulacao.json` no modo de depuração).
    simulacao: simulacao::Simulacao,
    /// Quem entrou é da equipe do Atalaia (turmas simuladas, mesmo com o SUAP de verdade).
    da_equipe: bool,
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

    fn toast_com_acao(
        &mut self,
        severidade: i32,
        icone: &str,
        titulo: &str,
        corpo: &str,
        acao: &str,
    ) -> i32 {
        depurar(|| format!("aviso na tela [{severidade}] {titulo} · {corpo}"));
        let id = self.prox_toast;
        self.prox_toast += 1;
        let escala = match self.prefs.get("duracao_avisos") {
            0 => 0.7,
            2 => 1.8,
            _ => 1.0,
        };
        let vida = ((if severidade >= 2 {
            TOAST_CRITICO_MS
        } else {
            TOAST_MS
        }) as f32
            * escala) as i32;
        self.toasts.insert(
            0,
            Torrada {
                id,
                restante_ms: vida,
                saindo_ms: None,
                ocorrencia: None,
            },
        );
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
                abre_detalhes: false,
            },
        );
        let ativos: Vec<i32> = self
            .toasts
            .iter()
            .filter(|t| t.saindo_ms.is_none())
            .map(|t| t.id)
            .collect();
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
            Desfazer::Visto {
                assento,
                severidade,
            } => {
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
        tema.set_contraste(p.liga("contraste"));
        let tamanho = [1.0, 1.1, 1.25][p.get("tamanho").clamp(0, 2) as usize];
        if ESCALA.replace(tamanho) != tamanho {
            aplicar_escala(ui);
        }
        let s = ui.global::<Sessao>();
        s.set_pulso_ativo(p.liga("pulso"));
        s.set_captura_ligada(p.liga("captura"));
        s.set_tempo_extra(p.get("tempo_extra"));
        self.v.mostrar_janela = p.liga("janela");
        self.v.captura_ligada = p.liga("captura");
        if let Some(sala) = &mut self.sala {
            sala.politica_navegador = p.liga("navegador");
            sala.detectar = atalaia_core::Detectar {
                usb: p.liga("usb"),
                maquina_virtual: p.liga("vm"),
                extensao_ide: p.liga("ide"),
                // Colagem saiu do escopo: o agente não olha a área de transferência.
                colagem: false,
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
            "agentes" => match &self.ao_vivo {
                Some(av) => {
                    let conectadas = av.central.maquinas().iter().filter(|m| m.conectada).count();
                    let endereco = av
                        .central
                        .endereco_local()
                        .unwrap_or_else(|| "este computador".into());
                    format!(
                        "{} · {endereco}:{}",
                        plural(conectadas, "conectada", "conectadas"),
                        av.central.porta()
                    )
                }
                None if DEMONSTRACAO => "Demonstração".into(),
                None => "Central desligada".into(),
            },
            "lab_mesa" => match &self.lab_fixo {
                Some(lab) => format!("Mesa do {lab}"),
                None => "Sem laboratório fixo".into(),
            },
            "suap" if self.modo_manual => "Sem SUAP".into(),
            "sincronizar" if self.modo_manual => "Entrar com o SUAP".into(),
            _ => config::texto_info(it),
        }
    }

    fn dica_config(&self, it: &config::Item) -> String {
        match it.id {
            "sincronizar" if self.modo_manual => "Sem o SUAP, as turmas não vêm sozinhas.".into(),
            "chave" | "nova_chave" if self.ao_vivo.is_none() => "Só com a central ligada.".into(),
            "chave" | "nova_chave" if self.modo_manual => "Só para quem entrou com o SUAP.".into(),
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
        // O atalho do painel de ocorrências simuladas só existe na demonstração.
        let itens: Vec<&config::Item> = itens
            .into_iter()
            .filter(|i| DEMONSTRACAO || i.id != "at_demo")
            .collect();
        let grupo_de = |it: &config::Item| {
            if buscando {
                SECOES[it.secao].titulo
            } else {
                it.grupo
            }
        };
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
                    descricao: if precisa_turma && !com_turma {
                        "Abra uma turma para editar a lista.".into()
                    } else {
                        it.aviso.into()
                    },
                    dica: self.dica_config(it).into(),
                    tipo: it.tipo as i32,
                    opcoes: ModelRc::new(VecModel::from(
                        it.opcoes
                            .iter()
                            .map(|o| SharedString::from(*o))
                            .collect::<Vec<_>>(),
                    )),
                    valor: if matches!(it.tipo, Tipo::Interruptor | Tipo::Opcoes | Tipo::Passo) {
                        self.prefs.get(it.id)
                    } else {
                        0
                    },
                    minimo: min,
                    maximo: max,
                    passo,
                    unidade: unidade.into(),
                    texto: self.texto_config(it).into(),
                    perigo: it.perigo,
                    habilitado: (!precisa_turma || com_turma)
                        && !(matches!(it.id, "chave" | "nova_chave")
                            && (self.modo_manual || self.ao_vivo.is_none())),
                    grupo: if primeiro {
                        g.into()
                    } else {
                        SharedString::new()
                    },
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
        if let Some(av) = &self.ao_vivo
            && let Some(id) = av.maquina_do_assento(a)
        {
            let _ = av.central.marcar_vistos(&id);
        }
        if let Some(severidade) = sala.marcar_visto(a) {
            let nome = sala
                .aluno_do_assento(a)
                .map(|x| x.nome_curto())
                .unwrap_or_default();
            self.feito(
                "check",
                "Marcado como visto",
                &nome,
                Desfazer::Visto {
                    assento: a,
                    severidade,
                },
            );
        }
    }

    /// Com a central ligada: respostas dos comandos e regras que mudaram no meio da avaliação.
    fn ao_vivo_tique(&mut self) {
        let Some(av) = &mut self.ao_vivo else { return };
        let respostas = av.respostas();
        if let Some(sala) = &self.sala {
            av.sincronizar_regras(sala);
        }
        for resposta in respostas {
            let Some(sala) = &mut self.sala else { return };
            match resposta {
                ao_vivo::Resposta::Processos {
                    assento,
                    resultado: Ok(lista),
                } => sala.maquinas[assento].processos = lista,
                ao_vivo::Resposta::Abas {
                    assento,
                    resultado: Ok(abas),
                } => sala.maquinas[assento].abas = abas,
                ao_vivo::Resposta::Processos {
                    resultado: Err(_), ..
                }
                | ao_vivo::Resposta::Abas {
                    resultado: Err(_), ..
                } => {}
                ao_vivo::Resposta::Captura {
                    assento,
                    resultado: Ok(arquivo),
                } => {
                    sala.capturar_tela(assento);
                    let pc = sala.assentos[assento].pc.clone();
                    // A imagem vai para a aba Tela dos detalhes, a mais recente primeiro.
                    let imagem = slint::Image::load_from_path(&arquivo).ok();
                    let hora = Local::now().format("%H:%M:%S").to_string();
                    let lista = self.v.capturas.entry(assento).or_default();
                    lista.insert(
                        0,
                        visao::Captura {
                            tela: 0,
                            texto: String::new(),
                            hora,
                            imagem,
                            arquivo: Some(arquivo.clone()),
                        },
                    );
                    lista.truncate(12);
                    let id = self.toast_com_acao(0, "camera", "Captura recebida", &pc, "Abrir");
                    self.abrir.push((id, arquivo));
                }
                ao_vivo::Resposta::Captura {
                    resultado: Err(erro),
                    ..
                } => {
                    self.toast(1, "camera", "A captura não foi feita", &erro);
                }
                ao_vivo::Resposta::Encerrar {
                    assento,
                    pid,
                    nome,
                    resultado: Ok(()),
                } => {
                    sala.encerrar_processo(assento, pid);
                    let pc = sala.assentos[assento].pc.clone();
                    self.info("circle-x", &format!("{nome} encerrado"), &pc);
                }
                ao_vivo::Resposta::Encerrar {
                    nome,
                    resultado: Err(erro),
                    ..
                } => {
                    self.toast(1, "circle-x", &format!("{nome} não foi encerrado"), &erro);
                }
            }
        }
    }

    /// Põe a máquina do assento `de` no lugar `para` (trocando com a que estiver lá).
    fn mover_maquina(&mut self, de: usize, para: usize) {
        let (Some(sala), Some(av)) = (&mut self.sala, &mut self.ao_vivo) else {
            return;
        };
        if de == para || para >= sala.assentos.len() {
            return;
        }
        let (pc_de, pc_para) = (sala.assentos[de].pc.clone(), sala.assentos[para].pc.clone());
        match av.mover(sala, de, para) {
            Ok(()) => {
                // O que é da interface vai junto com a máquina.
                let (ida, volta) = (self.v.capturas.remove(&de), self.v.capturas.remove(&para));
                if let Some(c) = ida {
                    self.v.capturas.insert(para, c);
                }
                if let Some(c) = volta {
                    self.v.capturas.insert(de, c);
                }
                self.v.selecao.clear();
                self.info(
                    "map-pin",
                    &format!("Máquina de {pc_de} agora em {pc_para}"),
                    "O lugar novo vale para as próximas avaliações",
                );
            }
            Err(erro) => {
                self.toast(1, "map-pin", "A máquina não mudou de lugar", &erro);
            }
        }
    }

    /// Avisa onde o arquivo foi gravado e oferece abrir.
    /// Salva um relatório onde o professor escolher, como o "Salvar como" do navegador: a pasta
    /// Documentos/Atalaia e o nome vêm sugeridos. Cancelado, nada é gravado.
    fn salvar_relatorio(&mut self, nome: &str, ext: &str, dados: &[u8]) {
        let tipo = if ext == "csv" { "Planilha CSV" } else { "PDF" };
        let mut dialogo = rfd::FileDialog::new()
            .set_title("Salvar relatório")
            .set_file_name(format!("{nome}.{ext}"))
            .add_filter(tipo, &[ext]);
        if let Ok(pasta) = exportar::pasta() {
            dialogo = dialogo.set_directory(pasta);
        }
        let Some(mut caminho) = dialogo.save_file() else {
            return;
        };
        if caminho
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case(ext))
        {
            caminho.set_extension(ext);
        }
        let r = std::fs::write(&caminho, dados).map(|()| caminho);
        self.exportado(r);
    }

    fn exportado(&mut self, r: std::io::Result<std::path::PathBuf>) {
        match r {
            Ok(caminho) => {
                let nome = caminho
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let pasta = caminho
                    .parent()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                let id =
                    self.toast_com_acao(0, "file-down", &format!("{nome} salvo"), &pasta, "Abrir");
                self.abrir.push((id, caminho));
            }
            Err(err) => {
                self.toast(
                    2,
                    "triangle-alert",
                    "Não foi possível salvar",
                    &err.to_string(),
                );
            }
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
                if let Some(pos) = self.desfazer.iter().position(|(t, _)| *t == id) {
                    if let (_, Desfazer::Registro { registro, .. }) = self.desfazer.remove(pos) {
                        self.apagar_registro(&registro);
                    }
                }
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
        let novos: Vec<_> = ids
            .iter()
            .filter_map(|id| sala.evento(*id))
            .filter(|e| e.severidade >= minimo && !e_pedido_de_volta(&e.tipo))
            .cloned()
            .collect();
        // Chamados: um aviso com "Atender" (o "Nenhum" das configurações também cala estes).
        let chamados: Vec<(usize, String, String)> = ids
            .iter()
            .filter_map(|id| sala.evento(*id))
            .filter(|e| e.tipo == TipoEvento::Chamado)
            .filter_map(|e| {
                let a = e.assento?;
                let nome = sala
                    .aluno_do_assento(a)
                    .map(|x| x.nome_curto())
                    .unwrap_or_default();
                Some((
                    a,
                    nome,
                    format!("Chamou o professor · {}", sala.assentos[a].pc),
                ))
            })
            .collect();
        let pedidos_de_volta: Vec<usize> = ids
            .iter()
            .filter_map(|id| sala.evento(*id))
            .filter(|e| e_pedido_de_volta(&e.tipo))
            .filter_map(|e| e.assento)
            .collect();
        let pular = novos.len().saturating_sub(3);
        for evento in novos.into_iter().skip(pular) {
            let tem_detalhes = evento.assento.is_some_and(|a| {
                self.sala
                    .as_ref()
                    .and_then(|s| s.maquinas.get(a))
                    .is_some_and(|m| m.aluno.is_some())
            });
            self.toast_com_acao(
                cod_severidade(evento.severidade),
                evento.tipo.icone(),
                &evento.titulo,
                &evento.detalhe,
                if tem_detalhes { "Ver" } else { "" },
            );
            if tem_detalhes {
                self.toasts[0].ocorrencia = Some((evento.id, evento.hora));
                if let Some(mut modelo) = self.m.toasts.row_data(0) {
                    modelo.abre_detalhes = true;
                    self.m.toasts.set_row_data(0, modelo);
                }
            }
        }
        for (a, titulo, pc) in chamados {
            let id = self.toast_com_acao(0, "hand", &titulo, &pc, "Atender");
            self.atender.push((id, a));
        }
        // Pedido de volta à avaliação: o professor decide nos detalhes de quem pede (mesmo com
        // os avisos desligados, como o chamado).
        let pedidos: Vec<(Option<usize>, String, String, String)> = match &self.ao_vivo {
            Some(av) => pedidos_de_volta
                .into_iter()
                .filter_map(|a| {
                    let pedido = av.pedido_feito_no_assento(a)?;
                    let com_aluno = |x: usize| {
                        self.sala
                            .as_ref()
                            .is_some_and(|s| s.maquinas[x].aluno.is_some())
                    };
                    let assento = [Some(a), av.assento_da_maquina(&pedido.maquina_anterior)]
                        .into_iter()
                        .flatten()
                        .find(|&x| com_aluno(x));
                    let nome = if pedido.nome.is_empty() {
                        pedido.matricula.clone()
                    } else {
                        pedido.nome.clone()
                    };
                    let corpo = if pedido.de == pedido.para {
                        format!("{} · mesmo computador", pedido.para)
                    } else {
                        format!("{} · estava em {}", pedido.para, pedido.de)
                    };
                    Some((
                        assento,
                        format!("{nome} pede para voltar"),
                        corpo,
                        pedido.id,
                    ))
                })
                .collect(),
            None => Vec::new(),
        };
        for (assento, titulo, corpo, pedido) in pedidos {
            let id = self.toast_com_acao(
                2,
                "user",
                &titulo,
                &corpo,
                if assento.is_some() {
                    "Ver"
                } else {
                    "Autorizar"
                },
            );
            self.ver_pedido.push((id, assento, pedido));
        }
    }

    /// Decide o pedido de volta à avaliação aberto nos detalhes.
    fn decidir_volta(&mut self, autorizar: bool) {
        let Some(pedido) = self.v.pedido.clone() else {
            return;
        };
        self.decidir_pedido(&pedido.id, autorizar);
    }

    fn decidir_pedido(&mut self, pedido_id: &str, autorizar: bool) {
        let Some(av) = &self.ao_vivo else { return };
        let nome = av
            .central
            .pedidos_de_volta()
            .into_iter()
            .find(|p| p.id == pedido_id)
            .map(|p| {
                if p.nome.is_empty() {
                    p.matricula
                } else {
                    p.nome
                }
            })
            .unwrap_or_default();
        let resultado = if autorizar {
            av.central.autorizar_volta(pedido_id)
        } else {
            av.central.recusar_volta(pedido_id)
        };
        self.ver_pedido.retain(|(_, _, p)| p != pedido_id);
        match (resultado, autorizar) {
            (Ok(()), true) => self.info(
                "check",
                "Volta autorizada",
                &format!("{nome} continua a avaliação"),
            ),
            (Ok(()), false) => self.info(
                "x",
                "Volta recusada",
                &format!("{nome} vê que precisa chamar o professor"),
            ),
            (Err(erro), _) => {
                self.toast(2, "triangle-alert", "O pedido não mudou", &erro);
            }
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
        self.aberta_ui(ui);
        let s = ui.global::<Sessao>();
        s.set_ao_vivo(self.ao_vivo.is_some());
        self.v.recursos = self.ao_vivo.as_ref().map(|av| match self.v.detalhe {
            Some(a) => av.recursos_do_assento(a),
            None => Vec::new(),
        });
        self.v.pedido = self
            .ao_vivo
            .as_ref()
            .zip(self.v.detalhe)
            .and_then(|(av, a)| av.pedido_do_assento(a));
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
    }

    /// Prazo de guarda das configurações, em dias.
    fn dias_de_guarda(&self) -> u32 {
        [30, 90, 365][self.prefs.get("retencao").clamp(0, 2) as usize]
    }

    /// Relê as avaliações anteriores do banco da central. Antes, o prazo de guarda apaga de vez
    /// as que passaram dele. As que estão esperando o "Desfazer" do apagar não voltam à lista, e
    /// a encerrada nesta sala fica marcada (o relatório dela sai completo).
    fn carregar_historico(&mut self) {
        let Some(av) = &self.ao_vivo else { return };
        match av.central.apagar_vencidas(self.dias_de_guarda()) {
            Ok(0) => {}
            Ok(n) => depurar(|| format!("prazo de guarda: {n} avaliação(ões) apagada(s)")),
            Err(erro) => depurar(|| format!("prazo de guarda: {erro}")),
        }
        let pendentes: Vec<String> = self
            .desfazer
            .iter()
            .filter_map(|(_, d)| match d {
                Desfazer::Registro { registro, .. } => registro.sessao_id.clone(),
                _ => None,
            })
            .collect();
        let desta = av.sessao_id().map(str::to_string);
        let mut lista: Vec<Registro> = av
            .historico()
            .into_iter()
            .filter(|r| {
                r.sessao_id
                    .as_ref()
                    .is_none_or(|id| !pendentes.contains(id))
            })
            .map(|mut r| {
                r.desta_sessao =
                    r.sessao_id.is_some() && r.sessao_id == desta && self.sala.is_some();
                // A estimativa da turma sem lista só existe na sala aberta: vale para a avaliação dela.
                if r.desta_sessao && r.matriculados == 0 {
                    r.esperados = self.sala.as_ref().and_then(|s| s.turma.alunos_esperados);
                }
                r
            })
            .collect();
        // Sem central (ou na demonstração): o que não está no banco continua na lista.
        lista.extend(self.historico.drain(..).filter(|r| r.sessao_id.is_none()));
        lista.sort_by(|a, b| b.data.cmp(&a.data));
        self.historico = lista;
    }

    /// A avaliação apagada passou do "Desfazer": sai de vez do banco da central.
    fn apagar_registro(&mut self, registro: &Registro) {
        let (Some(id), Some(av)) = (&registro.sessao_id, &self.ao_vivo) else {
            return;
        };
        if let Err(erro) = av.central.apagar_sessao(id) {
            self.toast(2, "triangle-alert", "A avaliação não foi apagada", &erro);
            self.carregar_historico();
            self.historico_pendente = true;
        }
    }

    /// Avaliação que ficou aberta na central sem estar na sala do painel (o painel fechou no meio
    /// dela): os agentes seguem monitorando até alguém voltar ao painel dela ou encerrá-la.
    fn avaliacao_aberta(&self) -> Option<atalaia_central::Sessao> {
        let av = self.ao_vivo.as_ref()?;
        // Passado do prazo máximo, a vigia da central a encerra sozinha em seguida.
        let sessao = av
            .central
            .sessao()
            .filter(|s| s.pausada_em.is_some() || atalaia_central::agora() <= s.limite)?;
        let desta_sala = self.sala.is_some() && av.sessao_id() == Some(sessao.id.as_str());
        (!desta_sala).then_some(sessao)
    }

    /// "Voltar ao painel" da avaliação que ficou aberta: refaz a sala com a turma, a lista e os
    /// eventos dela, no laboratório onde estão as máquinas. Os agentes reconectam sozinhos.
    fn voltar_a_aberta(&mut self, ui: &App) {
        if self
            .sala
            .as_ref()
            .is_some_and(|s| matches!(s.fase, FaseSessao::EmAndamento | FaseSessao::Pausada))
        {
            self.info(
                "info",
                "Avaliação em andamento",
                "Encerre a avaliação desta sala antes",
            );
            return;
        }
        let Some(sessao) = self.avaliacao_aberta() else {
            return;
        };
        // O laboratório que mais tem máquinas instaladas (o da mesa, quando há um).
        let lab = self.ao_vivo.as_ref().and_then(|av| {
            let mut conta: std::collections::HashMap<String, usize> = Default::default();
            for (prefixo, _) in av.central.maquinas().into_iter().filter_map(|m| m.local) {
                *conta.entry(prefixo.to_uppercase()).or_default() += 1;
            }
            conta
                .into_iter()
                .max_by_key(|(_, n)| *n)
                .and_then(|(prefixo, _)| {
                    self.labs
                        .iter()
                        .find(|l| l.prefixo.eq_ignore_ascii_case(&prefixo))
                })
                .map(|l| l.nome.clone())
        });
        let turma = ao_vivo::turma_da_sessao(&sessao, lab.as_deref().unwrap_or(""));
        depurar(|| format!("voltar à avaliação aberta {} ({})", sessao.id, sessao.turma));
        self.preparar_com(ui, turma, Some(&sessao.id));
    }

    /// "Encerrar" da avaliação que ficou aberta: os agentes recebem o fim e o registro é lacrado.
    fn encerrar_aberta(&mut self) {
        let Some(sessao) = self.avaliacao_aberta() else {
            return;
        };
        let Some(av) = &self.ao_vivo else { return };
        match av.central.encerrar_sessao() {
            Ok(_) => {
                self.carregar_historico();
                self.historico_pendente = true;
                self.info(
                    "circle-stop",
                    "Avaliação encerrada",
                    &format!("{} · o registro foi lacrado", sessao.nome),
                );
            }
            Err(erro) => {
                self.toast(2, "triangle-alert", "A avaliação não foi encerrada", &erro);
            }
        }
    }

    fn ocorrencias_do_registro(&self, r: &Registro) -> Result<Vec<historico::Ocorrencia>, String> {
        let Some(id) = &r.sessao_id else {
            return Ok(r.eventos_locais.clone());
        };
        self.ao_vivo
            .as_ref()
            .ok_or_else(|| "O registro está indisponível.".to_string())?
            .ocorrencias(id)
    }

    fn abrir_relatorio_anterior(&mut self, ui: &App, id: u32) {
        let Some(r) = self.historico.iter().find(|r| r.id == id) else {
            return;
        };
        let s = ui.global::<Sessao>();
        let data = r.data.format("%d/%m/%Y");
        s.set_relatorio_avaliacao(format!("{} · {} · {data}", r.sigla, r.disciplina).into());
        let (eventos, erro) = match self.ocorrencias_do_registro(r) {
            Ok(eventos) => (eventos, ""),
            Err(erro) => {
                depurar(|| format!("relatório anterior: {erro}"));
                (Vec::new(), "Volte à lista e tente abrir de novo.")
            }
        };
        s.set_relatorio_erro(erro.into());
        self.relatorio_anterior = relatorio_anterior::RelatorioAnterior::novo(r.clone(), eventos);
        self.relatorio_anterior.iniciar(ui);
        self.abrir_modal(ui, 16);
    }

    fn exportar_registro(&mut self, r: &Registro) {
        let nome = format!("{} {}", r.sigla, r.data.format("%Y-%m-%d"));
        let id_atual = self.ao_vivo.as_ref().and_then(|av| av.sessao_id());
        let desta_sala =
            r.desta_sessao && r.sessao_id.is_some() && r.sessao_id.as_deref() == id_atual;
        if desta_sala && let (Some(av), Some(sala)) = (&self.ao_vivo, &mut self.sala) {
            av.lacrar(sala);
        }
        let dados = match &self.sala {
            Some(sala) if desta_sala => exportar::relatorio_pdf(sala),
            _ => match self.ocorrencias_do_registro(r) {
                Ok(eventos) => exportar::registro_pdf(r, &eventos),
                Err(erro) => {
                    depurar(|| format!("exportação do relatório anterior: {erro}"));
                    self.info(
                        "file-down",
                        "Não foi possível exportar o PDF",
                        "Abra a avaliação e tente de novo.",
                    );
                    return;
                }
            },
        };
        self.salvar_relatorio(&nome, "pdf", &dados);
    }

    /// Avaliações anteriores dentro do prazo de guarda, com o filtro de turma.
    fn historico_ui(&mut self, ui: &App) {
        let s = ui.global::<Sessao>();
        let dias = self.dias_de_guarda() as i64;
        let hoje = Local::now().date_naive();
        let mut siglas: Vec<String> = Vec::new();
        for r in &self.historico {
            if !siglas.contains(&r.sigla) {
                siglas.push(r.sigla.clone());
            }
        }
        let filtro = s.get_historico_filtro().clamp(0, siglas.len() as i32) as usize;
        let mut filtros = vec![SharedString::from("Todas")];
        filtros.extend(siglas.iter().map(|x| SharedString::from(x.as_str())));
        s.set_historico_filtros(ModelRc::new(VecModel::from(filtros)));
        let dia_semana = ["Seg", "Ter", "Qua", "Qui", "Sex", "Sáb", "Dom"];
        let meses = [
            "jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez",
        ];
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
                    format!(
                        "{}, {} {}",
                        dia_semana[r.data.weekday().num_days_from_monday() as usize],
                        r.data.day(),
                        meses[r.data.month0() as usize]
                    )
                    .into()
                },
                sigla: r.sigla.as_str().into(),
                disciplina: r.disciplina.as_str().into(),
                detalhe: r.detalhe().into(),
                duracao: format!("{} min", r.duracao_seg / 60).into(),
                presenca: r.presenca().into(),
                presenca_descricao: r.presenca_texto().into(),
                lista_aberta: r.esperados.is_some(),
                entregas: r.entregas as i32,
                ocorrencias: r.ocorrencias as i32,
                criticas: r.criticas as i32,
                desta_sessao: r.desta_sessao,
            })
            .collect();
        s.set_historico(ModelRc::new(VecModel::from(linhas)));
        s.set_historico_retencao(
            format!(
                "Apagadas depois de {}.",
                ["30 dias", "90 dias", "1 ano"][self.prefs.get("retencao").clamp(0, 2) as usize]
            )
            .into(),
        );
    }

    /// Faixa "Avaliação em andamento" da tela inicial: a avaliação que ficou aberta na central.
    fn aberta_ui(&self, ui: &App) {
        let s = ui.global::<Sessao>();
        let aberta = if s.get_tela() == 0 {
            self.avaliacao_aberta()
        } else {
            None
        };
        let (nome, turma) = match &aberta {
            Some(a) => {
                let desde = chrono::TimeZone::timestamp_opt(&Local, a.inicio as i64, 0)
                    .single()
                    .map(|h| h.format("%H:%M").to_string());
                (
                    a.nome.clone(),
                    match desde {
                        Some(h) => format!("{} · desde {h}", a.turma),
                        None => a.turma.clone(),
                    },
                )
            }
            None => (String::new(), String::new()),
        };
        if s.get_aberta_nome().as_str() != nome {
            s.set_aberta_nome(nome.into());
        }
        if s.get_aberta_turma().as_str() != turma {
            s.set_aberta_turma(turma.into());
        }
    }

    /// "Iniciar": tudo já foi decidido na preparação, então começa direto.
    /// Iniciar passa pela confirmação com as regras rápidas.
    /// "Iniciar avaliação": o botão vira "Confirmar" e "Cancelar" no mesmo lugar.
    fn pedir_inicio(&mut self, ui: &App) {
        if self
            .sala
            .as_ref()
            .is_some_and(|s| s.fase == FaseSessao::Preparando)
        {
            ui.global::<Sessao>().set_confirmar_inicio(true);
        }
    }

    fn iniciar_avaliacao(&mut self, ui: &App) {
        if let Some(sala) = &mut self.sala {
            let mut anterior = None;
            if let Some(av) = &mut self.ao_vivo {
                match av.iniciar(sala, &self.professor_nome) {
                    Ok(encerrada) => anterior = encerrada,
                    Err(erro) => {
                        self.toast(2, "triangle-alert", "A avaliação não começou", &erro);
                        return;
                    }
                }
            }
            sala.iniciar();
            ui.global::<Sessao>().set_confirmar_inicio(false);
            ui.global::<Sessao>().set_modal(0);
            self.retorno = None;
            self.info(
                "play",
                "Avaliação iniciada",
                "Monitoramento ativo em todas as máquinas",
            );
            if let Some(nome) = anterior {
                // A que tinha ficado aberta não se mistura com esta: foi encerrada e lacrada.
                self.info(
                    "circle-stop",
                    "A avaliação que ficou aberta foi encerrada",
                    &format!("{nome} · o registro foi lacrado"),
                );
                self.carregar_historico();
            }
        }
    }

    /// Encerra, guarda nas avaliações anteriores e mostra o resumo.
    fn encerrar_avaliacao(&mut self, ui: &App, automatico: bool) {
        let Some(sala) = &mut self.sala else { return };
        if !matches!(sala.fase, FaseSessao::EmAndamento | FaseSessao::Pausada) {
            return;
        }
        sala.encerrar();
        if let Some(av) = &self.ao_vivo
            && let Err(erro) = av.central.encerrar_sessao()
        {
            self.toast(2, "triangle-alert", "Erro ao encerrar nas máquinas", &erro);
        }
        let Some(sala) = &mut self.sala else { return };
        if let Some(av) = &self.ao_vivo {
            av.lacrar(sala);
            // A avaliação já está no banco da central: a lista vem de lá.
            self.carregar_historico();
        } else {
            self.prox_registro += 1;
            let registro = historico::de_sala(sala, self.prox_registro, Local::now());
            self.historico.insert(0, registro);
        }
        self.historico_ui(ui);
        self.retorno = None;
        self.v.detalhe = None;
        ui.global::<Sessao>().set_modal(11);
        if automatico {
            self.info(
                "circle-stop",
                "Tempo esgotado",
                "Avaliação encerrada automaticamente",
            );
        }
    }

    /// Abre os detalhes do chamado mais antigo.
    fn proximo_chamado(&mut self, ui: &App) {
        let primeiro = self
            .sala
            .as_ref()
            .and_then(|s| s.chamados().first().copied());
        if let Some(a) = primeiro {
            self.abrir_detalhes(ui, a, 0);
        }
    }

    /// Volta para a tela de entrada. Não sai com uma avaliação em andamento.
    fn sair(&mut self, ui: &App) {
        if self
            .sala
            .as_ref()
            .is_some_and(|s| matches!(s.fase, FaseSessao::EmAndamento | FaseSessao::Pausada))
        {
            self.info(
                "info",
                "Avaliação em andamento",
                "Encerre a avaliação antes de sair",
            );
            return;
        }
        if let Some(av) = &self.ao_vivo {
            av.central.bloquear_acesso();
        }
        self.historico.clear();
        self.relatorio_anterior = relatorio_anterior::RelatorioAnterior::default();
        self.desfazer.clear();
        self.abrir.clear();
        self.v.capturas.clear();
        self.login_matricula.clear();
        self.sala = None;
        self.retorno = None;
        let s = ui.global::<Sessao>();
        self.historico_ui(ui);
        s.set_relatorio_grupos(ModelRc::default());
        s.set_relatorio_visiveis(ModelRc::default());
        s.set_relatorio_assento(-1);
        s.set_modal(0);
        s.set_login_fase(0);
        s.set_login_manual(false);
        // Entrou pelo navegador: o token é encerrado no SUAP (sem esperar; ele expira em 10 h).
        if let Some(t) = self.token_suap.take() {
            std::thread::spawn(move || {
                atalaia_suap::oauth::revogar(&atalaia_suap::base_padrao(), &t)
            });
        }
        // A próxima pessoa entra do zero: sem as turmas nem o nome de quem saiu.
        self.modo_manual = false;
        self.da_equipe = false;
        self.turmas = turmas_iniciais();
        self.outras_suap.clear();
        self.professor_nome = professor_inicial().to_string();
        self.atualizar_turmas_hoje(ui);
        s.set_professor(primeiro_nome(professor_inicial()).into());
        s.set_modo_manual(false);
        s.set_tela(2);
    }

    fn atender(&mut self, a: usize) {
        let Some(sala) = &mut self.sala else { return };
        if sala.atender(a) {
            if let Some(av) = &self.ao_vivo
                && let Some(id) = av.maquina_do_assento(a)
            {
                av.central.chamado_atendido(&id);
            }
            let nome = sala
                .aluno_do_assento(a)
                .map(|x| x.nome_curto())
                .unwrap_or_default();
            self.info(
                "hand",
                "Chamado atendido",
                &format!("{nome} vê que você está a caminho"),
            );
        }
        self.atender.retain(|(_, x)| *x != a);
    }

    fn turmas_exibidas(&self) -> impl Iterator<Item = &Turma> {
        self.turmas
            .iter()
            .chain(self.turmas_manuais.do_professor(&self.professor_nome))
    }

    fn atualizar_turmas_hoje(&self, ui: &App) {
        ui.global::<Sessao>()
            .set_turmas(ModelRc::new(VecModel::from(
                self.turmas_exibidas().map(turma_ui).collect::<Vec<_>>(),
            )));
    }

    pub fn abrir_turma(&mut self, ui: &App, indice: usize) {
        let Some(turma) = self.turmas_exibidas().nth(indice).cloned() else {
            return;
        };
        self.preparar(ui, turma);
    }

    /// Turma escolhida (de hoje, outro diário do SUAP ou criada à mão): monta a sala no
    /// laboratório dela e abre a preparação. O painel só abre depois.
    pub fn preparar(&mut self, ui: &App, turma: Turma) {
        self.preparar_com(ui, turma, None);
    }

    /// `retomar`: id da avaliação aberta na central a retomar (sem ele, retoma só se a avaliação
    /// aberta for desta turma).
    fn preparar_com(&mut self, ui: &App, turma: Turma, retomar: Option<&str>) {
        let lab = self
            .labs
            .iter()
            .find(|l| l.nome == turma.laboratorio)
            .or(self.labs.first())
            .cloned()
            .unwrap_or_else(|| lab::padrao().remove(0));
        let mut sala = Sala::nova_em(turma, lab);
        sala.bloqueio_ativo = self.prefs.liga("bloqueio");
        sala.politica_navegador = self.prefs.liga("navegador");
        let mut retomada = false;
        if let Some(av) = &mut self.ao_vivo {
            av.abrir(&mut sala);
            retomada = av.retomar(&mut sala, retomar);
        } else if !DEMONSTRACAO {
            // Sem a central não há máquinas: a sala fica vazia, sem nada simulado.
            sala.ligar_ao_vivo();
        }
        let titulo = sala.titulo.clone();
        self.sala = Some(sala);
        self.v = Visao::nova();
        self.retorno = None;
        self.aplicar_prefs(ui);
        self.labs_ui(ui);
        let s = ui.global::<Sessao>();
        s.set_prep_titulo(titulo.into());
        s.set_prep_etapa(0);
        s.set_prep_secao(0);
        s.set_busca("".into());
        s.set_programas_busca("".into());
        s.set_ver_faltando(false);
        s.set_filtro_feed(self.prefs.get("filtro"));
        s.set_modal(0);
        if retomada {
            // A avaliação seguiu nas máquinas: direto para o painel, sem a preparação.
            s.set_tela(1);
            self.info(
                "play",
                "Avaliação retomada",
                "Ela seguiu nas máquinas enquanto o painel esteve fechado",
            );
        } else {
            s.set_tela(3);
        }
    }

    /// Lista de laboratórios e qual é o da sala.
    fn labs_ui(&self, ui: &App) {
        let s = ui.global::<Sessao>();
        s.set_labs(ModelRc::new(VecModel::from(
            self.labs.iter().map(visao::lab_ui).collect::<Vec<_>>(),
        )));
        let atual = self
            .sala
            .as_ref()
            .and_then(|sala| self.labs.iter().position(|l| l.id == sala.lab.id))
            .unwrap_or(0);
        s.set_lab_atual(atual as i32);
    }

    fn gravar_labs(&self) {
        if let Some(a) = &self.labs_arquivo {
            if let Some(pasta) = a.parent() {
                let _ = std::fs::create_dir_all(pasta);
            }
            // PC da mesa: a lista só mostra o laboratório dele, mas o arquivo guarda os outros.
            let labs = match &self.lab_fixo {
                Some(_) => {
                    let mut todos = std::fs::read_to_string(a)
                        .map(|t| lab::ler(&t))
                        .unwrap_or_else(|_| lab::padrao());
                    for l in &self.labs {
                        match todos
                            .iter()
                            .position(|x| x.prefixo.eq_ignore_ascii_case(&l.prefixo))
                        {
                            Some(i) => todos[i] = l.clone(),
                            None => todos.push(l.clone()),
                        }
                    }
                    todos
                }
                None => self.labs.clone(),
            };
            let _ = std::fs::write(a, lab::escrever(&labs));
        }
    }

    fn editor_ui(&self, ui: &App) {
        let Some((pos, rascunho)) = &self.editando else {
            return;
        };
        let s = ui.global::<Sessao>();
        s.set_ed(visao::lab_ui(rascunho));
        s.set_ed_novo(pos.is_none());
        s.set_ed_pode_excluir(pos.is_some() && self.labs.len() > 1);
    }

    /// Acrescenta um programa ou extensão à lista, junto dos da mesma categoria. Falso se já estava.
    fn adicionar_regra(&mut self, r: atalaia_core::model::RegraPrograma) -> bool {
        let Some(sala) = &mut self.sala else {
            return false;
        };
        if sala
            .programas
            .iter()
            .any(|p| p.executavel.eq_ignore_ascii_case(&r.executavel))
        {
            return false;
        }
        match sala
            .programas
            .iter()
            .rposition(|p| p.categoria == r.categoria)
        {
            Some(i) => sala.programas.insert(i + 1, r),
            None => sala.programas.push(r),
        }
        true
    }

    /// Importa uma lista de um arquivo CSV, TXT ou JSON escolhido pelo professor.
    fn importar(&mut self, ui: &App, tipo: &str) {
        let titulo = match tipo {
            "sites" => "Importar sites permitidos",
            "programas" => "Importar programas bloqueados",
            "alunos" => "Importar a lista de alunos",
            _ => "Importar configurações",
        };
        let Some((nome, texto)) = escolher_arquivo(titulo, tipo == "config") else {
            return;
        };
        let s = ui.global::<Sessao>();
        match tipo {
            "sites" => {
                let lidos: Vec<Result<importar::Site, &str>> = importar::dominios(&texto)
                    .iter()
                    .map(|d| importar::site(d))
                    .collect();
                let recusados = lidos.iter().filter(|s| s.is_err()).count();
                let Some(sala) = &mut self.sala else { return };
                let mut novos = 0;
                for s in lidos.into_iter().flatten() {
                    if importar::ja_coberto(&s.dominio, &sala.sites_permitidos).is_none() {
                        sala.sites_permitidos.push(s.dominio);
                        novos += 1;
                    }
                }
                self.resultado_importacao(novos, "site", "sites", &nome);
                if recusados > 0 {
                    self.info(
                        "info",
                        &format!(
                            "{} fora da lista",
                            plural(recusados, "linha ficou", "linhas ficaram")
                        ),
                        "Não pareciam endereço de site (espaço, sem ponto, IP ou acento)",
                    );
                }
            }
            "programas" => {
                let novos = importar::programas(&texto)
                    .into_iter()
                    .filter(|r| self.adicionar_regra(r.clone()))
                    .count();
                self.resultado_importacao(novos, "programa", "programas", &nome);
            }
            "alunos" => {
                let linhas = importar::alunos(&texto);
                let n = linhas.lines().count();
                if n > 0 {
                    let atual = s.get_manual_lista().to_string();
                    let junto = if atual.trim().is_empty() {
                        linhas
                    } else {
                        format!("{}\n{linhas}", atual.trim_end())
                    };
                    s.set_manual_reconhecidos(suap::ler_lista(&junto, "").len() as i32);
                    s.set_manual_lista(junto.into());
                }
                self.resultado_importacao(n, "aluno", "alunos", &nome);
            }
            _ => self.importar_config(ui, &texto, &nome),
        }
    }

    fn resultado_importacao(&mut self, n: usize, um: &str, varios: &str, arquivo: &str) {
        if n == 0 {
            self.info(
                "info",
                &format!("Nenhum {um} novo"),
                &format!("{arquivo} não trouxe nada que já não estivesse na lista"),
            );
        } else {
            self.info(
                "importar",
                &format!("{} importados", plural(n, um, varios)),
                arquivo,
            );
        }
    }

    /// Chave de instalação dos computadores dos alunos (vai ao lado do Atalaia-Setup.exe).
    /// Só para quem entrou com o SUAP.
    fn salvar_chave(&mut self) {
        if self.modo_manual {
            self.info(
                "info",
                "Entre com o SUAP",
                "A chave de instalação só sai para quem entrou com o SUAP",
            );
            return;
        }
        let Some(av) = &self.ao_vivo else {
            self.info(
                "info",
                "Central desligada",
                "Sem a central ligada, não há chave de instalação",
            );
            return;
        };
        let chave = atalaia_central::chave::ChaveInstalacao {
            codigo: av.central.codigo_pareamento(),
            laboratorio: self.lab_fixo.clone().unwrap_or_default(),
            computador: atalaia_central::chave::nome_do_computador(),
            criada: Local::now().format("%d/%m/%Y %H:%M").to_string(),
            labs: lab::escrever(&self.labs),
        };
        let Some(caminho) = rfd::FileDialog::new()
            .set_title("Salvar a chave de instalação (ao lado do Atalaia-Setup.exe)")
            .set_file_name(atalaia_central::chave::nome_arquivo(&chave))
            .add_filter("Chave do Atalaia", &[atalaia_central::chave::EXTENSAO])
            .save_file()
        else {
            return;
        };
        let gravada = atalaia_central::chave::gravar(&chave, &caminho);
        depurar(|| {
            format!(
                "salvar chave de instalação ({}): {gravada:?}",
                chave.laboratorio
            )
        });
        self.exportado(gravada.map_err(std::io::Error::other));
    }

    /// Segredo novo: as chaves antigas param de valer. A central religa com o segredo novo e a
    /// chave nova já sai para salvar.
    fn gerar_nova_chave(&mut self) {
        if self.modo_manual || self.ao_vivo.is_none() {
            self.salvar_chave();
            return;
        }
        if self.sala.is_some() {
            self.info(
                "info",
                "Feche a turma antes",
                "A chave nova desconecta os computadores instalados com a antiga",
            );
            return;
        }
        let pasta = atalaia_central::pasta_padrao();
        self.ao_vivo = None;
        if let Err(erro) = atalaia_central::trocar_segredo(&pasta) {
            self.toast(2, "triangle-alert", "A chave não mudou", &erro);
        }
        // A escuta e o farol antigos levam até meio segundo para soltar as portas. Sem o farol
        // (UDP 48555), os agentes não acham a mesa: só vale a central que subiu com os dois.
        let mut tentativa = 0;
        self.ao_vivo = loop {
            match ao_vivo::AoVivo::ligar() {
                Ok(av) if av.central.farol().is_err() && tentativa < 15 => {
                    drop(av);
                    tentativa += 1;
                    std::thread::sleep(Duration::from_millis(200));
                }
                Ok(av) => {
                    let _ = av.central.autorizar_professor(&self.login_matricula);
                    break Some(av);
                }
                Err(_) if tentativa < 15 => {
                    tentativa += 1;
                    std::thread::sleep(Duration::from_millis(200));
                }
                Err(erro) => {
                    self.toast(
                        1,
                        "wifi-off",
                        "Sem conexão com os agentes",
                        &format!("{erro}. Abra o Atalaia de novo."),
                    );
                    break None;
                }
            }
        };
        self.info(
            "lock",
            "Chave nova gerada",
            "Salve e instale de novo os computadores dos alunos com ela",
        );
        self.salvar_chave();
    }

    fn exportar_config(&mut self) {
        let prefs: serde_json::Map<String, serde_json::Value> = self
            .prefs
            .alteradas()
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.into()))
            .collect();
        let labs: Vec<serde_json::Value> = self
            .labs
            .iter()
            .map(|l| {
                serde_json::json!({
                    "nome": l.nome, "prefixo": l.prefixo, "fileiras": l.fileiras, "esquerda": l.esquerda,
                    "direita": l.direita, "vazias": l.vazias.iter().map(|(f, c)| [*f, *c]).collect::<Vec<_>>(),
                    "formato": if l.formato == Formato::U { "u" } else { "fileiras" },
                    "mesa": match l.mesa { Mesa::Esquerda => "esquerda", Mesa::Centro => "centro", Mesa::Direita => "direita" },
                })
            })
            .collect();
        let json = serde_json::json!({ "atalaia": 1, "preferencias": prefs, "laboratorios": labs });
        let Some(caminho) = rfd::FileDialog::new()
            .set_title("Exportar configurações")
            .set_file_name("atalaia-configuracoes.json")
            .add_filter("JSON", &["json"])
            .save_file()
        else {
            return;
        };
        match std::fs::write(
            &caminho,
            serde_json::to_string_pretty(&json).unwrap_or_default(),
        ) {
            Ok(()) => {
                let nome = caminho
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                self.info("check", "Configurações exportadas", &nome);
            }
            Err(_) => self.info(
                "info",
                "Não deu para gravar o arquivo",
                "Escolha outra pasta",
            ),
        }
    }

    fn importar_config(&mut self, ui: &App, texto: &str, arquivo: &str) {
        let Ok(json) = serde_json::from_str::<serde_json::Value>(texto.trim()) else {
            return self.info(
                "info",
                "Arquivo não reconhecido",
                &format!("{arquivo} não é um JSON de configurações do Atalaia"),
            );
        };
        let mut opcoes = 0;
        if let Some(p) = json.get("preferencias").and_then(|p| p.as_object()) {
            for (k, v) in p {
                if v.as_i64().is_some_and(|v| self.prefs.set(k, v as i32)) {
                    opcoes += 1;
                }
            }
        }
        let mut labs = 0;
        for l in json
            .get("laboratorios")
            .and_then(|l| l.as_array())
            .into_iter()
            .flatten()
        {
            let num = |k: &str| l.get(k).and_then(|x| x.as_u64()).map(|x| x.min(255) as u8);
            let (Some(nome), Some(fileiras), Some(esquerda), Some(direita)) = (
                l.get("nome").and_then(|x| x.as_str()),
                num("fileiras"),
                num("esquerda"),
                num("direita"),
            ) else {
                continue;
            };
            let vazias = l
                .get("vazias")
                .and_then(|x| x.as_array())
                .into_iter()
                .flatten()
                .filter_map(|p| Some((p.get(0)?.as_u64()? as u8, p.get(1)?.as_u64()? as u8)))
                .collect();
            let prefixo = l
                .get("prefixo")
                .and_then(|x| x.as_str())
                .unwrap_or("LAB")
                .to_string();
            let formato = l
                .get("formato")
                .and_then(|x| x.as_str())
                .and_then(Formato::de_codigo)
                .unwrap_or(Formato::Fileiras);
            let mesa = l
                .get("mesa")
                .and_then(|x| x.as_str())
                .and_then(Mesa::de_codigo)
                .unwrap_or(Mesa::Centro);
            let mut novo = Laboratorio {
                id: 0,
                nome: nome.trim().to_string(),
                prefixo,
                fileiras,
                esquerda,
                direita,
                vazias,
                formato,
                mesa,
            };
            if novo.nome.is_empty()
                || (formato == Formato::Fileiras
                    && novo.esquerda.min(lab::MAX_POR_LADO) + novo.direita.min(lab::MAX_POR_LADO)
                        == 0)
            {
                continue;
            }
            novo.redimensionar(fileiras, esquerda, direita);
            match self.labs.iter().position(|x| x.nome == novo.nome) {
                Some(i) => {
                    novo.id = self.labs[i].id;
                    self.labs[i] = novo;
                }
                None => {
                    novo.id = self.labs.iter().map(|x| x.id).max().unwrap_or(0) + 1;
                    self.labs.push(novo);
                }
            }
            labs += 1;
        }
        if opcoes + labs == 0 {
            return self.info(
                "info",
                "Nada para importar",
                &format!("{arquivo} não tem opções nem laboratórios"),
            );
        }
        self.gravar_labs();
        self.aplicar_prefs(ui);
        self.config_ui(ui, true);
        self.labs_ui(ui);
        self.info(
            "importar",
            "Configurações importadas",
            &format!(
                "{} · {}",
                plural(opcoes, "opção", "opções"),
                plural(labs, "laboratório", "laboratórios")
            ),
        );
    }

    /// Abre o editor com uma cópia do laboratório `i` (ou um novo, com `i < 0`).
    pub fn editar_lab(&mut self, ui: &App, i: i32) {
        if let (Some(fixo), true) = (&self.lab_fixo, i < 0) {
            let fixo = fixo.clone();
            self.info("monitor", &format!("Este computador é a mesa do {fixo}"),
                      "O laboratório foi escolhido na instalação. Para outro laboratório, rode o Setup de novo");
            return;
        }
        let rascunho = match self.labs.get(i.max(0) as usize).filter(|_| i >= 0) {
            Some(l) => (Some(i as usize), l.clone()),
            None => {
                let id = self.labs.iter().map(|l| l.id).max().unwrap_or(0) + 1;
                (
                    None,
                    Laboratorio {
                        id,
                        nome: String::new(),
                        prefixo: "LAB".into(),
                        fileiras: 5,
                        esquerda: 3,
                        direita: 3,
                        vazias: Vec::new(),
                        formato: Formato::Fileiras,
                        mesa: Mesa::Esquerda,
                    },
                )
            }
        };
        let s = ui.global::<Sessao>();
        s.set_ed_nome_texto(rascunho.1.nome.as_str().into());
        s.set_ed_prefixo_texto(rascunho.1.prefixo.as_str().into());
        self.editando = Some(rascunho);
        self.editor_ui(ui);
        self.abrir_modal(ui, 14);
    }

    /// Troca o laboratório da sala. Com lugares marcados, redistribui em ordem alfabética.
    fn usar_lab(&mut self, lab: Laboratorio) {
        let Some(sala) = &mut self.sala else { return };
        let marcados = sala.lugares_marcados;
        sala.trocar_laboratorio(lab);
        if let Some(av) = &mut self.ao_vivo {
            av.abrir(sala);
        }
        self.v.lugar_aluno = None;
        self.v.movendo = None;
        if marcados {
            sala.distribuir(Distribuicao::Alfabetica);
        }
    }

    /// Diários de outros dias, filtrados pela busca da janela "Outra turma".
    fn outras_ui(&mut self, ui: &App) {
        let s = ui.global::<Sessao>();
        let busca = visao::normalizar(s.get_outra_busca().trim());
        // Os outros diários do professor no SUAP; na demonstração, sem SUAP, os inventados.
        let fonte = if self.modo_manual {
            Vec::new()
        } else if DEMONSTRACAO && self.outras_suap.is_empty() {
            suap::outras_turmas()
        } else {
            self.outras_suap.clone()
        };
        self.outras = {
            fonte
                .into_iter()
                .filter(|t| {
                    busca.is_empty()
                        || visao::normalizar(&format!("{} {} {}", t.sigla, t.disciplina, t.codigo))
                            .contains(&busca)
                })
                .collect()
        };
        s.set_outras(ModelRc::new(VecModel::from(
            self.outras.iter().map(turma_ui).collect::<Vec<_>>(),
        )));
    }

    /// O SUAP de verdade respondeu. A matrícula autenticada deve ter sete dígitos; as turmas são os diários do
    /// professor (as de hoje na tela inicial, as outras em "Outra turma"). Entrando, o registro do
    /// que veio (sem senha, tokens nem dados pessoais) fica em Documentos/Atalaia, para conferir o
    /// formato das respostas.
    fn resposta_suap(&mut self, ui: &App, (r, registro): RespostaSuap) {
        let s = ui.global::<Sessao>();
        // Só no modo de depuração: o que o SUAP respondeu (sem senha, tokens nem dados pessoais) vai
        // para Documentos/Atalaia, para a equipe entender uma resposta inesperada.
        let gravar = |registro: &serde_json::Value| {
            let texto = serde_json::to_string_pretty(registro).unwrap_or_default();
            exportar::gravar(&atalaia_suap::nome_do_registro(), "json", texto.as_bytes())
        };
        let depuracao = atalaia_core::depuracao::ativo();
        // Pelo navegador, a matrícula só se conhece pela resposta do SUAP.
        let matricula = match &r {
            Ok(c) if !c.matricula.is_empty() => c.matricula.clone(),
            _ => self.login_matricula.clone(),
        };
        self.cancelar_suap = None;
        depurar(|| {
            let chamadas = match &r {
                Ok(c) => &c.chamadas,
                Err((_, ch)) => ch,
            };
            let mut t = format!(
                "SUAP respondeu para a matrícula {matricula}: {}",
                match &r {
                    Ok(c) => format!(
                        "entrou · tipo \"{}\" · servidor {} · {} vínculo(s) · {} diário(s)",
                        c.tipo_usuario,
                        c.servidor(),
                        c.vinculos.len(),
                        c.diarios.len()
                    ),
                    Err((f, _)) => format!("falhou · {f}"),
                }
            );
            for ch in chamadas {
                let corpo = ch.corpo.to_string();
                let corpo: String = corpo.chars().take(400).collect();
                t.push_str(&format!(
                    "\n  {} {} → {} em {} ms · {corpo}",
                    ch.metodo, ch.caminho, ch.status, ch.ms
                ));
            }
            t
        });
        // A equipe do Atalaia entra como professora, com turmas simuladas, na demonstração e no modo
        // de depuração (para testar o painel com a conta de aluno do SUAP).
        let da_equipe = (DEMONSTRACAO || atalaia_core::depuracao::ativo())
            && simulacao::da_equipe(&matricula, &self.simulacao);
        match r {
            Ok(c) if !atalaia_central::matricula_de_professor(&c.matricula) && !da_equipe => {
                // O critério é a matrícula devolvida pelo SUAP, não a conta do Windows ou o cargo.
                s.set_login_fase(4);
                s.set_login_senha("".into());
                if let Some(t) = c.token {
                    std::thread::spawn(move || {
                        atalaia_suap::oauth::revogar(&atalaia_suap::base_padrao(), &t)
                    });
                }
            }
            Ok(c) => {
                self.login_matricula = c.matricula.clone();
                if let Some(av) = &self.ao_vivo {
                    let autorizacao =
                        if da_equipe && !atalaia_central::matricula_de_professor(&c.matricula) {
                            // Contas da equipe no modo de demonstração não assumem o histórico de professores.
                            av.central.autorizar_entrada_local();
                            Ok(())
                        } else {
                            av.central.autorizar_professor(&c.matricula)
                        };
                    if let Err(erro) = autorizacao {
                        s.set_login_fase(3);
                        s.set_login_senha("".into());
                        self.info("user", "Identificação incompleta", &erro);
                        return;
                    }
                }
                self.carregar_historico();
                self.token_suap = c.token.clone();
                if !c.nome.is_empty() {
                    self.professor_nome = c.nome.split_whitespace().collect::<Vec<_>>().join(" ");
                    s.set_professor(primeiro_nome(&self.professor_nome).into());
                }
                s.set_login_fase(0);
                s.set_login_senha("".into());
                s.set_tela(0);
                if da_equipe && !atalaia_central::matricula_de_professor(&c.matricula) {
                    // Na demonstração e no modo de depuração: a equipe do Atalaia entra com turmas simuladas.
                    {
                        self.da_equipe = true;
                        self.turmas = simulacao::turmas_da_equipe(
                            &self.simulacao,
                            &matricula,
                            &self.professor_nome,
                        );
                        let origem = if self.simulacao.turmas.is_empty() {
                            "turmas de demonstração"
                        } else {
                            "turmas do simulacao.json"
                        };
                        self.info(
                            "user",
                            "Equipe do Atalaia",
                            &format!("Entrou com o SUAP de verdade; {origem}"),
                        );
                    }
                } else {
                    let diarios = match c.diarios.len() {
                        0 => "nenhum diário".to_string(),
                        1 => "1 diário".to_string(),
                        n => format!("{n} diários"),
                    };
                    let hoje = Local::now().weekday().num_days_from_sunday();
                    // No campus, o SUAP costuma não trazer a sala do diário: vale a sala desta mesa.
                    let sala_da_mesa = self
                        .lab_fixo
                        .as_ref()
                        .and_then(|p| self.labs.iter().find(|l| &l.prefixo == p))
                        .map(|l| l.nome.clone());
                    let t = diarios::turmas(
                        &c.diarios,
                        &self.professor_nome,
                        hoje,
                        self.lab_fixo.as_deref(),
                        sala_da_mesa.as_deref(),
                    );
                    depurar(|| {
                        format!(
                            "turmas do SUAP: {} hoje ({}), {} em outros dias",
                            t.hoje.len(),
                            t.hoje
                                .iter()
                                .map(|x| format!(
                                    "{} {} {} · {} alunos",
                                    x.sigla,
                                    x.horario,
                                    x.laboratorio,
                                    x.alunos.len()
                                ))
                                .collect::<Vec<_>>()
                                .join("; "),
                            t.outras.len()
                        )
                    });
                    let corpo = match (t.hoje.len(), t.outras.len()) {
                        (0, 0) => "Nenhum diário aberto. Use \"Outra turma\" ou crie a turma à mão"
                            .to_string(),
                        (0, n) => format!("Nenhuma aula hoje; {n} em \"Outra turma\""),
                        (1, _) => "1 turma hoje".to_string(),
                        (n, _) => format!("{n} turmas hoje"),
                    };
                    self.turmas = t.hoje;
                    self.outras_suap = t.outras;
                    self.info("user", &format!("Conta de servidor · {diarios}"), &corpo);
                }
                self.atualizar_turmas_hoje(ui);
                if depuracao {
                    self.exportado(gravar(&registro));
                }
            }
            Err((atalaia_suap::Falha::Credenciais, _)) => {
                s.set_login_fase(2);
                s.set_login_senha("".into());
            }
            Err((atalaia_suap::Falha::Negado, _)) => s.set_login_fase(6),
            Err((atalaia_suap::Falha::Expirou, _)) => s.set_login_fase(7),
            Err((atalaia_suap::Falha::Cancelado, _)) => s.set_login_fase(0),
            Err((falha, _)) => {
                s.set_login_fase(3);
                // Resposta estranha (não falta de internet): o registro ajuda a entender.
                if depuracao && matches!(falha, atalaia_suap::Falha::Resposta(_)) {
                    self.exportado(gravar(&registro));
                }
            }
        }
    }

    /// Entrada sem o SUAP: só o nome do professor; as turmas são criadas à mão.
    pub fn entrar_sem_suap(&mut self, ui: &App, nome: &str) {
        let nome = nome.trim();
        if nome.is_empty() {
            return;
        }
        if let Some(av) = &self.ao_vivo {
            av.central.autorizar_entrada_local();
        }
        self.historico.clear();
        self.modo_manual = true;
        self.professor_nome = nome.split_whitespace().collect::<Vec<_>>().join(" ");
        self.turmas.clear();
        let s = ui.global::<Sessao>();
        s.set_professor(primeiro_nome(nome).into());
        s.set_modo_manual(true);
        self.atualizar_turmas_hoje(ui);
        s.set_login_manual(false);
        s.set_login_fase(0);
        s.set_tela(0);
    }

    pub fn abrir_detalhes(&mut self, ui: &App, assento: usize, aba: i32) {
        let ocupado = self
            .sala
            .as_ref()
            .is_some_and(|s| assento < s.maquinas.len() && s.maquinas[assento].aluno.is_some());
        if ocupado {
            if let Some(av) = &self.ao_vivo {
                av.pedir_processos(assento);
                av.pedir_abas(assento);
            }
            self.v.detalhe = Some(assento);
            let s = ui.global::<Sessao>();
            s.set_detalhe_captura_sel(0);
            s.set_detalhe_busca("".into());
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
        // O painel de ocorrências simuladas só existe na demonstração.
        if modal == 8 && !DEMONSTRACAO {
            return;
        }
        self.lembrar_retorno(s.get_modal(), modal);
        if modal == 12 {
            self.carregar_historico();
            self.historico_ui(ui);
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
        if modal == 7 {
            s.set_relatorio_assento(-1);
        }
        if modal == 13 {
            s.set_outra_busca("".into());
            // Sem outros diários (ou sem o SUAP), abre direto em "Criar turma".
            let sem_diarios = self.modo_manual || (!DEMONSTRACAO && self.outras_suap.is_empty());
            s.set_outra_aba(if sem_diarios { 1 } else { 0 });
            self.outras_ui(ui);
        }
        s.set_modal(modal);
    }
}

/// Evento do aluno pedindo para continuar a avaliação (depende da decisão do professor).
fn e_pedido_de_volta(tipo: &TipoEvento) -> bool {
    matches!(tipo, TipoEvento::Outro(t) if t == "volta_pedida")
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
    let dia = [
        "Segunda-feira",
        "Terça-feira",
        "Quarta-feira",
        "Quinta-feira",
        "Sexta-feira",
        "Sábado",
        "Domingo",
    ][agora.weekday().num_days_from_monday() as usize];
    let mes = [
        "janeiro",
        "fevereiro",
        "março",
        "abril",
        "maio",
        "junho",
        "julho",
        "agosto",
        "setembro",
        "outubro",
        "novembro",
        "dezembro",
    ][agora.month0() as usize];
    format!("{dia}, {} de {mes}", agora.day())
}

/// Começo de um hash, para mostrar e anotar na ata.
fn curto(hash: &str) -> String {
    hash.chars().take(12).collect()
}

/// "Prof. Ricardo" a partir do nome completo (vazio sem nome).
fn primeiro_nome(nome: &str) -> String {
    match nome
        .split_whitespace()
        .find(|p| !p.eq_ignore_ascii_case("prof.") && !p.eq_ignore_ascii_case("prof"))
    {
        Some(primeiro) => format!("Prof. {primeiro}"),
        None => String::new(),
    }
}

fn plural(n: usize, um: &str, varios: &str) -> String {
    if n == 1 {
        format!("1 {um}")
    } else {
        format!("{n} {varios}")
    }
}

/// O seletor de arquivo do sistema; devolve o nome e o texto do arquivo escolhido.
fn escolher_arquivo(titulo: &str, so_json: bool) -> Option<(String, String)> {
    let dialogo = rfd::FileDialog::new().set_title(titulo);
    let dialogo = if so_json {
        dialogo.add_filter("JSON", &["json"])
    } else {
        dialogo.add_filter(
            "Planilha ou lista (CSV, JSON, TXT)",
            &["csv", "json", "txt"],
        )
    };
    let caminho = dialogo.pick_file()?;
    let bytes = std::fs::read(&caminho).ok()?;
    // Planilhas salvas pelo Excel no Windows costumam vir em Latin-1, não UTF-8.
    let texto = String::from_utf8(bytes.clone())
        .unwrap_or_else(|_| bytes.iter().map(|&b| b as char).collect());
    let nome = caminho
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    Some((nome, texto.trim_start_matches('\u{feff}').to_string()))
}

/// Conteúdo do `atalaia-pareamento.txt`: o código, o comando de instalação e os laboratórios
/// (o `atalaia-instalador` lê esta última parte para mostrar a planta).
fn texto_pareamento(
    codigo: &str,
    endereco: Option<String>,
    porta: u16,
    lab: Option<&str>,
    labs: &[lab::Laboratorio],
) -> String {
    let endereco = endereco.unwrap_or_else(|| "<IP deste computador>".into());
    // Sem laboratório escolhido, o técnico troca o marcador pelo prefixo (a lista vai junto).
    let prefixos: Vec<&str> = labs.iter().map(|l| l.prefixo.as_str()).collect();
    let lab = lab
        .map(str::to_string)
        .unwrap_or_else(|| format!("<{}>", prefixos.join(" ou ")));
    format!(
        "Código de pareamento do Atalaia\r\n\r\n{codigo}\r\n\r\n\
         Em cada computador do laboratório, num terminal de administrador:\r\n\r\n\
         atalaia-agente instalar --codigo {codigo} --laboratorio {lab} --pc <número do PC>\r\n\r\n\
         O agente acha o painel sozinho na rede. Se não achar, acrescente --painel {endereco}:{porta}\r\n\r\n\
         Ou abra este arquivo no atalaia-instalador, que mostra a planta e chama o comando.\r\n\r\n\
         --- laboratórios (para o instalador) ---\r\n{labs}",
        labs = lab::escrever(labs).replace('\n', "\r\n"),
    )
}

/// `atalaia --pareamento ARQUIVO`: grava o arquivo de pareamento sem abrir o painel (técnico que
/// prepara a instalação dos agentes). O código é o mesmo que o painel mostra.
fn gravar_pareamento(arquivo: &str, laboratorio: Option<&str>) -> Result<(), String> {
    let pasta = atalaia_central::pasta_padrao();
    let codigo = atalaia_central::codigo_da_pasta(&pasta)?;
    let labs_arquivo = config::arquivo_labs();
    let labs = labs_arquivo
        .as_ref()
        .and_then(|a| std::fs::read_to_string(a).ok())
        .map(|t| lab::ler(&t))
        .unwrap_or_else(lab::padrao);
    let laboratorio = laboratorio.map(|l| l.trim().to_uppercase());
    if let Some(l) = &laboratorio {
        if !labs.iter().any(|x| x.prefixo.eq_ignore_ascii_case(l)) {
            let prefixos: Vec<&str> = labs.iter().map(|x| x.prefixo.as_str()).collect();
            return Err(format!(
                "laboratório {l} não existe; use um destes: {}",
                prefixos.join(", ")
            ));
        }
    }
    let texto = texto_pareamento(
        &codigo,
        atalaia_central::endereco_local(),
        atalaia_central::PORTA_AGENTES,
        laboratorio.as_deref(),
        &labs,
    );
    std::fs::write(arquivo, texto).map_err(|e| format!("{arquivo}: {e}"))
}

/// `atalaia --preparar-mesa [--chave-em PASTA]`: o Setup chama na instalação do PC da mesa do
/// professor, como administrador (no Ubuntu, o técnico chama pelo `pkexec`). Cria a central na pasta do computador (ou aproveita a que já
/// existe, numa atualização) e grava a chave de instalação dos alunos em PASTA.
/// Instalação do PC da mesa (pelo Setup): fixa o laboratório deste computador, cria a central na
/// pasta do computador e grava a chave de instalação do laboratório (`atalaia-chave-LAB03.atalaia`).
fn preparar_mesa(
    destino: Option<&str>,
    laboratorio: Option<&str>,
    professores: &[String],
) -> Result<std::path::PathBuf, String> {
    let pasta = atalaia_central::pasta_da_mesa().ok_or("este sistema não tem a pasta da mesa")?;
    std::fs::create_dir_all(&pasta).map_err(|e| {
        let root = if cfg!(windows) {
            ""
        } else {
            " (rode como administrador: pkexec atalaia-painel --preparar-mesa ...)"
        };
        format!("{}: {e}{root}", pasta.display())
    })?;
    if let Some(lab) = laboratorio.map(str::trim).filter(|l| !l.is_empty()) {
        let aceito = lab.chars().count() <= 32
            && lab
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !aceito {
            return Err(format!(
                "laboratório \"{lab}\": use só letras, números, - e _ (ex.: LAB03)"
            ));
        }
        atalaia_central::fixar_laboratorio(&pasta, lab)?;
    }
    let fixo = atalaia_central::laboratorio_da_mesa();
    let labs_arquivo = pasta.join("laboratorios.txt");
    let mut labs = match std::fs::read_to_string(&labs_arquivo) {
        Ok(texto) => lab::ler(&texto),
        Err(_) => lab::padrao(),
    };
    // A chave leva a planta só do laboratório da mesa (que entra no arquivo, se for novo).
    let da_chave = match &fixo {
        Some(prefixo) => {
            let meu = lab::so_o_da_mesa(labs.clone(), prefixo);
            if !labs.iter().any(|l| l.prefixo.eq_ignore_ascii_case(prefixo)) {
                let mut novo = meu[0].clone();
                novo.id = labs.iter().map(|l| l.id).max().unwrap_or(0) + 1;
                labs.push(novo);
            }
            meu
        }
        None => labs.clone(),
    };
    let _ = std::fs::write(&labs_arquivo, lab::escrever(&labs));
    let chave = atalaia_central::chave::da_pasta(
        &pasta,
        fixo.as_deref().unwrap_or(""),
        &lab::escrever(&da_chave),
        &Local::now().format("%d/%m/%Y %H:%M").to_string(),
    )?;
    liberar_para_os_professores(&pasta, professores)?;
    depurar(|| {
        format!(
            "preparar mesa: laboratório {} · chave para {:?}",
            fixo.as_deref().unwrap_or("nenhum"),
            destino
        )
    });
    let mut tentativas: Vec<std::path::PathBuf> =
        destino.map(std::path::PathBuf::from).into_iter().collect();
    // Pasta sem permissão de escrita (CD, pendrive travado): a área de trabalho pública.
    if let Some(publico) = std::env::var_os("PUBLIC") {
        tentativas.push(std::path::PathBuf::from(publico).join("Desktop"));
    }
    let mut ultimo_erro = "sem pasta para gravar a chave".to_string();
    for pasta in tentativas {
        match atalaia_central::chave::gravar(&chave, &pasta) {
            Ok(arquivo) => {
                proteger_chave(&arquivo);
                return Ok(arquivo);
            }
            Err(erro) => ultimo_erro = erro,
        }
    }
    Err(ultimo_erro)
}

/// Grupo do sistema das contas que usam o painel na mesa do Ubuntu (o pacote o cria).
#[cfg(unix)]
const GRUPO_DA_MESA: &str = "atalaia";

/// Ubuntu: a preparação roda como root (pelo `pkexec`), mas o painel roda com a conta de quem
/// entra na mesa. A central do laboratório (segredo de pareamento, certificado, avaliações) fica
/// só para o root e o grupo `atalaia`: pasta `root:atalaia` 2770, arquivos 0660. Outra conta do
/// computador (um aluno que use a mesa) não lê nem troca nada. Entram no grupo as contas dadas em
/// `--professor` e quem pediu a preparação; as outras, com `sudo adduser CONTA atalaia`.
#[cfg(unix)]
fn liberar_para_os_professores(pasta: &std::path::Path, contas: &[String]) -> Result<(), String> {
    let gid = grupo_da_mesa()?;
    let mut contas: Vec<String> = contas.to_vec();
    if let Some(quem) = conta_de_quem_pediu() {
        contas.push(quem);
    }
    for conta in contas
        .iter()
        .filter(|c| !c.is_empty() && c.as_str() != "root")
    {
        let valida = conta.len() <= 32
            && conta
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
        if !valida {
            return Err(format!("conta \"{conta}\" inválida"));
        }
        let ok = std::process::Command::new("usermod")
            .args(["-aG", GRUPO_DA_MESA, conta])
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            return Err(format!(
                "não consegui pôr a conta {conta} no grupo {GRUPO_DA_MESA}"
            ));
        }
        println!(
            "Conta {conta} no grupo {GRUPO_DA_MESA}: ela abre o painel deste laboratório (vale a partir do próximo login)."
        );
    }
    proteger(pasta, Some(gid))
}

#[cfg(not(unix))]
fn liberar_para_os_professores(_pasta: &std::path::Path, _contas: &[String]) -> Result<(), String> {
    Ok(()) // no Windows, o Setup cria a pasta com a permissão
}

/// Pasta 2770 (o grupo passa para o que for criado dentro) e arquivos 0660, dono root:grupo.
#[cfg(unix)]
fn proteger(pasta: &std::path::Path, gid: Option<u32>) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let ajustar = |caminho: &std::path::Path, modo: u32| -> Result<(), String> {
        if let Some(gid) = gid {
            std::os::unix::fs::chown(caminho, Some(0), Some(gid))
                .map_err(|e| format!("{}: {e}", caminho.display()))?;
        }
        std::fs::set_permissions(caminho, std::fs::Permissions::from_mode(modo))
            .map_err(|e| format!("{}: {e}", caminho.display()))
    };
    ajustar(pasta, 0o2770)?;
    for item in std::fs::read_dir(pasta)
        .map_err(|e| format!("{}: {e}", pasta.display()))?
        .flatten()
    {
        match item.file_type() {
            Ok(t) if t.is_dir() => proteger(&item.path(), gid)?,
            Ok(t) if t.is_file() => ajustar(&item.path(), 0o660)?,
            _ => {}
        }
    }
    Ok(())
}

/// O número do grupo `atalaia`; cria o grupo se o pacote não criou (instalação sem o `.deb`).
#[cfg(unix)]
fn grupo_da_mesa() -> Result<u32, String> {
    let procurar = || {
        std::fs::read_to_string("/etc/group")
            .ok()?
            .lines()
            .find_map(|linha| {
                let mut campos = linha.split(':');
                (campos.next()? == GRUPO_DA_MESA)
                    .then(|| campos.nth(1)?.parse::<u32>().ok())
                    .flatten()
            })
    };
    if let Some(gid) = procurar() {
        return Ok(gid);
    }
    let _ = std::process::Command::new("groupadd")
        .args(["--system", GRUPO_DA_MESA])
        .status();
    procurar().ok_or_else(|| format!("não consegui criar o grupo {GRUPO_DA_MESA}"))
}

/// A conta de quem chamou o `pkexec` ou o `sudo`.
#[cfg(unix)]
fn conta_de_quem_pediu() -> Option<String> {
    if let Some(conta) = std::env::var("SUDO_USER").ok().filter(|c| !c.is_empty()) {
        return Some(conta);
    }
    let uid = std::env::var("PKEXEC_UID").ok()?;
    std::fs::read_to_string("/etc/passwd")
        .ok()?
        .lines()
        .find_map(|linha| {
            let campos: Vec<&str> = linha.split(':').collect();
            (campos.len() > 2 && campos[2] == uid).then(|| campos[0].to_string())
        })
}

/// A chave gravada numa pasta comum do computador: só o root e o grupo leem (num pendrive FAT a
/// permissão não existe, e o erro é ignorado).
#[cfg(unix)]
fn proteger_chave(arquivo: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(gid) = grupo_da_mesa() {
        let _ = std::os::unix::fs::chown(arquivo, Some(0), Some(gid));
    }
    let _ = std::fs::set_permissions(arquivo, std::fs::Permissions::from_mode(0o640));
}

#[cfg(not(unix))]
fn proteger_chave(_arquivo: &std::path::Path) {}

/// Linha no registro de depuração do painel (só com o modo de depuração ligado).
fn depurar(texto: impl FnOnce() -> String) {
    atalaia_core::depuracao::anotar_com("painel", texto);
}

fn main() -> Result<(), slint::PlatformError> {
    // Ubuntu: o que o painel cria na pasta da mesa (o diário do banco) fica com o grupo da mesa,
    // para a próxima conta do grupo também gravar.
    #[cfg(unix)]
    if atalaia_central::pasta_da_mesa().is_some_and(|p| p.is_dir()) {
        unsafe { libc::umask(0o007) };
    }
    let argumentos: Vec<String> = std::env::args().collect();
    // Antes de abrir a central, ler registros, criar a janela ou oferecer entrada sem SUAP.
    if let Err(erro) = acesso::conferir(&argumentos) {
        eprintln!("atalaia: {erro}");
        rfd::MessageDialog::new()
            .set_title("Atalaia · acesso restrito")
            .set_description(&erro)
            .set_level(rfd::MessageLevel::Warning)
            .show();
        std::process::exit(1);
    }
    atalaia_core::depuracao::anotar_partida("painel", env!("CARGO_PKG_VERSION"));
    if argumentos.iter().any(|a| a == "--diagnostico") {
        println!(
            "{}",
            atalaia_central::diagnostico::rodar(env!("CARGO_PKG_VERSION"))
        );
        return Ok(());
    }
    if argumentos.iter().any(|a| a == "--preparar-mesa") {
        let destino = argumentos
            .iter()
            .position(|a| a == "--chave-em")
            .and_then(|j| argumentos.get(j + 1));
        let laboratorio = argumentos
            .iter()
            .position(|a| a == "--laboratorio")
            .and_then(|j| argumentos.get(j + 1));
        // `--professor CONTA` (Ubuntu): conta que abre o painel; pode repetir ou separar por vírgula.
        let professores: Vec<String> = argumentos
            .windows(2)
            .filter(|par| par[0] == "--professor")
            .flat_map(|par| {
                par[1]
                    .split(',')
                    .map(|c| c.trim().to_string())
                    .collect::<Vec<_>>()
            })
            .collect();
        match preparar_mesa(
            destino.map(String::as_str),
            laboratorio.map(String::as_str),
            &professores,
        ) {
            Ok(arquivo) => println!("Chave de instalação: {}", arquivo.display()),
            Err(erro) => {
                depurar(|| format!("preparar mesa falhou: {erro}"));
                eprintln!("atalaia: {erro}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    if let Some(i) = argumentos.iter().position(|a| a == "--pareamento") {
        let arquivo = argumentos
            .get(i + 1)
            .filter(|a| !a.starts_with("--"))
            .map(String::as_str)
            .unwrap_or("atalaia-pareamento.txt");
        let laboratorio = argumentos
            .iter()
            .position(|a| a == "--laboratorio")
            .and_then(|j| argumentos.get(j + 1));
        if let Err(erro) = gravar_pareamento(arquivo, laboratorio.map(String::as_str)) {
            eprintln!("atalaia: {erro}");
            std::process::exit(1);
        }
        return Ok(());
    }
    renderizador::configurar()?;
    let ui = App::new()?;
    let s = ui.global::<Sessao>();

    match std::env::var("ATALAIA_TEMA").as_deref() {
        Ok("claro") => ui.global::<Theme>().set_modo(0),
        Ok("escuro") => ui.global::<Theme>().set_modo(1),
        _ => {}
    }

    // Cenas de captura de tela (`ATALAIA_CENA`): só na demonstração, que tem dados para mostrar.
    let cena = if DEMONSTRACAO {
        std::env::var("ATALAIA_CENA").ok()
    } else {
        None
    };
    if !DEMONSTRACAO && std::env::var_os("ATALAIA_CENA").is_some() {
        eprintln!(
            "atalaia: ATALAIA_CENA só vale na versão de demonstração (--features demonstracao)"
        );
    }
    s.set_demonstracao(DEMONSTRACAO);
    s.set_depuracao(atalaia_core::depuracao::ativo());
    let turmas = turmas_iniciais();
    let anteriores = historico_de_demonstracao(&turmas);
    s.set_saudacao(saudacao().into());
    s.set_professor(primeiro_nome(professor_inicial()).into());
    s.set_data_hoje(data_de_hoje().into());
    s.set_turmas(ModelRc::new(VecModel::from(
        turmas.iter().map(turma_ui).collect::<Vec<_>>(),
    )));

    let labs_arquivo = if cena.is_none() {
        config::arquivo_labs()
    } else {
        None
    };
    let lab_fixo = if cena.is_none() {
        atalaia_central::laboratorio_da_mesa()
    } else {
        None
    };
    let mut labs = labs_arquivo
        .as_ref()
        .and_then(|a| std::fs::read_to_string(a).ok())
        .map(|t| lab::ler(&t))
        .unwrap_or_else(lab::padrao);
    if let Some(fixo) = &lab_fixo {
        labs = lab::so_o_da_mesa(labs, fixo);
    }
    s.set_lab_fixo(lab_fixo.clone().unwrap_or_default().into());
    depurar(|| {
        format!(
            "partida do painel · laboratório da mesa {} · laboratórios {:?} · pasta da central {}",
            lab_fixo.as_deref().unwrap_or("nenhum"),
            labs.iter().map(|l| l.prefixo.clone()).collect::<Vec<_>>(),
            atalaia_central::pasta_padrao().display()
        )
    });
    let estado = Rc::new(RefCell::new(Estado {
        turmas,
        turmas_manuais: config::TurmasManuais::carregar(cena.is_none()),
        sala: None,
        v: Visao::nova(),
        m: Modelos::novo(&ui),
        toasts: Vec::new(),
        prox_toast: 1,
        desfazer: Vec::new(),
        // As cenas de captura não leem nem gravam as preferências do usuário.
        prefs: config::Prefs::carregar(cena.is_none()),
        config_itens: Rc::new(VecModel::default()),
        config_pendente: false,
        atender: Vec::new(),
        ver_pedido: Vec::new(),
        abrir: Vec::new(),
        historico: anteriores,
        relatorio_anterior: relatorio_anterior::RelatorioAnterior::default(),
        prox_registro: 1000,
        historico_pendente: false,
        retorno: None,
        espera_suap: None,
        suap_real: None,
        cancelar_suap: None,
        token_suap: None,
        professor_nome: professor_inicial().to_string(),
        queda: None,
        labs,
        labs_arquivo,
        editando: None,
        outras: Vec::new(),
        modo_manual: false,
        ao_vivo: None,
        lab_fixo,
        login_matricula: String::new(),
        outras_suap: Vec::new(),
        simulacao: simulacao::carregar(),
        da_equipe: false,
    }));
    {
        let mut e = estado.borrow_mut();
        e.aplicar_prefs(&ui);
        // Máquinas de verdade, a não ser na demonstração com as cenas ou ATALAIA_SIMULADO=1.
        let simulado = DEMONSTRACAO
            && (cena.is_some() || std::env::var("ATALAIA_SIMULADO").is_ok_and(|v| v == "1"));
        if !simulado {
            match ao_vivo::AoVivo::ligar() {
                Ok(av) => {
                    depurar(|| {
                        format!(
                            "central ligada · código para a porta {} · farol {:?} · endereço {}",
                            av.central.porta(),
                            av.central.farol(),
                            av.central.endereco_local().unwrap_or_default()
                        )
                    });
                    e.ao_vivo = Some(av);
                    // Avaliações anteriores: as do banco da central (o prazo de guarda vale aqui).
                    e.carregar_historico();
                }
                Err(erro) => {
                    depurar(|| format!("central NÃO ligou: {erro}"));
                    // Ubuntu: a central da mesa é só do grupo `atalaia`.
                    let sem_acesso = cfg!(target_os = "linux")
                        && atalaia_central::pasta_da_mesa()
                            .filter(|p| p.is_dir())
                            .is_some_and(|p| std::fs::read_dir(p).is_err());
                    if sem_acesso {
                        e.toast(1, "triangle-alert", "Esta conta não usa o painel deste laboratório",
                                "Peça ao técnico para pôr a conta no grupo atalaia (sudo adduser CONTA atalaia) e entre de novo.");
                    } else {
                        let depois = if DEMONSTRACAO {
                            "O painel segue em demonstração."
                        } else {
                            "Feche e abra o Atalaia de novo."
                        };
                        e.toast(
                            1,
                            "wifi-off",
                            "Sem conexão com os agentes",
                            &format!("{erro}. {depois}"),
                        );
                    }
                }
            }
        }
    }

    // ---- janela sem moldura
    {
        let f = ui.as_weak();
        ui.on_janela_arrastar(move || {
            if let Some(u) = f.upgrade() {
                janela::arrastar(u.window());
            }
        });
        let f = ui.as_weak();
        ui.on_janela_minimizar(move || {
            if let Some(u) = f.upgrade() {
                janela::minimizar(u.window());
            }
        });
        let f = ui.as_weak();
        ui.on_janela_maximizar(move || {
            if let Some(u) = f.upgrade() {
                janela::alternar_maximizar(u.window());
            }
        });
        let f = ui.as_weak();
        ui.on_janela_fechar(move || {
            if let Some(u) = f.upgrade() {
                janela::fechar(u.window());
            }
        });
    }

    // ---- modalidade da última entrada: ações de teclado (Esc, Ctrl+Shift+D, Enter) não animam modais
    {
        use slint::winit_030::winit::event::{ElementState, WindowEvent};
        use slint::winit_030::{EventResult, WinitWindowAccessor};
        let fraco = ui.as_weak();
        ui.window().on_winit_window_event(move |_, evento| {
            // O sistema mudou a escala (outro monitor): o tamanho escolhido vai por cima.
            if let WindowEvent::ScaleFactorChanged { .. } = evento {
                let f = fraco.clone();
                Timer::single_shot(Duration::ZERO, move || {
                    if let Some(u) = f.upgrade() {
                        aplicar_escala(&u);
                    }
                });
            }
            // Entrada pelo navegador: quem foi ao navegador e voltou para o Atalaia sem terminar
            // (fechou a aba, desistiu) vê de novo o botão de entrar. A escuta continua: se o SUAP
            // confirmar depois, a entrada segue normalmente.
            if let WindowEvent::Focused(foco) = evento {
                if let Some(u) = fraco.upgrade() {
                    let s = u.global::<Sessao>();
                    if s.get_login_fase() != 5 {
                        FOI_AO_NAVEGADOR.store(false, Ordering::Relaxed);
                    } else if !*foco {
                        FOI_AO_NAVEGADOR.store(true, Ordering::Relaxed);
                    } else if FOI_AO_NAVEGADOR.swap(false, Ordering::Relaxed) {
                        s.set_login_fase(0);
                    }
                }
            }
            let teclado = match evento {
                WindowEvent::KeyboardInput { event, .. }
                    if event.state == ElementState::Pressed =>
                {
                    Some(true)
                }
                WindowEvent::MouseInput {
                    state: ElementState::Pressed,
                    ..
                }
                | WindowEvent::Touch(_) => Some(false),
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

    // ---- entrar no SUAP
    ligar!(on_entrar, |e, u| {
        let s = u.global::<Sessao>();
        let mat = s.get_login_matricula().trim().to_string();
        s.set_login_fase(1);
        if suap_simulado() {
            // Simulação: reproduz o formato da matrícula, sem autenticação real.
            let ok = (atalaia_central::matricula_de_professor(&mat)
                || simulacao::da_equipe(&mat, &e.simulacao))
                && s.get_login_senha().chars().count() >= 4;
            e.espera_suap = Some(if ok { ESPERA_SUAP } else { ESPERA_SUAP + 100 });
            return;
        }
        // SUAP de verdade, fora da linha da janela; a resposta chega no tique.
        e.login_matricula = mat.clone();
        depurar(|| {
            format!(
                "entrar no SUAP ({}) com a matrícula {mat}",
                atalaia_suap::base_padrao()
            )
        });
        let senha = s.get_login_senha().to_string();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let base = atalaia_suap::base_padrao();
            let r = atalaia_suap::coletar(&base, &mat, &senha);
            let registro = atalaia_suap::registro(&base, &r);
            let _ = tx.send((r, registro));
        });
        e.suap_real = Some(rx);
    });
    ligar!(on_entrar_navegador, |e, u| {
        let s = u.global::<Sessao>();
        s.set_login_fase(5);
        // Uma tentativa anterior ainda escutando (o professor voltou e clicou de novo): para.
        if let Some(c) = e.cancelar_suap.take() {
            c.store(true, Ordering::Relaxed);
        }
        if suap_simulado() {
            e.espera_suap = Some(ESPERA_SUAP + 2);
            return;
        }
        // Abre o SUAP no navegador e espera a volta (até 5 minutos), fora da linha da janela.
        let cancelar = Arc::new(AtomicBool::new(false));
        e.cancelar_suap = Some(cancelar.clone());
        depurar(|| {
            format!(
                "entrar no SUAP pelo navegador ({}), aplicativo {}",
                atalaia_suap::base_padrao(),
                atalaia_suap::oauth::client_id()
            )
        });
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let base = atalaia_suap::base_padrao();
            let r = atalaia_suap::entrar_pelo_navegador(
                &base,
                Duration::from_secs(300),
                &cancelar,
                atalaia_suap::oauth::abrir_navegador,
            );
            let registro = atalaia_suap::registro(&base, &r);
            let _ = tx.send((r, registro));
        });
        e.suap_real = Some(rx);
    });
    ligar!(on_cancelar_entrada, |e, u| {
        u.global::<Sessao>().set_login_fase(0);
        e.espera_suap = None;
        e.suap_real = None;
        if let Some(c) = e.cancelar_suap.take() {
            c.store(true, Ordering::Relaxed);
        }
    });
    ligar!(on_sair, |e, u| {
        e.sair(&u);
    });
    ligar!(on_entrar_manual, |e, u| {
        let nome = u.global::<Sessao>().get_login_nome().to_string();
        e.entrar_sem_suap(&u, &nome);
    });

    // ---- preparar a avaliação
    ligar!(on_voltar_turmas, |e, u| {
        e.sala = None;
        e.retorno = None;
        let s = u.global::<Sessao>();
        s.set_modal(0);
        s.set_tela(0);
    });
    ligar!(on_abrir_painel, |e, u| {
        e.v.lugar_aluno = None;
        let s = u.global::<Sessao>();
        s.set_modal(0);
        s.set_tela(1);
    });
    ligar!(on_voltar_preparacao, |e, u| {
        if e.sala
            .as_ref()
            .is_some_and(|s| s.fase == FaseSessao::Preparando)
        {
            e.labs_ui(&u);
            let s = u.global::<Sessao>();
            s.set_modal(0);
            s.set_confirmar_inicio(false);
            s.set_prep_etapa(1);
            s.set_tela(3);
        }
    });
    ligar!(on_prep_titulo_editado, |e, _u, t| {
        if let Some(sala) = &mut e.sala {
            sala.titulo = t.trim().to_string();
        }
    });
    ligar!(on_prep_duracao_passo, |e, _u, d| {
        if let Some(sala) = &mut e.sala {
            sala.duracao_min = (sala.duracao_min as i32 + d).clamp(15, 300) as u32;
        }
    });
    ligar!(on_escolher_lab, |e, u, i| {
        let lab = e.labs.get(i as usize).cloned();
        if let Some(lab) = lab.filter(|l| e.sala.as_ref().is_some_and(|s| s.lab.id != l.id)) {
            e.usar_lab(lab);
        }
        e.labs_ui(&u);
    });
    ligar!(on_editar_lab, |e, u, i| {
        e.editar_lab(&u, i);
    });
    ligar!(on_ed_nome, |e, u, t| {
        if let Some((_, l)) = &mut e.editando {
            l.nome = t.trim().to_string();
        }
        e.editor_ui(&u);
    });
    ligar!(on_ed_prefixo, |e, u, t| {
        if let Some(fixo) = &e.lab_fixo {
            u.global::<Sessao>()
                .set_ed_prefixo_texto(fixo.as_str().into());
            return;
        }
        if let Some((_, l)) = &mut e.editando {
            l.prefixo = t.trim().to_uppercase().replace(' ', "");
        }
        e.editor_ui(&u);
    });
    ligar!(on_ed_tamanho, |e, u, f, esq, dir| {
        if let Some((_, l)) = &mut e.editando {
            l.redimensionar(f.max(1) as u8, esq.max(0) as u8, dir.max(0) as u8);
        }
        e.editor_ui(&u);
    });
    ligar!(on_alternar_basico, |e, _u, i| {
        let Some(sala) = &mut e.sala else { return };
        let Some(b) = sala.sites_basicos.get_mut(i as usize) else {
            return;
        };
        b.ligado = !b.ligado;
        let (nome, ligado) = (b.nome.clone(), b.ligado);
        e.info(
            "globe",
            if ligado {
                "Liberado de novo"
            } else {
                "Deixou de ser liberado"
            },
            &nome,
        );
    });
    ligar!(on_ed_formato, |e, u, u_| {
        if let Some((_, l)) = &mut e.editando {
            l.mudar_formato(if u_ { Formato::U } else { Formato::Fileiras });
        }
        e.editor_ui(&u);
    });
    ligar!(on_ed_mesa, |e, u, m| {
        if let Some((_, l)) = &mut e.editando {
            l.mesa = match m {
                0 => Mesa::Esquerda,
                2 => Mesa::Direita,
                _ => Mesa::Centro,
            };
        }
        e.editor_ui(&u);
    });
    ligar!(on_ed_alternar, |e, u, i| {
        if let Some((_, l)) = &mut e.editando {
            let cols = l.colunas().max(1) as i32;
            l.alternar((i / cols) as u8, (i % cols) as u8);
        }
        e.editor_ui(&u);
    });
    ligar!(on_ed_salvar, |e, u| {
        let Some((pos, mut l)) = e.editando.take() else {
            return;
        };
        if l.prefixo.is_empty() {
            l.prefixo = "LAB".into();
        }
        let do_sala = e.sala.as_ref().is_some_and(|s| s.lab.id == l.id);
        match pos {
            Some(p) if p < e.labs.len() => e.labs[p] = l.clone(),
            _ => e.labs.push(l.clone()),
        }
        e.gravar_labs();
        // Um laboratório novo já fica escolhido; o da sala, editado, é recarregado.
        if pos.is_none() || do_sala {
            e.usar_lab(l.clone());
        }
        e.labs_ui(&u);
        u.global::<Sessao>().set_modal(0);
        e.info(
            "check",
            if pos.is_none() {
                "Laboratório criado"
            } else {
                "Laboratório salvo"
            },
            &format!("{} · {}", l.nome, l.resumo()),
        );
    });
    ligar!(on_ed_excluir, |e, u| {
        let Some((Some(p), _)) = e.editando.take() else {
            return;
        };
        if e.labs.len() <= 1 || p >= e.labs.len() {
            return;
        }
        let removido = e.labs.remove(p);
        e.gravar_labs();
        if e.sala.as_ref().is_some_and(|s| s.lab.id == removido.id) {
            let primeiro = e.labs[0].clone();
            e.usar_lab(primeiro);
        }
        e.labs_ui(&u);
        u.global::<Sessao>().set_modal(0);
        e.info("trash2", "Laboratório excluído", &removido.nome);
    });
    ligar!(on_lugares_modo, |e, _u, marcados| {
        e.v.lugar_aluno = None;
        if let Some(sala) = &mut e.sala {
            // Ao marcar pela primeira vez, já sai com uma distribuição para ajustar.
            if marcados && sala.lugares.iter().all(|l| l.is_none()) {
                sala.distribuir(Distribuicao::Alfabetica);
            }
            sala.lugares_marcados = marcados;
        }
    });
    ligar!(on_distribuir, |e, _u, modo| {
        e.v.lugar_aluno = None;
        if let Some(sala) = &mut e.sala {
            sala.distribuir(match modo {
                0 => Distribuicao::Alfabetica,
                1 => Distribuicao::Espacada,
                _ => Distribuicao::Aleatoria,
            });
        }
    });
    ligar!(on_limpar_lugares, |e, _u| {
        e.v.lugar_aluno = None;
        if let Some(sala) = &mut e.sala {
            sala.limpar_lugares();
        }
    });
    ligar!(on_lugar_clicado, |e, _u, i| {
        let Some(sala) = &mut e.sala else { return };
        let i = i as usize;
        if i >= sala.lugares.len() {
            return;
        }
        match e.v.lugar_aluno {
            // Clicar de novo no próprio lugar desfaz a escolha.
            Some(a) if sala.lugares[i] == Some(a) => e.v.lugar_aluno = None,
            Some(a) if sala.maquinas[i].online => {
                sala.colocar(a, i);
                e.v.lugar_aluno = None;
            }
            Some(_) => {
                let pc = sala.assentos[i].pc.clone();
                e.info(
                    "power",
                    "Máquina desligada",
                    &format!("{pc} não ligou hoje. Escolha outra."),
                );
            }
            None => e.v.lugar_aluno = sala.lugares[i],
        }
    });
    ligar!(on_aluno_sem_lugar_clicado, |e, _u, a| {
        let a = a as usize;
        e.v.lugar_aluno = if e.v.lugar_aluno == Some(a) {
            None
        } else {
            Some(a)
        };
    });
    ligar!(on_tirar_lugar, |e, _u, i| {
        let Some(sala) = &mut e.sala else { return };
        let alvo = if i < 0 {
            e.v.lugar_aluno.and_then(|a| sala.lugar_de(a))
        } else {
            Some(i as usize)
        };
        if let Some(a) = alvo {
            sala.tirar(a);
        }
        e.v.lugar_aluno = None;
    });

    // ---- outra turma
    ligar!(on_outra_buscar, |e, u, _t| {
        e.outras_ui(&u);
    });
    ligar!(on_outra_escolher, |e, u, i| {
        if let Some(turma) = e.outras.get(i as usize).cloned() {
            e.preparar(&u, turma);
        }
    });
    ligar!(on_manual_lista_editada, |e, u, t| {
        let _ = e;
        u.global::<Sessao>()
            .set_manual_reconhecidos(suap::ler_lista(&t, "").len() as i32);
    });
    ligar!(on_criar_turma_manual, |e, u| {
        let s = u.global::<Sessao>();
        let mut turma = suap::turma_manual(
            &s.get_manual_sigla(),
            &s.get_manual_disciplina(),
            &s.get_manual_curso(),
            &s.get_manual_lista(),
            s.get_manual_esperados().max(1) as usize,
        );
        turma.professor = e.professor_nome.clone();
        if let Err(erro) = e.turmas_manuais.guardar(turma.clone()) {
            depurar(|| format!("turma manual: {erro}"));
            e.toast(
                1,
                "triangle-alert",
                "Turma criada para esta sessão",
                "Não foi possível salvar a turma.",
            );
        }
        e.atualizar_turmas_hoje(&u);
        for campo in [
            Sessao::set_manual_sigla,
            Sessao::set_manual_disciplina,
            Sessao::set_manual_curso,
            Sessao::set_manual_lista,
        ] {
            campo(&s, SharedString::new());
        }
        s.set_manual_reconhecidos(0);
        e.preparar(&u, turma);
    });

    // ---- navegação
    ligar!(on_escolher_turma, |e, u, i| {
        e.abrir_turma(&u, i as usize);
    });
    ligar!(on_trocar_turma, |e, u| {
        let ativa = e
            .sala
            .as_ref()
            .is_some_and(|s| matches!(s.fase, FaseSessao::EmAndamento | FaseSessao::Pausada));
        if ativa {
            e.info(
                "info",
                "Avaliação em andamento",
                "Encerre a avaliação antes de trocar de turma",
            );
        } else {
            e.sala = None;
            e.retorno = None;
            let s = u.global::<Sessao>();
            s.set_modal(0);
            s.set_tela(0);
        }
    });
    ligar!(on_abrir_modal, |e, u, n| {
        e.abrir_modal(&u, n);
    });
    ligar!(on_fechar_modal, |e, u| {
        let s = u.global::<Sessao>();
        if s.get_modal() == 16 {
            e.relatorio_anterior = relatorio_anterior::RelatorioAnterior::default();
            s.set_relatorio_grupos(ModelRc::default());
            s.set_relatorio_visiveis(ModelRc::default());
        }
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
    ligar!(on_iniciar, |e, u| {
        e.pedir_inicio(&u);
    });
    ligar!(on_iniciar_agora, |e, u| {
        if e.sala
            .as_ref()
            .is_some_and(|s| s.fase == FaseSessao::Preparando)
        {
            e.iniciar_avaliacao(&u);
        }
    });
    ligar!(on_regra_rapida, |e, _u, id, valor| {
        let Some(sala) = &mut e.sala else { return };
        match id.as_str() {
            "internet-livre" => sala.internet_livre = valor,
            "navegador" => sala.politica_navegador = valor,
            "bloquear" => sala.bloqueio_ativo = valor,
            outro => {
                if let Some(categoria) = outro.strip_prefix("categoria:") {
                    for p in sala
                        .programas
                        .iter_mut()
                        .filter(|p| p.categoria == categoria)
                    {
                        p.ativo = valor;
                    }
                }
            }
        }
    });
    ligar!(on_pausar, |e, _u| {
        if let Some(sala) = &mut e.sala {
            if let Some(av) = &e.ao_vivo
                && let Err(erro) = av.central.pausar()
            {
                e.toast(2, "triangle-alert", "Não deu para pausar", &erro);
                return;
            }
            sala.pausar();
            e.info(
                "pause",
                "Avaliação pausada",
                "O cronômetro parou; o monitoramento continua",
            );
        }
    });
    ligar!(on_retomar, |e, _u| {
        if let Some(sala) = &mut e.sala {
            if let Some(av) = &e.ao_vivo
                && let Err(erro) = av.central.retomar()
            {
                e.toast(2, "triangle-alert", "Não deu para retomar", &erro);
                return;
            }
            sala.retomar();
            e.info("play", "Avaliação retomada", "");
        }
    });
    ligar!(on_encerrar, |e, u| {
        e.encerrar_avaliacao(&u, false);
    });
    ligar!(on_mais_tempo, |e, _u| {
        if let Some(sala) = &mut e.sala {
            let min = e.prefs.get("tempo_extra");
            if let Some(av) = &e.ao_vivo {
                let _ = av.central.mais_tempo(min as u32);
            }
            sala.adicionar_tempo(min as u32);
            e.info(
                "clock-plus",
                &format!("+{min} minutos"),
                "Tempo de avaliação estendido",
            );
        }
    });

    // ---- chamados
    ligar!(on_proximo_chamado, |e, u| {
        e.proximo_chamado(&u);
    });
    ligar!(on_atender_chamado, |e, _u| {
        if let Some(a) = e.v.detalhe {
            e.atender(a);
        }
    });

    // ---- avaliação que ficou aberta (o painel fechou no meio dela)
    ligar!(on_voltar_aberta, |e, u| {
        e.voltar_a_aberta(&u);
    });
    ligar!(on_encerrar_aberta, |e, _u| {
        e.encerrar_aberta();
    });

    // ---- avaliações anteriores
    ligar!(on_historico_filtrar, |e, u, _i| {
        e.historico_ui(&u);
    });
    ligar!(on_historico_abrir, |e, u, id| {
        e.abrir_relatorio_anterior(&u, id as u32);
    });
    ligar!(on_relatorio_anterior_filtrar, |e, u| {
        e.relatorio_anterior.atualizar(&u);
    });
    ligar!(on_relatorio_anterior_escolher, |e, u, i| {
        e.relatorio_anterior.escolher(&u, i);
    });
    ligar!(on_historico_exportar, |e, _u, id| {
        if let Some(r) = e.historico.iter().find(|r| r.id == id as u32).cloned() {
            e.exportar_registro(&r);
        }
    });
    ligar!(on_relatorio_anterior_exportar, |e, u| {
        if let Some(r) = e.relatorio_anterior.registro.as_ref() {
            let (eventos, escopo) = e.relatorio_anterior.exportacao(&u);
            let dados = exportar::registro_pdf_com_escopo(r, &eventos, &escopo);
            let nome = format!("{} {} recorte", r.sigla, r.data.format("%Y-%m-%d"));
            e.salvar_relatorio(&nome, "pdf", &dados);
        }
    });
    ligar!(on_historico_apagar, |e, u, id| {
        if let Some(pos) = e.historico.iter().position(|r| r.id == id as u32) {
            let registro = e.historico.remove(pos);
            let corpo = format!("{} · {}", registro.sigla, registro.data.format("%d/%m/%Y"));
            e.historico_ui(&u);
            e.feito(
                "trash2",
                "Avaliação apagada",
                &corpo,
                Desfazer::Registro { pos, registro },
            );
        }
    });

    // ---- grade
    // Setas entre os assentos: só lê a planta que já está na tela.
    {
        let fraco = ui.as_weak();
        s.on_proxima_celula(move |pos, dx, dy| {
            let Some(u) = fraco.upgrade() else { return pos };
            let s = u.global::<Sessao>();
            let colunas = (s.get_lab_esquerda() + s.get_lab_direita()).max(1);
            let (celulas, assentos) = (s.get_celulas(), s.get_assentos());
            let ocupada = |p: i32| {
                p >= 0
                    && celulas
                        .row_data(p as usize)
                        .filter(|&i| i >= 0)
                        .and_then(|i| assentos.row_data(i as usize))
                        .is_some_and(|a| a.ocupado)
            };
            proxima_celula(pos, dx, dy, colunas, celulas.row_count() as i32, ocupada)
        });
    }
    ligar!(on_assento_clicado, |e, u, id, multi| {
        let a = id as usize;
        if let Some(de) = e.v.movendo.take() {
            e.mover_maquina(de, a);
            return;
        }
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
            e.feito(
                "x",
                "Seleção limpa",
                &plural(n, "aluno", "alunos"),
                Desfazer::Selecao(antes),
            );
        }
    });
    ligar!(on_busca_editada, |e, _u, texto| {
        e.v.busca = texto.to_string();
    });

    // ---- feed
    ligar!(on_filtro_feed_mudou, |_e, _u, _i| {});
    ligar!(on_abrir_detalhes, |e, u, a| {
        if a >= 0 {
            e.abrir_detalhes(&u, a as usize, 0);
        }
    });

    // ---- detalhes do aluno
    ligar!(on_autorizar_volta, |e, _u| {
        e.decidir_volta(true);
    });
    ligar!(on_recusar_volta, |e, _u| {
        e.decidir_volta(false);
    });
    ligar!(on_marcar_visto, |e, _u| {
        if let Some(a) = e.v.detalhe {
            e.marcar_visto(a);
        }
    });
    ligar!(on_encerrar_processo, |e, _u, pid| {
        if let (Some(sala), Some(a)) = (&mut e.sala, e.v.detalhe) {
            let nome = sala.maquinas[a]
                .processos
                .iter()
                .find(|p| p.pid == pid as u32)
                .map(|p| p.nome.clone());
            if let (Some(nome), Some(av)) = (nome.clone(), &e.ao_vivo) {
                av.pedir_encerrar(a, pid as u32, nome.clone());
                let pc = sala.assentos[a].pc.clone();
                e.info("circle-x", &format!("Encerrando {nome}…"), &pc);
            } else if let Some(nome) = nome {
                sala.encerrar_processo(a, pid as u32);
                let pc = sala.assentos[a].pc.clone();
                e.info("circle-x", &format!("{nome} encerrado"), &pc);
            }
        }
    });
    ligar!(on_capturar_tela, |e, u| {
        if let (Some(sala), Some(a)) = (&mut e.sala, e.v.detalhe) {
            // Sob demanda e só durante a avaliação (edital, 3.3 b).
            if !e.prefs.liga("captura")
                || !matches!(sala.fase, FaseSessao::EmAndamento | FaseSessao::Pausada)
            {
                return;
            }
            if let Some(av) = &e.ao_vivo {
                av.pedir_captura(a);
                let pc = sala.assentos[a].pc.clone();
                e.info("camera", "Aguardando autorização do aluno", &format!("{pc} · O aluno revisará a imagem tirada no momento do pedido. Não solicite conteúdo de conversas ou senhas; a autorização não elimina esse risco."));
                return;
            }
            sala.capturar_tela(a);
            let (tipo, texto) = visao::tela_atual(sala, a);
            let hora = Local::now().format("%H:%M:%S").to_string();
            // A mais recente primeiro; guarda as últimas 12 do aluno.
            let lista = e.v.capturas.entry(a).or_default();
            lista.insert(0, visao::Captura::simulada(tipo, texto, hora));
            lista.truncate(12);
            u.global::<Sessao>().set_detalhe_captura_sel(0);
            let pc = sala.assentos[a].pc.clone();
            e.info("camera", "Captura salva no histórico", &pc);
        }
    });
    ligar!(on_abrir_captura, |e, _u, i| {
        let arquivo =
            e.v.detalhe
                .and_then(|a| e.v.capturas.get(&a))
                .and_then(|lista| lista.get(i.max(0) as usize))
                .and_then(|c| c.arquivo.clone());
        if let Some(arquivo) = arquivo {
            exportar::abrir(&arquivo);
        }
    });
    ligar!(on_mover_iniciar, |e, u| {
        if let (Some(a), Some(_)) = (e.v.detalhe, &e.ao_vivo) {
            e.v.movendo = Some(a);
            e.v.detalhe = None;
            e.retorno = None;
            u.global::<Sessao>().set_modal(0);
        }
    });
    ligar!(on_mover_cancelar, |e, _u| {
        e.v.movendo = None;
    });
    ligar!(on_conferir_registro, |e, _u| {
        let (Some(sala), Some(av)) = (&mut e.sala, &e.ao_vivo) else {
            return;
        };
        match av.conferir_registro(sala) {
            Ok(c) if c.integro => {
                let corpo = format!(
                    "{} · último hash {}",
                    plural(c.total, "evento", "eventos"),
                    curto(&c.hash_final)
                );
                e.toast(0, "shield-check", "Registro íntegro", &corpo);
            }
            Ok(c) => {
                let onde = match (c.falha_em, c.lacre_confere) {
                    (Some(seq), _) => format!("O evento {seq} não confere com a cadeia."),
                    (None, Some(false)) => {
                        "Eventos foram apagados ou trocados depois do encerramento.".to_string()
                    }
                    _ => "A cadeia de hash não confere.".to_string(),
                };
                e.toast(2, "shield-alert", "Registro alterado", &onde);
            }
            Err(erro) => {
                e.toast(
                    1,
                    "shield-alert",
                    "Não foi possível conferir o registro",
                    &erro,
                );
            }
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
            if let Some(av) = &e.ao_vivo {
                av.central.bloquear_telas(&av.alvos(&[a]), bloquear, "");
            }
            sala.bloquear_telas(&[a], bloquear);
            let nome = sala
                .aluno_do_assento(a)
                .map(|x| x.nome_curto())
                .unwrap_or_default();
            if bloquear {
                e.info("lock", "Tela bloqueada", &nome);
            } else {
                e.info("lock-open", "Tela desbloqueada", &nome);
            }
        }
    });

    // Cancelar a prova de um aluno: só pelo modal do aluno. Nas máquinas de verdade, a central
    // bloqueia a tela com o aviso e grava o cancelamento no registro.
    ligar!(on_cancelar_prova_detalhe, |e, _u| {
        let (Some(sala), Some(a)) = (&mut e.sala, e.v.detalhe) else {
            return;
        };
        let nome = sala
            .aluno_do_assento(a)
            .map(|x| x.nome_curto())
            .unwrap_or_default();
        if let Some(av) = &e.ao_vivo
            && let Some(maquina) = av.maquina_do_assento(a)
        {
            av.central.cancelar_prova(&maquina, &nome);
        }
        if sala.cancelar_prova(a).is_some() {
            e.info("circle-x", "Prova cancelada", &nome);
        }
    });

    // ---- sites permitidos
    ligar!(on_adicionar_site, |e, _u, texto| {
        let site = match importar::site(&texto) {
            Ok(site) => site,
            Err(motivo) => {
                e.info("info", "Não é um endereço de site", motivo);
                return;
            }
        };
        let dominio = site.dominio;
        if let Some(sala) = &mut e.sala {
            if let Some(cobre) = importar::ja_coberto(&dominio, &sala.sites_permitidos) {
                let corpo = if cobre == dominio {
                    dominio.clone()
                } else {
                    format!("{dominio} já entra por {cobre}")
                };
                e.info("info", "Esse site já está liberado", &corpo);
            } else {
                let conflito = sala
                    .programas
                    .iter()
                    .filter(|p| p.ativo)
                    .filter_map(|p| atalaia_core::catalogo::item_da_regra(&p.executavel))
                    .flat_map(|item| item.dominios)
                    .any(|proibido| {
                        let cobre = |a: &str, b: &str| {
                            a == b || a.strip_suffix(b).is_some_and(|p| p.ends_with('.'))
                        };
                        cobre(&dominio, proibido) || cobre(proibido, &dominio)
                    });
                sala.sites_permitidos.push(dominio.clone());
                let detalhe = match (conflito, site.descartado) {
                    (true, _) => "O site e seus subdomínios saíram dos proibidos.".into(),
                    (false, Some(caminho)) => format!("O caminho {caminho} não conta"),
                    (false, None) => String::new(),
                };
                e.info("globe", &format!("{dominio} liberado"), &detalhe);
            }
        }
    });
    {
        // Confere o texto antes de adicionar, para o modal mostrar o motivo e manter o que foi digitado.
        s.on_conferir_site(|texto| match importar::site(&texto) {
            Ok(_) => SharedString::new(),
            Err(motivo) => motivo.into(),
        });
    }
    ligar!(on_remover_site, |e, _u, dominio| {
        if let Some(sala) = &mut e.sala {
            if let Some(pos) = sala
                .sites_permitidos
                .iter()
                .position(|d| d.as_str() == dominio.as_str())
            {
                sala.sites_permitidos.remove(pos);
                e.feito(
                    "globe",
                    "Site removido da lista",
                    &dominio,
                    Desfazer::Site {
                        pos,
                        dominio: dominio.to_string(),
                    },
                );
            }
        }
    });

    // ---- programas bloqueados
    ligar!(on_alternar_programa, |e, _u, i, ativo| {
        if let Some(p) = e
            .sala
            .as_mut()
            .and_then(|s| s.programas.get_mut(i as usize))
        {
            p.ativo = ativo;
            let nome = p.nome.clone();
            e.info(
                "ban",
                &nome,
                if ativo {
                    "Bloqueio ativado"
                } else {
                    "Bloqueio desativado"
                },
            );
        }
    });
    ligar!(on_abrir_marketplace, |e, _u| {
        if let Err(erro) =
            atalaia_suap::oauth::abrir_navegador("https://marketplace.visualstudio.com/vscode")
        {
            e.info(
                "globe",
                "Não deu para abrir o Marketplace",
                &erro.to_string(),
            );
        }
    });
    ligar!(on_programas_buscar, |e, _u, t| {
        e.v.busca_programas = t.to_string();
    });
    ligar!(on_adicionar_programa, |e, _u, texto, extensao| {
        match importar::programa(&texto, extensao) {
            Some(r) => {
                let (nome, exe) = (r.nome.clone(), r.executavel.clone());
                if e.adicionar_regra(r) {
                    e.info("ban", &format!("{nome} bloqueado"), &exe);
                } else {
                    e.info("info", "Já está na lista", &exe);
                }
            }
            None => e.info(
                "info",
                "Não deu para entender",
                "Digite o nome do executável ou o identificador da extensão",
            ),
        }
    });
    ligar!(on_remover_programa, |e, _u, i| {
        if let Some(sala) = &mut e.sala {
            if (i as usize) < sala.programas.len() {
                let r = sala.programas.remove(i as usize);
                e.info("trash2", "Tirado da lista", &r.nome);
            }
        }
    });
    ligar!(on_importar, |e, u, tipo| {
        e.importar(&u, &tipo);
    });
    ligar!(on_bloqueio_ativo_mudou, |e, _u, ativo| {
        if let Some(sala) = &mut e.sala {
            sala.bloqueio_ativo = ativo;
            if ativo {
                e.info(
                    "zap",
                    "Bloqueio ativo",
                    "Processos da lista são encerrados automaticamente",
                );
            } else {
                e.info(
                    "zap",
                    "Bloqueio desativado",
                    "As ocorrências são apenas registradas",
                );
            }
        }
    });

    // ---- transmissão
    ligar!(on_iniciar_transmissao, |e, u| {
        // Ainda só simulada: existe na demonstração, sem as máquinas de verdade.
        if !DEMONSTRACAO || e.ao_vivo.is_some() {
            return;
        }
        let s = u.global::<Sessao>();
        if let Some(sala) = &mut e.sala {
            let lista = alvos(sala, &e.v, s.get_alvo() == 1);
            if lista.is_empty() {
                e.info(
                    "info",
                    "Nenhum aluno para receber a transmissão",
                    "Selecione alunos na grade ou aguarde as entradas",
                );
            } else {
                let modo = if s.get_tx_modo() == 0 {
                    ModoTransmissao::TelaCheia
                } else {
                    ModoTransmissao::Janela
                };
                sala.encerrar_transmissao();
                sala.iniciar_transmissao(&lista, modo);
                s.set_modal(0);
                e.info(
                    "screen-share",
                    "Transmissão iniciada",
                    &format!("Para {}", plural(lista.len(), "aluno", "alunos")),
                );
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
                e.info(
                    "info",
                    "Nenhum aluno para receber a mensagem",
                    "Selecione alunos na grade ou aguarde as entradas",
                );
            } else if e.ao_vivo.as_ref().is_some_and(|av| {
                av.central
                    .enviar_mensagem(&av.alvos(&lista), &texto, &e.professor_nome)
                    == 0
            }) {
                e.info(
                    "info",
                    "Nenhuma máquina recebeu",
                    "O agente destas máquinas ainda não mostra mensagens",
                );
            } else {
                sala.enviar_mensagem(&lista, &texto);
                s.set_modal(if e.v.msg_unico.take().is_some() { 1 } else { 0 });
                s.set_msg_texto("".into());
                e.info(
                    "send",
                    "Mensagem enviada",
                    &format!("Para {}", plural(lista.len(), "aluno", "alunos")),
                );
            }
        }
    });
    ligar!(on_bloquear_telas, |e, u, bloquear| {
        let s = u.global::<Sessao>();
        if let Some(sala) = &mut e.sala {
            let lista = alvos(sala, &e.v, s.get_alvo() == 1);
            if lista.is_empty() {
                e.info(
                    "info",
                    "Nenhum aluno para bloquear",
                    "Selecione alunos na grade ou aguarde as entradas",
                );
            } else if e
                .ao_vivo
                .as_ref()
                .is_some_and(|av| av.central.bloquear_telas(&av.alvos(&lista), bloquear, "") == 0)
            {
                e.info(
                    "info",
                    "Nenhuma tela mudou",
                    "O agente destas máquinas ainda não bloqueia a tela",
                );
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
    ligar!(on_relatorio_agrupar, |_e, u, _i| {
        u.global::<Sessao>().set_relatorio_assento(-1);
    });
    ligar!(on_exportar, |e, u, formato| {
        if let (Some(av), Some(sala)) = (&e.ao_vivo, &mut e.sala) {
            av.lacrar(sala);
        }
        let Some(sala) = &e.sala else { return };
        let nome = format!(
            "{} {}",
            sala.turma.sigla,
            chrono::Local::now().format("%Y-%m-%d %Hh%M")
        );
        let selecao = u.global::<Sessao>();
        let assento = usize::try_from(selecao.get_relatorio_assento()).ok();
        if assento.is_some_and(|a| a >= sala.maquinas.len()) {
            return;
        }
        let agrupamento = if selecao.get_relatorio_grupo() == 1 {
            relatorio::Agrupamento::PorMaquina
        } else {
            relatorio::Agrupamento::PorAluno
        };
        let nome = if let Some(a) = assento {
            format!("{nome} PC-{}", a + 1)
        } else {
            nome
        };
        if formato.as_str() == "CSV" {
            // BOM para o Excel reconhecer os acentos.
            let mut b = "\u{feff}".as_bytes().to_vec();
            b.extend(relatorio::csv_filtrado(sala, agrupamento, assento).into_bytes());
            e.salvar_relatorio(&nome, "csv", &b);
        } else {
            let pdf = exportar::relatorio_pdf_filtrado(sala, agrupamento, assento);
            e.salvar_relatorio(&nome, "pdf", &pdf);
        }
    });

    // ---- demonstração (as ocorrências simuladas só existem na versão Demo)
    ligar!(on_demo, |e, _u, i| {
        if !DEMONSTRACAO {
            return;
        }
        let alvo = e.v.selecao.iter().next().copied();
        if let (Some(sala), Some(tipo)) = (&mut e.sala, Demo::TODOS.get(i as usize)) {
            match sala.demo(*tipo, alvo) {
                Some(id) => e.avisar_eventos(&[id]),
                None => e.info(
                    "info",
                    "Nenhum aluno na sala",
                    "Inicie a avaliação e aguarde as entradas",
                ),
            }
        }
    });
    ligar!(on_simular_queda, |e, u| {
        if DEMONSTRACAO && e.sala.is_some() && e.queda.is_none() {
            e.queda = Some((0, QUEDA_SEG, Vec::new()));
            u.global::<Sessao>().set_modal(0);
        }
    });
    ligar!(on_avancar_60, |e, _u| {
        if !DEMONSTRACAO {
            return;
        }
        if let Some(sala) = &mut e.sala {
            let ids: Vec<u64> = (0..60).flat_map(|_| sala.passo()).collect();
            e.avisar_eventos(&ids);
            e.info("timer", "Simulação avançada em 60 s", "");
        }
    });

    // ---- toasts
    ligar!(on_dispensar_toast, |e, _u, id| {
        e.dispensar(id);
    });
    // ---- configurações
    ligar!(on_config_buscar, |e, u, _t| {
        e.config_ui(&u, true);
    });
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
            // Sem o SUAP, "Entrar com o SUAP" volta à entrada normal.
            "sincronizar" if e.modo_manual => e.sair(&u),
            "sobre" => e.abrir_modal(&u, 15),
            "sincronizar" if DEMONSTRACAO => {
                let n = e.turmas.len();
                e.info(
                    "rotate-ccw",
                    "Turmas sincronizadas",
                    &format!("{n} turmas hoje no SUAP"),
                );
            }
            // As turmas vêm do SUAP a cada entrada (a senha não fica guardada): entrar de novo busca.
            "sincronizar" => {
                if e.sala.as_ref().is_some_and(|s| {
                    matches!(s.fase, FaseSessao::EmAndamento | FaseSessao::Pausada)
                }) {
                    e.info(
                        "info",
                        "Avaliação em andamento",
                        "Encerre a avaliação antes de buscar as turmas de novo",
                    );
                } else {
                    e.sair(&u);
                    e.info(
                        "rotate-ccw",
                        "Entre de novo com o SUAP",
                        "As turmas são buscadas a cada entrada",
                    );
                }
            }
            "apagar" => {
                // As avaliações encerradas saem do banco da central, com os eventos e as capturas.
                let mut apagadas = 0;
                let mut falha = None;
                let pendentes = e.desfazer.iter().filter_map(|(_, d)| match d {
                    Desfazer::Registro { registro, .. } => registro.sessao_id.clone(),
                    _ => None,
                });
                let ids: Vec<String> = e
                    .historico
                    .iter()
                    .filter_map(|r| r.sessao_id.clone())
                    .chain(pendentes)
                    .collect();
                if let Some(av) = &e.ao_vivo {
                    for id in ids {
                        match av.central.apagar_sessao(&id) {
                            Ok(()) => apagadas += 1,
                            Err(erro) => falha = Some(erro),
                        }
                    }
                }
                e.desfazer
                    .retain(|(_, d)| !matches!(d, Desfazer::Registro { .. }));
                e.historico.clear();
                e.carregar_historico();
                e.historico_ui(&u);
                match falha {
                    Some(erro) => {
                        e.toast(2, "triangle-alert", "Nem tudo foi apagado", &erro);
                    }
                    None => e.info(
                        "trash2",
                        "Dados apagados",
                        &format!(
                            "{} e as capturas removidas deste computador",
                            plural(apagadas, "avaliação", "avaliações")
                        ),
                    ),
                }
            }
            "sair" => {
                e.sair(&u);
            }
            "exportar_config" => e.exportar_config(),
            "chave" => e.salvar_chave(),
            "nova_chave" => e.gerar_nova_chave(),
            "importar_config" => e.importar(&u, "config"),
            "restaurar" => {
                let antes = e.prefs.clone();
                e.prefs.restaurar();
                e.aplicar_prefs(&u);
                e.config_ui(&u, true);
                e.feito(
                    "rotate-ccw",
                    "Configurações restauradas",
                    "Todas as opções voltaram ao padrão",
                    Desfazer::Config(antes),
                );
            }
            _ => {}
        }
    });
    ligar!(on_acao_toast, |e, u, id| {
        let ocorrencia = e
            .toasts
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.ocorrencia);
        if let Some((evento, hora)) = ocorrencia {
            e.dispensar(id);
            if let Some(a) = e
                .sala
                .as_ref()
                .and_then(|s| s.evento(evento))
                .filter(|ev| ev.hora == hora)
                .and_then(|ev| ev.assento)
            {
                e.abrir_detalhes(&u, a, 0);
                e.redesenhar(&u);
            }
            return;
        }
        if let Some(pos) = e.ver_pedido.iter().position(|(t, _, _)| *t == id) {
            let (toast, assento, pedido) = e.ver_pedido.remove(pos);
            e.dispensar(toast);
            match assento {
                Some(a) => e.abrir_detalhes(&u, a, 0),
                None => e.decidir_pedido(&pedido, true),
            }
            return;
        }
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
    ligar!(on_desfazer, |e, _u| {
        e.desfazer(None);
    });

    // ---- cena inicial (capturas de tela) ou boas-vindas
    #[cfg(feature = "demonstracao")]
    if let Some(cena) = &cena {
        let mut e = estado.borrow_mut();
        cenas::montar(&ui, &mut e, cena);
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
            if let Some(resposta) = e.suap_real.as_ref().and_then(|rx| rx.try_recv().ok()) {
                e.suap_real = None;
                e.resposta_suap(&u, resposta);
            }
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
                    e.professor_nome = suap::PROFESSOR.to_string();
                    let s = u.global::<Sessao>();
                    s.set_login_fase(0);
                    s.set_login_senha("".into());
                    s.set_tela(0);
                    e.atualizar_turmas_hoje(&u);
                } else {
                    e.espera_suap = Some(n - 1);
                }
            }
            e.ao_vivo_tique();
            e.aberta_ui(&u);
            let campos = &mut *e;
            let Some(sala) = &mut campos.sala else { return };
            let mut ids = sala.passo();
            if let Some(av) = &mut campos.ao_vivo {
                ids.extend(av.recolher(sala));
            }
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
                e.info(
                    "wifi",
                    "Conexão restabelecida",
                    &format!(
                        "{} sincronizados",
                        plural(guardados.len(), "evento", "eventos")
                    ),
                );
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
        relogio_toasts.start(
            TimerMode::Repeated,
            Duration::from_millis(TOAST_PASSO_MS as u64),
            move || {
                let Some(u) = fraco.upgrade() else { return };
                let mut e = estado.borrow_mut();
                if !e.toasts.is_empty() {
                    e.passo_toasts(u.global::<Sessao>().get_toasts_hover());
                }
            },
        );
    }

    // A escala do monitor só existe com a janela aberta: o tamanho escolhido entra logo depois.
    {
        let f = ui.as_weak();
        Timer::single_shot(Duration::ZERO, move || {
            if let Some(u) = f.upgrade() {
                aplicar_escala(&u);
                caber_na_tela(&u, 20);
            }
        });
    }
    // Demonstração no modo de depuração, com matrícula e senha no simulacao.json: entra sozinho.
    if let Some((matricula, senha)) = estado.borrow().simulacao.entrar.clone() {
        depurar(|| format!("simulacao.json: entrada automática com a matrícula {matricula}"));
        s.set_login_matricula(matricula.into());
        s.set_login_senha(senha.into());
        let f = ui.as_weak();
        Timer::single_shot(Duration::from_millis(800), move || {
            if let Some(u) = f.upgrade() {
                u.global::<Sessao>().invoke_entrar();
            }
        });
    }
    let r = ui.run();
    // Avaliações apagadas que ainda esperavam o "Desfazer": o painel fechou, o apagar vale.
    let mut e = estado.borrow_mut();
    for (_, acao) in std::mem::take(&mut e.desfazer) {
        if let Desfazer::Registro { registro, .. } = acao {
            e.apagar_registro(&registro);
        }
    }
    r
}

/// A próxima célula com aluno a partir de `pos`, andando (dx, dy) numa planta de `colunas`.
/// dx ±99 vai à primeira ou à última da fileira. Sem nenhuma na direção, fica em `pos`.
fn proxima_celula(
    pos: i32,
    dx: i32,
    dy: i32,
    colunas: i32,
    total: i32,
    ocupada: impl Fn(i32) -> bool,
) -> i32 {
    let (linha, coluna) = (pos / colunas, pos % colunas);
    if dx.abs() == 99 {
        let mut c: Vec<i32> = (0..colunas)
            .map(|c| linha * colunas + c)
            .filter(|&p| ocupada(p))
            .collect();
        if dx > 0 {
            c.reverse();
        }
        return c.first().copied().unwrap_or(pos);
    }
    let fileiras = (total + colunas - 1) / colunas;
    let (mut l, mut c) = (linha + dy, coluna + dx);
    while l >= 0 && l < fileiras && c >= 0 && c < colunas {
        let p = l * colunas + c;
        if p < total && ocupada(p) {
            return p;
        }
        // Na vertical, se a coluna estiver vazia nesta fileira, tenta a mais perto ao lado.
        if dy != 0 {
            for d in 1..colunas {
                for c2 in [c - d, c + d] {
                    let p = l * colunas + c2;
                    if c2 >= 0 && c2 < colunas && p < total && ocupada(p) {
                        return p;
                    }
                }
            }
        }
        l += dy;
        c += dx;
    }
    pos
}

#[cfg(test)]
mod testes_versao {
    use super::*;

    /// A versão normal não traz nada inventado: nem turmas, nem avaliações anteriores, nem o
    /// professor fictício. Tudo isso só existe com `--features demonstracao`.
    #[test]
    #[cfg(not(feature = "demonstracao"))]
    fn versao_normal_sem_dados_de_demonstracao() {
        assert!(!DEMONSTRACAO);
        assert!(turmas_iniciais().is_empty());
        assert!(historico_de_demonstracao(&suap::turmas_de_hoje()).is_empty());
        assert_eq!(professor_inicial(), "");
        assert!(!suap_simulado());
    }

    #[test]
    #[cfg(feature = "demonstracao")]
    fn demonstracao_traz_os_dados_simulados() {
        assert!(DEMONSTRACAO);
        assert!(!turmas_iniciais().is_empty());
        assert!(!historico_de_demonstracao(&turmas_iniciais()).is_empty());
    }

    #[test]
    fn primeiro_nome_do_professor() {
        assert_eq!(primeiro_nome("Maria da Silva"), "Prof. Maria");
        assert_eq!(primeiro_nome("Prof. João"), "Prof. João");
        assert_eq!(primeiro_nome(""), "");
    }
}

#[cfg(test)]
mod testes_grade {
    use super::proxima_celula;

    #[test]
    fn setas_pulam_lugares_vazios() {
        // 2 fileiras × 4 colunas; só 0, 3, 5 e 6 têm aluno.
        let com_aluno = |p: i32| [0, 3, 5, 6].contains(&p);
        assert_eq!(proxima_celula(0, 1, 0, 4, 8, com_aluno), 3);
        assert_eq!(proxima_celula(3, 1, 0, 4, 8, com_aluno), 3);
        assert_eq!(proxima_celula(0, 0, 1, 4, 8, com_aluno), 5);
        assert_eq!(proxima_celula(3, 0, 1, 4, 8, com_aluno), 6);
        assert_eq!(proxima_celula(5, 99, 0, 4, 8, com_aluno), 6);
        assert_eq!(proxima_celula(6, -99, 0, 4, 8, com_aluno), 5);
    }
}

thread_local! {
    /// "Tamanho da interface" das configurações, por cima da escala do sistema.
    static ESCALA: std::cell::Cell<f32> = const { std::cell::Cell::new(1.0) };
}

/// Aplica o tamanho escolhido: a escala do monitor (do winit) vezes o das configurações.
/// Antes de a janela existir não há escala do monitor; `main` chama de novo depois.
/// Tela menor que o tamanho preferido do painel (1024×768, projetor, 1366×768 com a barra de
/// tarefas): a janela abre maximizada em vez de passar da borda. Nas maiores, abre centralizada.
fn caber_na_tela(ui: &App, tentativas: u32) {
    use slint::winit_030::WinitWindowAccessor;
    let janela = ui.window();
    let Some((origem, area)) = janela
        .with_winit_window(|w| {
            w.current_monitor()
                .or_else(|| w.primary_monitor())
                .map(|m| (m.position(), m.size()))
        })
        .flatten()
    else {
        // A janela do sistema ainda não existe no primeiro quadro: tenta de novo em seguida.
        if tentativas > 0 {
            let f = ui.as_weak();
            Timer::single_shot(Duration::from_millis(100), move || {
                if let Some(u) = f.upgrade() {
                    caber_na_tela(&u, tentativas - 1);
                }
            });
        }
        return;
    };
    let escala = janela.scale_factor();
    let (largura, altura) = (
        ui.get_largura_preferida() * escala,
        ui.get_altura_preferida() * escala,
    );
    // Folga para a barra de tarefas e as bordas.
    if largura + 32.0 > area.width as f32 || altura + 80.0 > area.height as f32 {
        janela.set_maximized(true);
    } else {
        let x = origem.x + ((area.width as f32 - largura) / 2.0) as i32;
        let y = origem.y + ((area.height as f32 - altura) / 2.0).max(0.0) as i32;
        janela.set_position(slint::PhysicalPosition::new(x, y));
    }
}

fn aplicar_escala(ui: &App) {
    use slint::winit_030::WinitWindowAccessor;
    let Some(base) = ui.window().with_winit_window(|w| w.scale_factor() as f32) else {
        return;
    };
    let scale_factor = base * ESCALA.get();
    if (ui.window().scale_factor() - scale_factor).abs() > 0.001 {
        ui.window()
            .dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor });
    }
}

#[cfg(all(test, unix))]
mod testes_mesa {
    use super::proteger;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn pasta_da_mesa_so_para_o_grupo() {
        let pasta = std::env::temp_dir().join(format!("atalaia-mesa-{}", std::process::id()));
        std::fs::create_dir_all(pasta.join("sub")).unwrap();
        std::fs::write(pasta.join("atalaia.db"), b"").unwrap();
        std::fs::write(pasta.join("sub/certificado.pem"), b"").unwrap();
        proteger(&pasta, None).unwrap();
        let modo =
            |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o7777;
        assert_eq!(modo(&pasta), 0o2770);
        assert_eq!(modo(&pasta.join("sub")), 0o2770);
        assert_eq!(modo(&pasta.join("atalaia.db")), 0o660);
        assert_eq!(modo(&pasta.join("sub/certificado.pem")), 0o660);
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
