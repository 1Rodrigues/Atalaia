//! Painel ligado à central: as máquinas de verdade no lugar do simulador.
//!
//! A `Sala` continua sendo o modelo da tela. Esta camada traduz o que a central manda
//! (máquinas, eventos, sessão) para a sala e repassa à central as ações do professor. Comandos
//! que esperam o agente (processos, captura...) rodam numa thread, e a resposta volta pela fila
//! `respostas`, recolhida no temporizador do painel.

use atalaia_central::{
    Central, Configuracao, MaquinaPublica, NovaSessao, Novidade, ResumoSessao, Sessao,
};
use atalaia_core::historico::{Ocorrencia, Registro};
use atalaia_core::{Aba, Aluno, Processo, Sala, Severidade, Tela, TipoEvento, Turma};
use chrono::{Local, TimeZone};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};

/// Resposta de um comando que rodou fora da thread da interface.
pub enum Resposta {
    Processos {
        assento: usize,
        resultado: Result<Vec<Processo>, String>,
    },
    Abas {
        assento: usize,
        resultado: Result<Vec<Aba>, String>,
    },
    Captura {
        assento: usize,
        resultado: Result<PathBuf, String>,
    },
    Encerrar {
        assento: usize,
        pid: u32,
        nome: String,
        resultado: Result<(), String>,
    },
}

pub struct AoVivo {
    pub central: Arc<Central>,
    /// Máquina → assento na planta.
    assento_de: HashMap<String, usize>,
    /// Máquinas que estão no lugar da instalação (as outras ocupam o primeiro assento livre).
    no_lugar: HashSet<String>,
    entrada: Sender<Resposta>,
    respostas: Receiver<Resposta>,
    /// Regras mandadas aos agentes na avaliação em andamento.
    politica_enviada: Option<Value>,
    /// Id da avaliação desta sala na central (fica depois de encerrar, para o relatório).
    sessao_id: Option<String>,
}

impl AoVivo {
    /// Liga a central. `Err` com o motivo (porta ocupada, por exemplo): o painel segue simulado.
    pub fn ligar() -> Result<AoVivo, String> {
        let av = AoVivo::com(Configuracao::default())?;
        av.central.bloquear_acesso();
        Ok(av)
    }

    pub fn com(configuracao: Configuracao) -> Result<AoVivo, String> {
        let central = Central::iniciar(configuracao)?;
        let (entrada, respostas) = mpsc::channel();
        Ok(AoVivo {
            central: Arc::new(central),
            assento_de: HashMap::new(),
            no_lugar: HashSet::new(),
            entrada,
            respostas,
            politica_enviada: None,
            sessao_id: None,
        })
    }

    pub fn maquina_do_assento(&self, assento: usize) -> Option<String> {
        self.assento_de
            .iter()
            .find(|(_, a)| **a == assento)
            .map(|(id, _)| id.clone())
    }

    /// Sala nova (turma escolhida): máquinas de verdade, nas posições delas.
    pub fn abrir(&mut self, sala: &mut Sala) {
        sala.ligar_ao_vivo();
        self.sessao_id = None;
        self.assento_de.clear();
        self.no_lugar.clear();
        let mut maquinas = self.central.maquinas();
        // Primeiro as que têm lugar, para as outras não ocuparem o assento delas.
        maquinas.sort_by_key(|m| m.local.is_none());
        for maquina in maquinas {
            self.atualizar_maquina(sala, &maquina);
        }
    }

    /// Avaliação que ficou correndo na central (o painel fechou no meio): a sala volta ao ponto em
    /// que ela está, com quem está em cada máquina e o que já aconteceu. Vale para a avaliação de
    /// id `sessao_id` ou, sem ele, para a que é desta turma.
    pub fn retomar(&mut self, sala: &mut Sala, sessao_id: Option<&str>) -> bool {
        let Some(sessao) = self.central.sessao() else {
            return false;
        };
        let desta = match sessao_id {
            Some(id) => sessao.id == id,
            None => sessao.turma == turma_da_sala(sala),
        };
        if !desta {
            return false;
        }
        let agora = atalaia_central::agora();
        let pausa_em_curso = sessao.pausada_em.map_or(0.0, |p| (agora - p).max(0.0));
        let decorrido =
            (agora - sessao.inicio - sessao.pausas_seg - pausa_em_curso).max(0.0) as u64;
        let inicio = Local
            .timestamp_opt(sessao.inicio as i64, 0)
            .single()
            .unwrap_or_else(Local::now);
        // O que chegou desde que o painel abriu já está no registro, que é lido inteiro abaixo.
        let _ = self.central.novidades();
        sala.titulo = sessao.nome.clone();
        sala.retomar_em_andamento(
            inicio,
            decorrido,
            sessao.duracao_min,
            sessao.pausada_em.is_some(),
        );
        restaurar_regras(sala, &sessao.politica);
        self.sessao_id = Some(sessao.id.clone());
        // As regras que valem nas máquinas são as da avaliação; só uma mudança do professor daqui
        // em diante manda outras.
        self.politica_enviada = Some(politica_da_sala(sala));
        for maquina in self.central.maquinas() {
            self.atualizar_maquina(sala, &maquina);
        }
        for evento in self.central.eventos(&sessao.id).unwrap_or_default() {
            self.aplicar_evento(sala, &evento);
        }
        true
    }

    /// Id da avaliação desta sala na central (iniciada ou retomada aqui).
    pub fn sessao_id(&self) -> Option<&str> {
        self.sessao_id.as_deref()
    }

    /// Avaliações encerradas guardadas no banco da central, da mais recente à mais antiga.
    pub fn historico(&self) -> Vec<Registro> {
        let sessoes = match self.central.sessoes() {
            Ok(s) => s,
            Err(erro) => {
                atalaia_core::depuracao::anotar(
                    "painel",
                    &format!("avaliações anteriores: {erro}"),
                );
                return Vec::new();
            }
        };
        sessoes
            .iter()
            .filter(|r| r.sessao.fim.is_some())
            .enumerate()
            .map(|(i, r)| registro_de(100_000 + i as u32, r))
            .collect()
    }

    pub fn ocorrencias(&self, sessao_id: &str) -> Result<Vec<Ocorrencia>, String> {
        let eventos = self.central.eventos(sessao_id)?;
        let participantes = self.central.participantes(sessao_id)?;
        let maquinas = self
            .central
            .maquinas()
            .into_iter()
            .map(|m| {
                let nome = m
                    .local
                    .map(|(lab, numero)| format!("{lab}-PC{numero:02}"))
                    .or(m.apelido)
                    .unwrap_or(m.hostname);
                (m.id, nome)
            })
            .collect();
        Ok(ocorrencias_do_registro(eventos, &participantes, &maquinas))
    }

    /// Aplica as novidades da central e devolve os ids dos eventos novos da sala (para os avisos).
    pub fn recolher(&mut self, sala: &mut Sala) -> Vec<u64> {
        let mut novos = Vec::new();
        // O cronômetro segue o relógio da avaliação, não a contagem de tiques: um painel travado,
        // suspenso ou ocupado perde tiques e ficaria minutos atrás do prazo das máquinas.
        if let Some((id, decorrido)) = self.central.relogio_da_sessao() {
            if self.sessao_id.as_deref() == Some(id.as_str())
                && matches!(
                    sala.fase,
                    atalaia_core::FaseSessao::EmAndamento | atalaia_core::FaseSessao::Pausada
                )
            {
                sala.decorrido_seg = decorrido;
            }
        }
        for novidade in self.central.novidades() {
            match novidade {
                Novidade::Maquina(maquina) => self.atualizar_maquina(sala, &maquina),
                // Só os eventos da avaliação desta sala: uma avaliação antiga que ficou aberta (o
                // painel caiu no meio) não se mistura com a preparação nem com a avaliação nova.
                Novidade::Evento(evento)
                    if self.sessao_id.as_deref() == Some(evento.sessao_id.as_str()) =>
                {
                    novos.extend(self.aplicar_evento(sala, &evento))
                }
                Novidade::Evento(_) => {}
                Novidade::Sessao(None) => {
                    // Prazo máximo atingido com a avaliação aberta: a central encerrou sozinha.
                    // O aviso pode ser o fim de uma avaliação anterior (encerrada pelo `iniciar`
                    // antes desta): só vale se a central não tem mais nenhuma em andamento.
                    if self.central.sessao().is_none()
                        && matches!(
                            sala.fase,
                            atalaia_core::FaseSessao::EmAndamento
                                | atalaia_core::FaseSessao::Pausada
                        )
                    {
                        sala.encerrar();
                    }
                }
                Novidade::Sessao(Some(_)) => {}
                Novidade::Esquecida(id) => {
                    if let Some(a) = self.assento_de.remove(&id) {
                        sala.maquinas[a].online = false;
                        sala.maquinas[a].tela = Tela::Desligada;
                    }
                }
            }
        }
        novos
    }

    pub fn respostas(&self) -> Vec<Resposta> {
        self.respostas.try_iter().collect()
    }

    // ------------------------------------------------------------------ máquinas

    /// Assento da máquina: o da instalação, se for deste laboratório e estiver livre; senão o
    /// primeiro assento sem máquina.
    fn posicionar(&mut self, sala: &Sala, maquina: &MaquinaPublica) -> Option<usize> {
        if let Some(&a) = self.assento_de.get(&maquina.id) {
            return Some(a);
        }
        let ocupado = |a: usize, mapa: &HashMap<String, usize>| mapa.values().any(|&x| x == a);
        let do_lab = maquina.local.as_ref().and_then(|(lab, pc)| {
            let mesmo = lab.eq_ignore_ascii_case(&sala.lab.prefixo)
                || lab.eq_ignore_ascii_case(&sala.lab.nome);
            let id = (*pc as usize).checked_sub(1)?;
            mesmo
                .then(|| sala.assentos.iter().position(|s| s.id == id))
                .flatten()
        });
        if let Some(a) = do_lab {
            // Uma máquina sem lugar que estava ali cede o assento.
            if let Some(intrusa) = self
                .assento_de
                .iter()
                .find(|(id, x)| **x == a && !self.no_lugar.contains(*id))
                .map(|(id, _)| id.clone())
            {
                self.assento_de.remove(&intrusa);
            }
            if !ocupado(a, &self.assento_de) {
                self.assento_de.insert(maquina.id.clone(), a);
                self.no_lugar.insert(maquina.id.clone());
                return Some(a);
            }
        }
        let livre = (0..sala.assentos.len()).find(|&a| !ocupado(a, &self.assento_de))?;
        self.assento_de.insert(maquina.id.clone(), livre);
        Some(livre)
    }

    fn atualizar_maquina(&mut self, sala: &mut Sala, maquina: &MaquinaPublica) {
        let Some(a) = self.posicionar(sala, maquina) else {
            return;
        };
        // Quem está na máquina: identificação da sessão ou, antes dela, o login do Windows.
        let participante = maquina.participante.clone().unwrap_or_default();
        sala.maquinas[a].nome_origem = match participante.nome_origem.as_deref() {
            Some("windows") => "Conta do Windows · não conferido",
            Some("aluno") => "Informado pelo aluno · não conferido",
            Some("professor") => "Informado pelo professor",
            Some("lista") => "Lista da turma",
            _ => "Aguardando identificação",
        }
        .into();
        // A conta do Windows só vale quando é a matrícula (contas genéricas como "aluno" não) e
        // a central não a recusou por estar em uso em outra máquina.
        let matricula = participante
            .matricula
            .filter(|m| !m.is_empty())
            .or(participante.usuario_so.filter(|u| {
                atalaia_central::parece_matricula(u) && maquina.recusada.as_ref() != Some(u)
            }));
        let em_sessao = matches!(
            sala.fase,
            atalaia_core::FaseSessao::EmAndamento | atalaia_core::FaseSessao::Pausada
        );
        if em_sessao && matricula.is_none() && maquina.recusada.is_some() {
            sala.maquinas[a].aluno = None;
        }
        if let (true, Some(matricula)) = (em_sessao, matricula) {
            let aluno =
                sala.aluno_por_matricula(&matricula, participante.nome.as_deref().unwrap_or(""));
            let m = &mut sala.maquinas[a];
            if m.aluno != Some(aluno) {
                m.aluno = Some(aluno);
                m.entrou_em.get_or_insert_with(Local::now);
                m.atrasado = sala.decorrido_seg > 600;
            }
        }
        let m = &mut sala.maquinas[a];
        m.online = maquina.conectada;
        m.tela = if !maquina.conectada {
            Tela::Desligada
        } else {
            tela_de(maquina.janela.as_ref())
        };
    }

    // ------------------------------------------------------------------ eventos

    fn aplicar_evento(&mut self, sala: &mut Sala, evento: &atalaia_central::Evento) -> Option<u64> {
        // O painel já registra o que o professor faz (iniciar, pausar, mensagem...).
        if evento.maquina_id == "painel"
            || matches!(
                evento.tipo.as_str(),
                "captura_tela"
                    | "processos_consultados"
                    | "chamado_atendido"
                    | "prova_cancelada"
                    | "monitoramento_iniciado"
                    | "monitoramento_encerrado"
                    | "matricula_informada"
                    | "site_consultado"
            )
        {
            return None;
        }
        let assento = self.assento_de.get(&evento.maquina_id).copied();
        let severidade = severidade_de(evento);
        let tipo = tipo_de(evento, sala.decorrido_seg > 600);
        let d = &evento.detalhes;
        if let Some(a) = assento {
            let m = &mut sala.maquinas[a];
            match evento.tipo.as_str() {
                "chamado" => m.chamou_em = Some(Local::now()),
                "chamado_cancelado" => m.chamou_em = None,
                "entrega" => {
                    m.entregou_em = Some(Local::now());
                    m.chamou_em = None;
                }
                _ => {}
            }
        }
        let quem = assento.and_then(|a| sala.aluno_do_assento(a).map(|x| x.nome_curto()));
        let onde = assento.map(|a| sala.assentos[a].pc.clone());
        let detalhe: Vec<String> = [quem, onde, resumo_detalhes(d)]
            .into_iter()
            .flatten()
            .filter(|t| !t.is_empty())
            .collect();
        let hora = Local
            .timestamp_opt(evento.ts as i64, 0)
            .single()
            .unwrap_or_else(Local::now);
        Some(sala.registrar_externo(
            assento,
            tipo,
            severidade,
            &evento.descricao,
            &detalhe.join(" · "),
            hora,
        ))
    }

    // ------------------------------------------------------------------ ações do professor

    /// Começa a avaliação na central com as regras e a lista da sala. Uma avaliação que ficou
    /// aberta (o painel fechou no meio) é encerrada antes, com os agentes avisados e o registro
    /// lacrado: devolve o nome dela, para o professor saber.
    pub fn iniciar(&mut self, sala: &Sala, professor: &str) -> Result<Option<String>, String> {
        let encerrada = match self.central.sessao() {
            Some(aberta) => {
                self.central.encerrar_sessao()?;
                Some(aberta.nome)
            }
            None => None,
        };
        let politica = politica_da_sala(sala);
        self.politica_enviada = Some(politica.clone());
        let lista: BTreeMap<String, String> = sala
            .turma
            .alunos
            .iter()
            .map(|a| {
                (
                    a.matricula.clone(),
                    if sala.turma.lista_simulada {
                        format!("{} (simulado)", a.nome)
                    } else {
                        a.nome.clone()
                    },
                )
            })
            .collect();
        let sessao = self.central.iniciar_sessao(NovaSessao {
            nome: sala.titulo.clone(),
            turma: turma_da_sala(sala),
            professor: professor.to_string(),
            duracao_min: sala.duracao_min,
            politica,
            lista,
        })?;
        self.sessao_id = Some(sessao.id);
        Ok(encerrada)
    }

    /// Confere a cadeia de hash do registro desta avaliação e guarda o resultado na sala.
    pub fn lacrar(&self, sala: &mut Sala) {
        let Some(id) = &self.sessao_id else { return };
        if let Ok(conferencia) = self.central.verificar_integridade(id) {
            sala.lacre = Some(atalaia_core::Lacre {
                eventos: conferencia.total,
                hash: conferencia.hash_final,
                integro: conferencia.integro,
            });
        }
    }

    /// Confere agora a cadeia de hash do registro desta avaliação (aberta ou encerrada). Guarda o
    /// resultado na sala, para o relatório, e devolve a conferência completa.
    pub fn conferir_registro(
        &self,
        sala: &mut Sala,
    ) -> Result<atalaia_central::Integridade, String> {
        let id = self
            .sessao_id
            .as_ref()
            .ok_or("nenhuma avaliação iniciada nesta sala")?;
        let conferencia = self.central.verificar_integridade(id)?;
        sala.lacre = Some(atalaia_core::Lacre {
            eventos: conferencia.total,
            hash: conferencia.hash_final.clone(),
            integro: conferencia.integro,
        });
        Ok(conferencia)
    }

    /// A máquina do assento `de` está, na verdade, no assento `para`: troca as duas de lugar na
    /// sala e grava o lugar novo na central (fica valendo nas próximas avaliações).
    pub fn mover(&mut self, sala: &mut Sala, de: usize, para: usize) -> Result<(), String> {
        if de == para || de >= sala.assentos.len() || para >= sala.assentos.len() {
            return Ok(());
        }
        let local = |a: usize| Some((sala.lab.prefixo.clone(), sala.assentos[a].id as u32 + 1));
        let ida = self.maquina_do_assento(de);
        let volta = self.maquina_do_assento(para);
        if let Some(id) = &ida {
            self.central.mover(id, local(para))?;
            self.assento_de.insert(id.clone(), para);
            self.no_lugar.insert(id.clone());
        }
        if let Some(id) = &volta {
            self.central.mover(id, local(de))?;
            self.assento_de.insert(id.clone(), de);
            self.no_lugar.insert(id.clone());
        }
        sala.trocar_maquinas(de, para);
        Ok(())
    }

    /// Listas mudaram no meio da avaliação (sites, programas, bloqueio): manda as regras novas.
    pub fn sincronizar_regras(&mut self, sala: &Sala) {
        if self.central.sessao().is_none() {
            self.politica_enviada = None;
            return;
        }
        let politica = politica_da_sala(sala);
        if self.politica_enviada.as_ref() != Some(&politica)
            && self.central.atualizar_politica(&politica).is_ok()
        {
            self.politica_enviada = Some(politica);
        }
    }

    pub fn alvos(&self, assentos: &[usize]) -> Vec<String> {
        assentos
            .iter()
            .filter_map(|&a| self.maquina_do_assento(a))
            .collect()
    }

    /// Pede a lista de programas abertos; a resposta chega em `respostas`.
    pub fn pedir_processos(&self, assento: usize) {
        let Some(id) = self.maquina_do_assento(assento) else {
            return;
        };
        self.em_segundo_plano(move |central| {
            let resposta = central.listar_processos(&id);
            let resultado = if resposta["ok"] == true {
                Ok(resposta["processos"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(processo_de)
                    .collect())
            } else {
                Err(erro_de(&resposta))
            };
            Resposta::Processos { assento, resultado }
        });
    }

    pub fn pedir_abas(&self, assento: usize) {
        let Some(id) = self.maquina_do_assento(assento) else {
            return;
        };
        if !self.sabe(&id, "abas") {
            return;
        }
        self.em_segundo_plano(move |central| {
            let resposta = central.abas(&id);
            let resultado = if resposta["ok"] == true {
                Ok(resposta["navegadores"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|n| n["abas"].as_array().cloned().unwrap_or_default())
                    .map(|aba| Aba {
                        dominio: aba["dominio"].as_str().unwrap_or_default().to_string(),
                        titulo: aba["titulo"].as_str().unwrap_or_default().to_string(),
                        bloqueada: false,
                        ativa: aba["ativa"] == true,
                    })
                    .collect())
            } else {
                Err(erro_de(&resposta))
            };
            Resposta::Abas { assento, resultado }
        });
    }

    pub fn pedir_captura(&self, assento: usize) {
        let Some(id) = self.maquina_do_assento(assento) else {
            return;
        };
        self.em_segundo_plano(move |central| Resposta::Captura {
            assento,
            resultado: central.capturar_tela(&id),
        });
    }

    pub fn pedir_encerrar(&self, assento: usize, pid: u32, nome: String) {
        let Some(id) = self.maquina_do_assento(assento) else {
            return;
        };
        self.em_segundo_plano(move |central| {
            let resposta = central.encerrar_processo(&id, pid);
            let resultado = if resposta["ok"] == true {
                Ok(())
            } else {
                Err(erro_de(&resposta))
            };
            Resposta::Encerrar {
                assento,
                pid,
                nome,
                resultado,
            }
        });
    }

    /// O que o agente da máquina deste assento sabe fazer (`ola.recursos`).
    pub fn recursos_do_assento(&self, assento: usize) -> Vec<String> {
        let Some(id) = self.maquina_do_assento(assento) else {
            return Vec::new();
        };
        self.central
            .maquinas()
            .into_iter()
            .find(|m| m.id == id)
            .map(|m| m.recursos)
            .unwrap_or_default()
    }

    /// Pedido de volta à avaliação ligado ao assento: feito nesta máquina, ou da prova que estava
    /// nela (o aluno aparece no assento de onde a prova saiu até o professor decidir).
    pub fn pedido_do_assento(&self, assento: usize) -> Option<atalaia_central::PedidoDeVolta> {
        let id = self.maquina_do_assento(assento)?;
        let pedidos = self.central.pedidos_de_volta();
        pedidos
            .iter()
            .rev()
            .find(|p| p.maquina_destino == id)
            .or_else(|| pedidos.iter().rev().find(|p| p.maquina_anterior == id))
            .cloned()
    }

    /// Pedido de volta feito na máquina deste assento (o mais recente).
    pub fn pedido_feito_no_assento(
        &self,
        assento: usize,
    ) -> Option<atalaia_central::PedidoDeVolta> {
        let id = self.maquina_do_assento(assento)?;
        self.central
            .pedidos_de_volta()
            .into_iter()
            .rev()
            .find(|p| p.maquina_destino == id)
    }

    pub fn assento_da_maquina(&self, maquina_id: &str) -> Option<usize> {
        self.assento_de.get(maquina_id).copied()
    }

    /// O agente desta máquina sabe fazer `recurso`?
    pub fn sabe(&self, maquina_id: &str, recurso: &str) -> bool {
        self.central
            .maquinas()
            .iter()
            .any(|m| m.id == maquina_id && m.recursos.iter().any(|r| r == recurso))
    }

    fn em_segundo_plano(&self, tarefa: impl FnOnce(&Central) -> Resposta + Send + 'static) {
        let central = self.central.clone();
        let entrada = self.entrada.clone();
        std::thread::spawn(move || {
            let _ = entrada.send(tarefa(&central));
        });
    }
}

/// Como a turma fica gravada na sessão da central ("POO · Programação Orientada a Objetos").
pub fn turma_da_sala(sala: &Sala) -> String {
    format!("{} · {}", sala.turma.sigla, sala.turma.disciplina)
}

/// A turma de uma avaliação gravada na central, para reabrir o painel dela: a sigla e a
/// disciplina do campo `turma`, a lista de matrículas e a duração. `laboratorio` é o da planta
/// onde estão as máquinas.
pub fn turma_da_sessao(sessao: &Sessao, laboratorio: &str) -> Turma {
    let (sigla, disciplina) = sessao
        .turma
        .split_once(" · ")
        .unwrap_or((sessao.turma.as_str(), ""));
    Turma {
        codigo: format!("RETOMADA.{sigla}"),
        lista_simulada: false,
        // A central não guarda a estimativa de uma turma sem lista: fica só quem entrar.
        alunos_esperados: None,
        disciplina: disciplina.to_string(),
        sigla: sigla.to_string(),
        curso: String::new(),
        professor: sessao.professor.clone(),
        horario: Local
            .timestamp_opt(sessao.inicio as i64, 0)
            .single()
            .map(|h| format!("Desde {}", h.format("%H:%M")))
            .unwrap_or_default(),
        laboratorio: laboratorio.to_string(),
        duracao_min: sessao.duracao_min,
        alunos: sessao
            .lista
            .iter()
            .map(|(matricula, nome)| Aluno {
                matricula: matricula.clone(),
                nome: nome.clone(),
                curso: String::new(),
                matiz: 0,
            })
            .collect(),
    }
}

/// Linha das avaliações anteriores a partir do que está no banco. O que o banco não guarda (o
/// laboratório) fica vazio, em vez de inventado.
/// Registros mais antigos guardavam a identificação na descrição.
fn identidade_registrada(evento: &atalaia_central::Evento) -> (Option<&str>, Option<&str>) {
    let d = &evento.detalhes;
    if let Some(matricula) = d["matricula"].as_str() {
        return (Some(matricula), d["nome"].as_str());
    }
    let Some((inicio, fim)) = evento.descricao.rsplit_once(" (matrícula ") else {
        return (None, None);
    };
    let nome = inicio
        .strip_prefix("Estudante identificou-se: ")
        .or_else(|| inicio.strip_prefix("Professor associou a máquina a "));
    (fim.split([',', ')']).next(), nome)
}

/// A identificação em vigor no instante da ocorrência é a do registro, mesmo se o aluno trocou de máquina.
fn ocorrencias_do_registro(
    mut eventos: Vec<atalaia_central::Evento>,
    participantes: &HashMap<String, atalaia_central::banco::Participante>,
    maquinas: &HashMap<String, String>,
) -> Vec<Ocorrencia> {
    eventos.sort_by(|a, b| a.ts.total_cmp(&b.ts).then(a.seq.cmp(&b.seq)));
    let define_identificacao = |tipo: &str| {
        matches!(
            tipo,
            "identificacao" | "troca_de_computador" | "participacao_retomada"
        )
    };
    let tem_identificacao: HashSet<_> = eventos
        .iter()
        .filter(|e| define_identificacao(&e.tipo))
        .map(|e| e.maquina_id.as_str())
        .collect();
    let nomes: HashMap<_, _> = participantes
        .values()
        .filter_map(|p| {
            Some((
                p.matricula.as_deref()?,
                p.nome.as_deref().filter(|n| !n.is_empty())?,
            ))
        })
        .collect();
    let mut identificados = HashMap::new();
    let mut ocorrencias = Vec::new();
    for evento in &eventos {
        let d = &evento.detalhes;
        if define_identificacao(&evento.tipo) {
            let (matricula, nome) = identidade_registrada(evento);
            if let Some(matricula) = matricula.filter(|m| !m.is_empty() && *m != "—") {
                if let Some(anterior) = d["maquina_anterior"].as_str() {
                    identificados.remove(anterior);
                }
                let nome = nome
                    .filter(|n| !n.is_empty() && *n != "—")
                    .or_else(|| nomes.get(matricula).copied())
                    .unwrap_or(matricula);
                identificados.insert(evento.maquina_id.as_str(), (matricula, nome));
            } else {
                identificados.remove(evento.maquina_id.as_str());
            }
            if evento.tipo != "troca_de_computador" {
                continue;
            }
        }
        if matches!(evento.tipo.as_str(), "usuario_saiu" | "nao_sou_eu") {
            identificados.remove(evento.maquina_id.as_str());
        }
        let tipo = tipo_de(evento, false);
        let severidade = severidade_de(evento);
        if !tipo.suspeito() && severidade == Severidade::Info {
            continue;
        }
        let identidade = identificados
            .get(evento.maquina_id.as_str())
            .copied()
            .or_else(|| {
                let p = participantes.get(&evento.maquina_id)?;
                let matricula = p.matricula.as_deref().filter(|m| !m.is_empty())?;
                (!tem_identificacao.contains(evento.maquina_id.as_str())).then_some((
                    matricula,
                    p.nome
                        .as_deref()
                        .filter(|n| !n.is_empty())
                        .unwrap_or(matricula),
                ))
            });
        let maquina = if evento.maquina_id == "painel" {
            String::new()
        } else {
            maquinas
                .get(&evento.maquina_id)
                .cloned()
                .unwrap_or_else(|| "Computador sem identificação".into())
        };
        let (chave_aluno, matricula, aluno) = match identidade {
            Some((matricula, nome)) => (
                format!("aluno:{matricula}"),
                matricula.into(),
                nome.to_string(),
            ),
            None if evento.maquina_id == "painel" => {
                ("sessao".into(), String::new(), "Avaliação".into())
            }
            None => (
                format!("maquina:{}", evento.maquina_id),
                String::new(),
                format!("Sem identificação · {maquina}"),
            ),
        };
        let hora = Local
            .timestamp_opt(evento.ts as i64, 0)
            .single()
            .unwrap_or_else(Local::now);
        ocorrencias.push(Ocorrencia {
            hora,
            chave_aluno,
            aluno,
            matricula,
            maquina,
            tipo: tipo.rotulo(),
            severidade,
            titulo: evento.descricao.clone(),
            detalhe: resumo_detalhes(d).unwrap_or_default(),
        });
    }
    ocorrencias
}

fn severidade_de(evento: &atalaia_central::Evento) -> Severidade {
    match evento.gravidade.as_str() {
        "alerta" => Severidade::Critico,
        "aviso" => Severidade::Alerta,
        _ => Severidade::Info,
    }
}

fn tipo_de(evento: &atalaia_central::Evento, atrasado: bool) -> TipoEvento {
    let d = &evento.detalhes;
    let texto = |campo: &str| d[campo].as_str().unwrap_or_default().to_string();
    match evento.tipo.as_str() {
        "processo_bloqueado" => TipoEvento::ProgramaBloqueado(texto("programa")),
        "site_bloqueado" => TipoEvento::SiteBloqueado(texto("dominio")),
        // A aba que a política fechou é um site bloqueado; a que o professor fechou, não.
        "aba_fechada" if texto("motivo") != "professor" => {
            TipoEvento::SiteBloqueado(texto("dominio"))
        }
        "plugin_ia_ativo" => TipoEvento::ExtensaoIde(texto("plugin")),
        "extensao_ia" => TipoEvento::ExtensaoIde(if texto("nome").is_empty() {
            texto("extensao")
        } else {
            texto("nome")
        }),
        "armazenamento" | "usb" => TipoEvento::Usb,
        "maquina_virtual" => TipoEvento::MaquinaVirtual,
        "desconectada" => TipoEvento::Desconexao,
        "reconectou" => TipoEvento::Reconexao,
        "agente_caiu"
        | "agente_suspenso"
        | "vigia_caiu"
        | "agente_parando"
        | "agente_interrompido" => TipoEvento::AgenteEncerrado,
        "agente_retomado" => TipoEvento::AgenteRestaurado,
        "processo_encerrado" => TipoEvento::ProcessoEncerrado(texto("programa")),
        "chamado" => TipoEvento::Chamado,
        "entrega" => TipoEvento::Entrega,
        "prova_cancelada" => TipoEvento::ProvaCancelada,
        "identificacao" => {
            if atrasado {
                TipoEvento::EntradaAtrasada
            } else {
                TipoEvento::Entrada
            }
        }
        outro => TipoEvento::Outro(outro.to_string()),
    }
}

fn registro_de(id: u32, r: &ResumoSessao) -> Registro {
    let s = &r.sessao;
    let hora = |t: f64| Local.timestamp_opt(t as i64, 0).single();
    let inicio = hora(s.inicio);
    let fim = s.fim.and_then(hora);
    let (sigla, disciplina) = s.turma.split_once(" · ").unwrap_or((s.turma.as_str(), ""));
    let horario = match (inicio, fim) {
        (Some(i), Some(f)) => format!("{} às {}", i.format("%H:%M"), f.format("%H:%M")),
        _ => String::new(),
    };
    Registro {
        id,
        sessao_id: Some(s.id.clone()),
        data: inicio
            .map(|i| i.date_naive())
            .unwrap_or_else(|| Local::now().date_naive()),
        nome: s.nome.clone(),
        sigla: sigla.to_string(),
        disciplina: disciplina.to_string(),
        laboratorio: String::new(),
        horario,
        duracao_seg: s
            .fim
            .map_or(0.0, |f| (f - s.inicio - s.pausas_seg).max(0.0)) as u64,
        presentes: r.presentes as usize,
        matriculados: s.lista.len(),
        // A estimativa da turma sem lista não fica no banco: não aparece, em vez de inventada.
        esperados: None,
        entregas: r.entregas as usize,
        ocorrencias: (r.alertas + r.avisos) as usize,
        criticas: r.alertas as usize,
        desta_sessao: false,
        lacre: r.lacre.as_ref().map(|(n, h)| (*n as usize, h.clone())),
        eventos_locais: Vec::new(),
    }
}

/// Avaliação retomada: as listas da sala voltam a ser as que estão valendo nas máquinas (sites,
/// programas, bloqueio, detecções), para o professor ver e mexer no que está de fato em vigor.
pub fn restaurar_regras(sala: &mut Sala, politica: &Value) {
    let texto = |v: &Value| v.as_str().unwrap_or_default().to_lowercase();
    let liberados: Vec<String> = politica["dominios_liberados"]
        .as_array()
        .into_iter()
        .flatten()
        .map(texto)
        .collect();
    if !liberados.is_empty() {
        for basico in &mut sala.sites_basicos {
            basico.ligado = basico
                .dominios
                .iter()
                .all(|d| liberados.contains(&d.to_lowercase()));
        }
        let dos_basicos: Vec<String> = sala
            .sites_basicos
            .iter()
            .filter(|b| b.ligado)
            .flat_map(|b| b.dominios.iter().map(|d| d.to_lowercase()))
            .collect();
        sala.sites_permitidos = liberados
            .iter()
            .filter(|d| *d != "ifrn.edu.br" && !dos_basicos.contains(d))
            .cloned()
            .collect();
    }
    let processos: Vec<String> = politica["processos"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values())
        .flat_map(|l| l.as_array().cloned().unwrap_or_default())
        .map(|p| texto(&p))
        .collect();
    for regra in &mut sala.programas {
        let executavel = regra.executavel.trim().to_lowercase();
        if let Some(item) = atalaia_core::catalogo::item_da_regra(&executavel) {
            if politica["dominios_catalogados"]
                .as_array()
                .is_some_and(|l| !l.is_empty())
            {
                regra.ativo = !politica["catalogo_desligado"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|id| id == item.id);
            } else if let Some(processo) = item.processos.first() {
                regra.ativo = processos.iter().any(|p| p == processo);
            }
            continue;
        }
        let extensao = !executavel.ends_with(".exe") && executavel.contains('.');
        regra.ativo = if extensao {
            politica["extensoes"].get(&executavel).is_some()
        } else {
            let nome = executavel.trim_end_matches(".exe");
            processos.iter().any(|p| {
                p == nome || (p.ends_with('*') && nome.starts_with(p.trim_end_matches('*')))
            })
        };
    }
    if let Some(b) = politica["encerrar_processos"].as_bool() {
        sala.bloqueio_ativo = b;
    }
    if let Some(b) = politica["politica_navegador"].as_bool() {
        sala.politica_navegador = b;
    }
    if let Some(modo) = politica["internet"].as_str() {
        sala.internet_livre = modo != "permitidos";
    }
    for (chave, campo) in [
        ("detectar_usb", &mut sala.detectar.usb),
        ("detectar_vm", &mut sala.detectar.maquina_virtual),
        ("detectar_extensoes", &mut sala.detectar.extensao_ide),
    ] {
        if let Some(v) = politica[chave].as_bool() {
            *campo = v;
        }
    }
}

/// Regras da avaliação a partir das listas da sala.
///
/// Parte do padrão do agente (listas completas de IA, mensagens, máquinas virtuais...), soma os
/// programas que o professor ligou e tira os que ele desligou. Os navegadores não entram como
/// proibidos: quem controla os sites é a lista de permitidos.
pub fn politica_da_sala(sala: &Sala) -> Value {
    let mut politica = atalaia_central::politica::padrao();
    politica["processos"]["navegador"] = json!([]);
    let catalogo: Vec<_> = sala
        .programas
        .iter()
        .filter_map(|regra| {
            atalaia_core::catalogo::item_da_regra(&regra.executavel).map(|item| (item, regra.ativo))
        })
        .collect();

    // Cada entrada do catálogo assume os padrões que descrevem o mesmo serviço.
    for (item, _) in &catalogo {
        for (chave, padroes) in [("processos", item.processos), ("dominios", item.dominios)] {
            for lista in politica[chave]
                .as_object_mut()
                .into_iter()
                .flat_map(|m| m.values_mut())
            {
                if let Some(lista) = lista.as_array_mut() {
                    lista.retain(|p| !padroes.contains(&p.as_str().unwrap_or_default()));
                }
            }
        }
        if let Some(extensoes) = politica["extensoes"].as_object_mut() {
            for id in item.extensoes {
                extensoes.remove(*id);
            }
        }
        if let Some(palavras) = politica["palavras_janela"].as_array_mut() {
            palavras.retain(|p| !item.palavras.contains(&p.as_str().unwrap_or_default()));
        }
    }
    for (item, ativo) in &catalogo {
        if !ativo {
            continue;
        }
        for (chave, padroes) in [("processos", item.processos), ("dominios", item.dominios)] {
            if !padroes.is_empty() {
                let lista = politica[chave]
                    .as_object_mut()
                    .unwrap()
                    .entry(item.categoria)
                    .or_insert_with(|| json!([]));
                lista
                    .as_array_mut()
                    .unwrap()
                    .extend(padroes.iter().map(|p| json!(p)));
            }
        }
        for id in item.extensoes {
            politica["extensoes"][*id] = json!(item.nome);
        }
        politica["palavras_janela"]
            .as_array_mut()
            .unwrap()
            .extend(item.palavras.iter().map(|p| json!(p)));
    }
    politica["dominios_catalogados"] = json!(
        catalogo
            .iter()
            .flat_map(|(item, _)| item.dominios)
            .copied()
            .collect::<Vec<_>>()
    );
    politica["catalogo_desligado"] = json!(
        catalogo
            .iter()
            .filter(|(_, ativo)| !ativo)
            .map(|(item, _)| item.id)
            .collect::<Vec<_>>()
    );
    for regra in &sala.programas {
        if regra.executavel.starts_with("catalogo:") {
            continue;
        }
        let executavel = regra.executavel.trim().to_lowercase();
        let nome = executavel.trim_end_matches(".exe").to_string();
        let extensao =
            !regra.executavel.to_lowercase().ends_with(".exe") && executavel.contains('.');
        if extensao {
            if regra.ativo {
                politica["extensoes"][&executavel] = json!(regra.nome);
            } else if let Some(mapa) = politica["extensoes"].as_object_mut() {
                mapa.remove(&executavel);
            }
            continue;
        }
        let categoria = match regra.categoria.as_str() {
            "Inteligência artificial" | "Editores com IA" => "ia",
            "Mensagens" => "mensagem",
            "Acesso remoto" => "remoto",
            "Máquinas virtuais" => "vm",
            _ => "outros",
        };
        if regra.ativo {
            let lista = politica["processos"][categoria].as_array_mut();
            match lista {
                Some(lista) if !lista.iter().any(|p| p == &json!(nome)) => lista.push(json!(nome)),
                Some(_) => {}
                None => politica["processos"][categoria] = json!([nome]),
            }
        } else {
            // Desligado: sai de todas as categorias (inclusive "whatsapp*" e afins).
            for lista in politica["processos"]
                .as_object_mut()
                .into_iter()
                .flat_map(|m| m.values_mut())
            {
                if let Some(lista) = lista.as_array_mut() {
                    lista.retain(|p| {
                        let p = p.as_str().unwrap_or_default();
                        p != nome
                            && !(p.ends_with('*') && nome.starts_with(p.trim_end_matches('*')))
                    });
                }
            }
        }
    }
    let mut liberados: Vec<String> = vec!["ifrn.edu.br".into()];
    liberados.extend(sala.sites_permitidos.iter().cloned());
    for basico in sala.sites_basicos.iter().filter(|b| b.ligado) {
        liberados.extend(basico.dominios.iter().cloned());
    }
    politica["dominios_liberados"] = json!(liberados);
    // Só a lista do professor (sem os básicos): o aluno vê estes sites na pílula e na página de bloqueio.
    politica["sites_permitidos"] = json!(sala.sites_permitidos);
    // Buscadores desligados (o padrão): as páginas de busca são bloqueadas de fato, também com a
    // internet liberada. Só os endereços de busca: o login e o Classroom, no mesmo domínio, abrem.
    if sala
        .sites_basicos
        .iter()
        .any(|b| b.nome == "Buscadores" && !b.ligado)
    {
        politica["dominios"]["busca"] = json!(atalaia_core::suap::paginas_de_busca());
    }
    politica["internet"] = json!(if sala.internet_livre {
        "ignorar"
    } else {
        "permitidos"
    });
    politica["encerrar_processos"] = json!(sala.bloqueio_ativo);
    politica["fechar_abas"] = json!(sala.bloqueio_ativo);
    politica["politica_navegador"] = json!(sala.politica_navegador);
    politica["so_registrar"] = json!(!sala.bloqueio_ativo);
    politica["detectar_usb"] = json!(sala.detectar.usb);
    politica["detectar_vm"] = json!(sala.detectar.maquina_virtual);
    politica["detectar_extensoes"] = json!(sala.detectar.extensao_ide);
    atalaia_central::politica::normalizar(&politica)
}

/// O que aparece no cartão: o programa em primeiro plano, pelo nome e pelo título da janela.
fn tela_de(janela: Option<&(String, String)>) -> Tela {
    let Some((programa, titulo)) = janela else {
        return Tela::Outra {
            titulo: String::new(),
        };
    };
    let p = programa.to_lowercase();
    let p = p.trim_end_matches(".exe");
    if [
        "code",
        "idea64",
        "idea",
        "pycharm64",
        "eclipse",
        "netbeans64",
        "devenv",
        "codeblocks",
        "sublime_text",
    ]
    .contains(&p)
    {
        // "Main.java - projeto - Visual Studio Code": fica o arquivo.
        let arquivo = titulo
            .split(" - ")
            .next()
            .unwrap_or(titulo)
            .trim_start_matches('●')
            .trim()
            .to_string();
        return Tela::Ide { arquivo };
    }
    if ["cmd", "powershell", "pwsh", "windowsterminal", "conhost"].contains(&p) {
        return Tela::Terminal;
    }
    if ["chrome", "msedge", "firefox", "opera", "brave"].contains(&p) {
        let pagina = titulo
            .rsplit_once(" - ")
            .map(|(pagina, _navegador)| pagina)
            .unwrap_or(titulo)
            .to_string();
        return Tela::Navegador {
            dominio: pagina,
            bloqueado: false,
        };
    }
    Tela::Outra {
        titulo: if titulo.is_empty() {
            programa.clone()
        } else {
            titulo.clone()
        },
    }
}

fn processo_de(p: &Value) -> Option<Processo> {
    let nome = p["nome"].as_str()?.to_string();
    Some(Processo {
        pid: p["pid"].as_u64()? as u32,
        descricao: nome
            .trim_end_matches(".exe")
            .trim_end_matches(".EXE")
            .to_string(),
        nome,
        memoria_mb: p["memoria_mb"].as_u64().unwrap_or(0) as u32,
        suspeito: false,
    })
}

fn erro_de(resposta: &Value) -> String {
    resposta["erro"]
        .as_str()
        .unwrap_or("o agente não respondeu")
        .to_string()
}

/// Os valores mais úteis dos detalhes, na ordem em que interessam ao professor.
fn resumo_detalhes(detalhes: &Value) -> Option<String> {
    let campos = [
        "programa",
        "dominio",
        "plugin",
        "extensao",
        "editor",
        "palavra",
        "unidade",
        "rotulo",
        "classe",
        "servidor",
        "porta",
        "modelo",
        "hipervisor",
        "caminho",
    ];
    let partes: Vec<String> = campos
        .iter()
        .filter_map(|c| match &detalhes[*c] {
            Value::String(s) if !s.is_empty() => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .take(3)
        .collect();
    (!partes.is_empty()).then(|| partes.join(" · "))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn historico_usa_a_identificacao_da_epoca_em_cada_maquina() {
        let evento = |seq: i64, tipo: &str, descricao: &str| atalaia_central::Evento {
            seq,
            id: seq.to_string(),
            sessao_id: "avaliacao".into(),
            maquina_id: "pc1".into(),
            ts: seq as f64,
            ts_recebido: seq as f64,
            tipo: tipo.into(),
            gravidade: if tipo == "identificacao" {
                "info".into()
            } else {
                "aviso".into()
            },
            descricao: descricao.into(),
            detalhes: json!({}),
            hash: String::new(),
            visto: None,
        };
        let eventos = vec![
            evento(1, "site_nao_permitido", "Antes da identificação"),
            evento(
                2,
                "identificacao",
                "Estudante identificou-se: Ana (matrícula 2026001, nome não conferido)",
            ),
            evento(3, "site_nao_permitido", "Primeira ocorrência"),
            evento(
                4,
                "identificacao",
                "Professor associou a máquina a Bruno (matrícula 2026002)",
            ),
            evento(5, "site_nao_permitido", "Segunda ocorrência"),
        ];
        let ocorrencias = ocorrencias_do_registro(eventos, &HashMap::new(), &HashMap::new());
        assert!(ocorrencias[0].matricula.is_empty());
        assert_eq!(
            (
                ocorrencias[1].aluno.as_str(),
                ocorrencias[1].matricula.as_str()
            ),
            ("Ana", "2026001")
        );
        assert_eq!(
            (
                ocorrencias[2].aluno.as_str(),
                ocorrencias[2].matricula.as_str()
            ),
            ("Bruno", "2026002")
        );
    }

    #[test]
    fn politica_sem_navegador_e_com_os_sites_da_sala() {
        let turma = atalaia_core::suap::turmas_de_hoje().remove(0);
        let mut sala = Sala::nova(turma);
        sala.programas
            .iter_mut()
            .find(|r| r.executavel == "catalogo:discord")
            .unwrap()
            .ativo = false;
        let p = politica_da_sala(&sala);
        assert_eq!(p["processos"]["navegador"], json!([]));
        assert_eq!(p["internet"], "permitidos");
        let liberados = p["dominios_liberados"].as_array().unwrap();
        assert!(liberados.iter().any(|d| d == "accounts.google.com"));
        assert!(
            !p["processos"]["mensagem"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x.as_str().unwrap().starts_with("discord"))
        );
        assert!(
            !p["dominios"]["mensagem"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x == "discord.com")
        );
        assert!(
            !p["palavras_janela"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x == "discord")
        );
        assert!(
            p["dominios_catalogados"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x == "cursorapi.com")
        );
        assert!(
            p["processos"]["ia"]
                .as_array()
                .unwrap()
                .iter()
                .any(|x| x == "chatgpt")
        );
        assert_eq!(p["extensoes"]["github.copilot"], "GitHub Copilot");
    }

    /// Avaliação nova: buscadores, GitHub e a documentação do Django fora; o Classroom liberado.
    #[test]
    fn padroes_bloqueiam_busca_e_github() {
        let turma = atalaia_core::suap::turmas_de_hoje().remove(0);
        let sala = Sala::nova(turma);
        let p = politica_da_sala(&sala);
        let liberados = p["dominios_liberados"].as_array().unwrap();
        assert!(!liberados.iter().any(|d| d == "docs.djangoproject.com"));
        assert!(liberados.iter().any(|d| d == "classroom.google.com"));
        assert!(
            !liberados
                .iter()
                .any(|d| d == "www.google.com" || d == "duckduckgo.com")
        );
        assert!(
            p["dominios"]["busca"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d == "www.google.com")
        );
        assert!(
            p["dominios"]["codigo"]
                .as_array()
                .unwrap()
                .iter()
                .any(|d| d == "github.com")
        );
    }

    /// O agente de verdade, instalado no PC 3 deste laboratório, aparece no assento certo, entra
    /// na avaliação e o programa proibido vira ocorrência crítica na sala do painel.
    #[test]
    #[cfg_attr(not(unix), ignore)]
    fn agente_de_verdade_na_sala_do_painel() {
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};
        let raiz = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../agente/target");
        let Some(agente) = ["release", "debug"]
            .iter()
            .map(|p| raiz.join(p).join("atalaia-agente"))
            .find(|c| c.exists())
        else {
            eprintln!("agente não compilado: teste pulado");
            return;
        };
        let pasta =
            std::env::temp_dir().join(format!("atalaia-painel-teste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        let mut av = AoVivo::com(Configuracao {
            pasta: pasta.join("painel"),
            porta_agentes: 0,
            porta_descoberta: None,
            laboratorio: None,
        })
        .unwrap();
        let turma = atalaia_core::suap::turmas_de_hoje().remove(0);
        let mut sala = Sala::nova(turma);
        let prefixo = sala.lab.prefixo.clone();
        let comando = |args: &[&str]| {
            let mut c = Command::new(&agente);
            c.args(args)
                .env("ATALAIA_DADOS", pasta.join("agente"))
                .env("HOME", pasta.join("casa"))
                .env("USER", "20251094010000")
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            c
        };
        let painel = format!("127.0.0.1:{}", av.central.porta());
        let codigo = av.central.codigo_pareamento();
        assert!(
            comando(&[
                "configurar",
                "--codigo",
                &codigo,
                "--painel",
                &painel,
                "--laboratorio",
                &prefixo,
                "--pc",
                "3"
            ])
            .status()
            .unwrap()
            .success()
        );
        // Encerrado também quando o teste falha no meio: um agente órfão continuaria "em
        // avaliação", com o bloqueio ativo, fechando programas da máquina de quem rodou o teste.
        struct Agente(std::process::Child);
        impl Drop for Agente {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let mut processo = Agente(comando(&["nucleo", "--console"]).spawn().unwrap());
        let esperar = |segundos: u64,
                       av: &mut AoVivo,
                       sala: &mut Sala,
                       ids: &mut Vec<u64>,
                       cond: &dyn Fn(&Sala) -> bool| {
            let limite = Instant::now() + Duration::from_secs(segundos);
            while Instant::now() < limite {
                ids.extend(av.recolher(sala));
                if cond(sala) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            false
        };
        let mut ids = Vec::new();
        av.abrir(&mut sala);
        assert!(
            esperar(15, &mut av, &mut sala, &mut ids, &|s| s.maquinas[2].online),
            "máquina não apareceu no PC 3"
        );
        assert!(
            sala.maquinas
                .iter()
                .enumerate()
                .all(|(i, m)| i == 2 || !m.online)
        );

        sala.programas.push(atalaia_core::RegraPrograma {
            categoria: "Inteligência artificial".into(),
            nome: "IA de teste".into(),
            executavel: "ia-de-teste.exe".into(),
            ativo: true,
        });
        av.iniciar(&sala, "Prof").unwrap();
        sala.iniciar();
        assert!(
            esperar(10, &mut av, &mut sala, &mut ids, &|s| s.maquinas[2]
                .aluno
                .is_some()),
            "aluno não identificado"
        );

        let falso = pasta.join("ia-de-teste");
        std::fs::copy("/bin/sleep", &falso).unwrap();
        let mut programa = Command::new(&falso).arg("20").spawn().unwrap();
        let achou = esperar(15, &mut av, &mut sala, &mut ids, &|s| {
            s.eventos.iter().any(|e| {
                matches!(&e.tipo, TipoEvento::ProgramaBloqueado(_)) && e.assento == Some(2)
            })
        });
        let _ = programa.kill();
        let _ = programa.wait();
        assert!(achou, "programa proibido não chegou à sala");
        assert_eq!(sala.status(2), atalaia_core::Status::Critico);
        assert!(ids.iter().any(|id| {
            sala.evento(*id)
                .is_some_and(|e| e.severidade == Severidade::Critico)
        }));

        av.pedir_processos(2);
        let limite = Instant::now() + Duration::from_secs(15);
        let mut lista = None;
        while lista.is_none() && Instant::now() < limite {
            for resposta in av.respostas() {
                if let Resposta::Processos {
                    assento: 2,
                    resultado,
                } = resposta
                {
                    lista = Some(resultado);
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        assert!(lista.expect("sem resposta de processos").is_ok());

        // Registro conferido no meio da avaliação: íntegro e com os eventos que já chegaram.
        let conferencia = av.conferir_registro(&mut sala).unwrap();
        assert!(conferencia.integro && conferencia.total > 0);
        assert!(sala.lacre.as_ref().is_some_and(|l| l.integro));

        // O técnico errou o PC na instalação: o professor põe a máquina no assento 7.
        let destino = 7;
        av.mover(&mut sala, 2, destino).unwrap();
        assert!(sala.maquinas[destino].online && sala.maquinas[destino].aluno.is_some());
        assert!(!sala.maquinas[2].online);
        assert!(
            sala.eventos
                .iter()
                .any(|e| matches!(&e.tipo, TipoEvento::ProgramaBloqueado(_))
                    && e.assento == Some(destino))
        );
        let pc = sala.assentos[destino].id as u32 + 1;
        assert!(
            av.central
                .maquinas()
                .iter()
                .any(|m| m.local == Some((prefixo.clone(), pc))),
            "lugar novo não gravado na central"
        );
        // As novidades seguintes da máquina continuam no assento novo.
        ids.extend(av.recolher(&mut sala));
        assert!(sala.maquinas[destino].online && !sala.maquinas[2].online);

        let _ = processo.0.kill();
        let _ = processo.0.wait();
        assert!(
            esperar(12, &mut av, &mut sala, &mut ids, &|s| !s.maquinas[destino]
                .online),
            "queda não chegou à sala"
        );
        assert_eq!(sala.status(destino), atalaia_core::Status::Desconectada);
        av.central.parar();
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn regras_da_avaliacao_retomada_voltam_para_a_sala() {
        let turma = atalaia_core::suap::turmas_de_hoje().remove(0);
        let mut original = Sala::nova(turma.clone());
        original.sites_permitidos = vec!["exemplo.com.br".into()];
        original
            .programas
            .iter_mut()
            .find(|r| r.executavel == "catalogo:discord")
            .unwrap()
            .ativo = false;
        original.bloqueio_ativo = false;
        original.politica_navegador = false;
        let politica = politica_da_sala(&original);
        let mut retomada = Sala::nova(turma);
        restaurar_regras(&mut retomada, &politica);
        assert_eq!(retomada.sites_permitidos, original.sites_permitidos);
        assert!(
            !retomada
                .programas
                .iter()
                .find(|r| r.executavel == "catalogo:discord")
                .unwrap()
                .ativo
        );
        assert!(!retomada.bloqueio_ativo);
        assert!(!retomada.politica_navegador);
        assert_eq!(politica_da_sala(&retomada), politica);
    }

    /// O painel caiu com a avaliação aberta: ao voltar, a central ainda tem a sessão. Uma turma
    /// nova aberta na preparação não recebe os eventos dela, e "Voltar ao painel" refaz a sala
    /// com a lista, o nome e os eventos da avaliação aberta.
    #[test]
    fn avaliacao_aberta_nao_se_mistura_e_pode_ser_retomada() {
        let pasta =
            std::env::temp_dir().join(format!("atalaia-retomada-teste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        let cfg = || Configuracao {
            pasta: pasta.clone(),
            porta_agentes: 0,
            porta_descoberta: None,
            laboratorio: None,
        };
        let turma = atalaia_core::suap::turma_manual(
            "POO",
            "Programação",
            "",
            "20251094010001 Ana Lima",
            0,
        );
        {
            let mut av = AoVivo::com(cfg()).unwrap();
            let mut sala = Sala::nova(turma.clone());
            av.abrir(&mut sala);
            sala.titulo = "Prova 1".into();
            assert_eq!(av.iniciar(&sala, "Prof").unwrap(), None);
            av.central.parar();
        }
        // Painel de novo: a central abre com a avaliação ainda aberta.
        let mut av = AoVivo::com(cfg()).unwrap();
        let aberta = av
            .central
            .sessao()
            .expect("avaliação aberta depois da queda");
        assert!(aberta.fim.is_none() && aberta.nome == "Prova 1");
        let mut outra = Sala::nova(atalaia_core::suap::turma_manual("BD", "Banco", "", "", 1));
        av.abrir(&mut outra);
        assert!(
            !av.retomar(&mut outra, None),
            "outra turma não retoma a avaliação aberta"
        );
        av.central.mais_tempo(5).unwrap(); // gera um evento na avaliação aberta
        let _ = av.recolher(&mut outra);
        assert!(
            outra.eventos.is_empty(),
            "evento da avaliação aberta entrou na preparação de outra turma"
        );

        let mut sala = Sala::nova(turma_da_sessao(&aberta, ""));
        av.abrir(&mut sala);
        assert!(av.retomar(&mut sala, Some(&aberta.id)));
        assert_eq!(sala.fase, atalaia_core::FaseSessao::EmAndamento);
        assert_eq!(
            (
                sala.titulo.as_str(),
                sala.turma.sigla.as_str(),
                sala.turma.alunos.len()
            ),
            ("Prova 1", "POO", 1)
        );
        assert_eq!(av.sessao_id(), Some(aberta.id.as_str()));
        // O cronômetro segue o relógio da avaliação: tiques perdidos (painel travado) não atrasam.
        sala.decorrido_seg = 0;
        let _ = av.recolher(&mut sala);
        let (_, decorrido) = av.central.relogio_da_sessao().unwrap();
        assert!(sala.decorrido_seg + 1 >= decorrido && sala.decorrido_seg <= decorrido);
        sala.decorrido_seg = 9_999;
        let _ = av.recolher(&mut sala);
        assert!(
            sala.decorrido_seg < 60,
            "o relógio da sala não volta ao da avaliação"
        );
        // Encerrar a que ficou aberta: some da central e entra nas avaliações anteriores.
        av.central.encerrar_sessao().unwrap();
        assert!(av.central.sessao().is_none());
        let historico = av.historico();
        assert_eq!(historico.len(), 1);
        assert_eq!(historico[0].sessao_id.as_deref(), Some(aberta.id.as_str()));
        assert_eq!(
            (historico[0].sigla.as_str(), historico[0].matriculados),
            ("POO", 1)
        );
        assert!(historico[0].lacre.is_some());
        // Uma turma nova encerra antes a que tiver ficado aberta.
        let mut nova = Sala::nova(atalaia_core::suap::turma_manual(
            "ED",
            "Estruturas",
            "",
            "",
            1,
        ));
        av.abrir(&mut nova);
        assert_eq!(av.iniciar(&nova, "Prof").unwrap(), None);
        av.central.parar();
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn tela_pelo_programa_em_foco() {
        let ide = tela_de(Some(&(
            "Code.exe".into(),
            "● Main.java - poo - Visual Studio Code".into(),
        )));
        assert_eq!(
            ide,
            Tela::Ide {
                arquivo: "Main.java".into()
            }
        );
        let site = tela_de(Some(&(
            "chrome.exe".into(),
            "ChatGPT - Google Chrome".into(),
        )));
        assert_eq!(
            site,
            Tela::Navegador {
                dominio: "ChatGPT".into(),
                bloqueado: false
            }
        );
    }
}
