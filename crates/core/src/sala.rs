//! Estado da sala durante a avaliação + simulador de eventos.
//! Todas as ações do professor só alteram este estado (mock).

use chrono::{DateTime, Local};
use rand::rngs::SmallRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};

use crate::lab::{self, Laboratorio};
use crate::model::*;
use crate::suap;

/// Detecções que o professor pode desligar nas configurações.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Detectar {
    pub usb: bool,
    pub maquina_virtual: bool,
    pub extensao_ide: bool,
    pub colagem: bool,
}

impl Default for Detectar {
    fn default() -> Self {
        Detectar {
            usb: true,
            maquina_virtual: true,
            extensao_ide: true,
            colagem: true,
        }
    }
}

/// O que o painel de demonstração pode disparar: tentativas de burla e ações do aluno.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Demo {
    SiteIa,
    ExtensaoIde,
    ProgramaMensagem,
    EncerrarAgente,
    Desconectar,
    Usb,
    MaquinaVirtual,
    Chamar,
    Entregar,
}

impl Demo {
    pub const TODOS: [Demo; 9] = [
        Demo::SiteIa,
        Demo::ExtensaoIde,
        Demo::ProgramaMensagem,
        Demo::EncerrarAgente,
        Demo::Desconectar,
        Demo::Usb,
        Demo::MaquinaVirtual,
        Demo::Chamar,
        Demo::Entregar,
    ];

    pub fn rotulo(self) -> &'static str {
        match self {
            Demo::SiteIa => "Acessar site de IA",
            Demo::ExtensaoIde => "Ativar extensão de IA na IDE",
            Demo::ProgramaMensagem => "Abrir aplicativo de mensagens",
            Demo::EncerrarAgente => "Encerrar o agente",
            Demo::Desconectar => "Desconectar da rede",
            Demo::Usb => "Conectar pendrive",
            Demo::MaquinaVirtual => "Iniciar máquina virtual",
            Demo::Chamar => "Chamar o professor",
            Demo::Entregar => "Avisar que terminou",
        }
    }
}

/// Como distribuir a turma pelas máquinas quando os lugares são marcados.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distribuicao {
    /// Em ordem alfabética, fileira por fileira.
    Alfabetica,
    /// Uma máquina vazia entre dois alunos (em xadrez), quando a sala comporta.
    Espacada,
    Aleatoria,
}

pub struct Sala {
    pub turma: Turma,
    /// Nome da avaliação ("Prova 1"), escolhido na preparação.
    pub titulo: String,
    pub lab: Laboratorio,
    pub assentos: Vec<Assento>,
    /// Lugares marcados: o aluno (índice na turma) esperado em cada máquina.
    pub lugares: Vec<Option<usize>>,
    /// Com lugares marcados, cada aluno vai para a máquina dele; sem, senta onde quiser.
    pub lugares_marcados: bool,
    pub maquinas: Vec<Maquina>,
    pub eventos: Vec<Evento>,
    pub fase: FaseSessao,
    pub inicio: Option<DateTime<Local>>,
    /// Segundos efetivos de avaliação (pausas não contam).
    pub decorrido_seg: u64,
    pub duracao_min: u32,
    pub sites_permitidos: Vec<String>,
    /// Sempre liberados, à parte da lista do professor (o navegador e o login precisam deles).
    pub sites_basicos: Vec<SiteBasico>,
    pub programas: Vec<RegraPrograma>,
    pub bloqueio_ativo: bool,
    /// Sites da lista gravados como política gerenciada do Chrome, Edge e Firefox durante a
    /// avaliação: o navegador recusa o site antes de abrir.
    pub politica_navegador: bool,
    /// Internet liberada, menos as listas de bloqueio (IA, mensagens, cola). Desligado (o padrão),
    /// só abrem os sites da lista.
    pub internet_livre: bool,
    /// Detecções ligadas; uma desligada não gera ocorrência.
    pub detectar: Detectar,
    pub transmissao: Option<ModoTransmissao>,
    /// Máquinas de verdade (central ligada): o simulador para e as máquinas começam desligadas.
    pub ao_vivo: bool,
    /// Conferência do registro da central, preenchida antes de exportar.
    pub lacre: Option<Lacre>,
    proximo_id: u64,
    rng: SmallRng,
    /// Alunos que ainda vão entrar, com o segundo em que entram.
    fila_entrada: Vec<(u64, usize)>,
    /// Máquinas que voltam sozinhas depois de N passos (agente/rede).
    retornos: Vec<(u64, usize, TipoEvento)>,
    /// Trocas rápidas de janela que ainda vão voltar: (tique, assento, tela anterior).
    voltas: Vec<(u64, usize, Tela)>,
    /// Passos de simulação desde o início (conta também durante a pausa).
    tique: u64,
}

/// O que o simulador sorteia a cada ocorrência espontânea.
#[derive(Clone, Copy)]
enum Sorteio {
    TrocaJanela,
    Colagem,
    SitePermitido,
    Burla(Demo),
}

/// Em média, uma ocorrência espontânea a cada 30 s.
const CHANCE_POR_SEGUNDO: f64 = 1.0 / 30.0;
/// Segundos de avaliação antes da primeira ocorrência (a turma ainda está entrando).
const CARENCIA_SEG: u64 = 25;
/// Em média, um aluno chama o professor a cada 4 minutos.
const CHANCE_CHAMADO: f64 = 1.0 / 240.0;
/// Fração da duração a partir da qual os alunos começam a terminar.
const INICIO_ENTREGAS: f32 = 0.55;
/// Depois disso, em média, uma entrega a cada 40 s.
const CHANCE_ENTREGA: f64 = 1.0 / 40.0;
/// Pesos (somam 100): 70 % ruído informativo, 20 % alerta, 10 % crítico.
const PESOS: [(Sorteio, u32); 9] = [
    (Sorteio::TrocaJanela, 34),
    (Sorteio::SitePermitido, 20),
    (Sorteio::Colagem, 16),
    (Sorteio::Burla(Demo::ProgramaMensagem), 11),
    (Sorteio::Burla(Demo::Usb), 9),
    (Sorteio::Burla(Demo::SiteIa), 4),
    (Sorteio::Burla(Demo::ExtensaoIde), 3),
    (Sorteio::Burla(Demo::Desconectar), 2),
    (Sorteio::Burla(Demo::EncerrarAgente), 1),
];

impl Sala {
    /// Sala no laboratório da turma (ou no primeiro cadastrado).
    pub fn nova(turma: Turma) -> Self {
        let labs = lab::padrao();
        let lab = labs
            .iter()
            .find(|l| l.nome == turma.laboratorio)
            .unwrap_or(&labs[0])
            .clone();
        Sala::nova_em(turma, lab)
    }

    pub fn nova_em(mut turma: Turma, lab: Laboratorio) -> Self {
        let mut rng = SmallRng::seed_from_u64(42);
        turma.laboratorio = lab.nome.clone();
        let assentos = lab.assentos();
        let maquinas = maquinas_novas(assentos.len(), &mut rng);
        let duracao_min = turma.duracao_min;
        Sala {
            turma,
            titulo: "Avaliação prática".into(),
            lugares: vec![None; assentos.len()],
            lugares_marcados: false,
            lab,
            assentos,
            maquinas,
            eventos: Vec::new(),
            fase: FaseSessao::Preparando,
            inicio: None,
            decorrido_seg: 0,
            duracao_min,
            sites_permitidos: suap::sites_permitidos_padrao(),
            sites_basicos: suap::sites_basicos(),
            programas: suap::programas_bloqueados_padrao(),
            bloqueio_ativo: true,
            politica_navegador: true,
            internet_livre: false,
            detectar: Detectar::default(),
            transmissao: None,
            ao_vivo: false,
            lacre: None,
            proximo_id: 1,
            rng,
            fila_entrada: Vec::new(),
            retornos: Vec::new(),
            voltas: Vec::new(),
            tique: 0,
        }
    }

    // ---------- preparação: laboratório e lugares ----------

    /// Troca o laboratório (só antes de iniciar). Os lugares marcados recomeçam.
    pub fn trocar_laboratorio(&mut self, lab: Laboratorio) {
        if self.fase != FaseSessao::Preparando {
            return;
        }
        self.turma.laboratorio = lab.nome.clone();
        self.assentos = lab.assentos();
        self.maquinas = if self.ao_vivo {
            vec![maquina_vazia(); self.assentos.len()]
        } else {
            maquinas_novas(self.assentos.len(), &mut self.rng)
        };
        self.lugares = vec![None; self.assentos.len()];
        self.lab = lab;
    }

    /// Máquina reservada para o aluno, se houver.
    pub fn lugar_de(&self, aluno: usize) -> Option<usize> {
        self.lugares.iter().position(|l| *l == Some(aluno))
    }

    /// A máquina do assento `a` está, na verdade, no assento `b` (o lugar da instalação estava
    /// errado): troca as duas de lugar, com o histórico de ocorrências junto.
    pub fn trocar_maquinas(&mut self, a: usize, b: usize) {
        if a == b || a >= self.maquinas.len() || b >= self.maquinas.len() {
            return;
        }
        self.maquinas.swap(a, b);
        for evento in &mut self.eventos {
            evento.assento = match evento.assento {
                Some(x) if x == a => Some(b),
                Some(x) if x == b => Some(a),
                outro => outro,
            };
        }
    }

    /// Distribui a turma inteira pelas máquinas ligadas (as desligadas ficam de fora).
    pub fn distribuir(&mut self, modo: Distribuicao) {
        let mut alunos: Vec<usize> = (0..self.turma.alunos.len()).collect();
        match modo {
            Distribuicao::Alfabetica | Distribuicao::Espacada => {
                alunos.sort_by_key(|&i| crate::model::chave_ordem(&self.turma.alunos[i].nome))
            }
            Distribuicao::Aleatoria => alunos.shuffle(&mut self.rng),
        }
        let ligadas: Vec<usize> = (0..self.assentos.len())
            .filter(|&a| self.maquinas[a].online)
            .collect();
        let ordem: Vec<usize> = if modo == Distribuicao::Espacada {
            // Xadrez: em cada fileira, uma sim, uma não, alternando de fileira para fileira.
            let (xadrez, resto): (Vec<usize>, Vec<usize>) = ligadas.iter().partition(|&&a| {
                let s = &self.assentos[a];
                let coluna = s.posicao
                    + if s.lado == Lado::Direito {
                        self.lab.esquerda
                    } else {
                        0
                    };
                (s.fileira as usize + coluna as usize) % 2 == 1
            });
            xadrez.into_iter().chain(resto).collect()
        } else {
            ligadas
        };
        self.lugares = vec![None; self.assentos.len()];
        for (aluno, assento) in alunos.into_iter().zip(ordem) {
            self.lugares[assento] = Some(aluno);
        }
        self.lugares_marcados = true;
    }

    pub fn limpar_lugares(&mut self) {
        self.lugares = vec![None; self.assentos.len()];
    }

    /// Põe o aluno na máquina. Se ela já era de outro, os dois trocam de lugar.
    pub fn colocar(&mut self, aluno: usize, assento: usize) {
        if assento >= self.lugares.len() || aluno >= self.turma.alunos.len() {
            return;
        }
        let antes = self.lugar_de(aluno);
        let ocupante = self.lugares[assento];
        if let Some(a) = antes {
            self.lugares[a] = ocupante.filter(|&o| o != aluno);
        }
        self.lugares[assento] = Some(aluno);
        self.lugares_marcados = true;
    }

    pub fn tirar(&mut self, assento: usize) {
        if let Some(l) = self.lugares.get_mut(assento) {
            *l = None;
        }
    }

    /// Alunos da turma que ainda não entraram, com a máquina reservada (se houver),
    /// em ordem alfabética.
    pub fn faltando(&self) -> Vec<(usize, Option<usize>)> {
        let mut v: Vec<(usize, Option<usize>)> = (0..self.turma.alunos.len())
            .filter(|i| !self.maquinas.iter().any(|m| m.aluno == Some(*i)))
            .map(|i| {
                (
                    i,
                    if self.lugares_marcados {
                        self.lugar_de(i)
                    } else {
                        None
                    },
                )
            })
            .collect();
        v.sort_by_key(|&(i, _)| crate::model::chave_ordem(&self.turma.alunos[i].nome));
        v
    }

    // ---------- consultas ----------

    pub fn status(&self, assento: usize) -> Status {
        let m = &self.maquinas[assento];
        if m.aluno.is_some() && m.cancelada_em.is_some() {
            return Status::Cancelada;
        }
        match (m.online, m.aluno) {
            (false, Some(_)) => Status::Desconectada,
            (false, None) => Status::Desligada,
            (true, None) => Status::Livre,
            // Um alerta sem revisão continua à vista mesmo depois da entrega.
            (true, Some(_)) => match m.pendente {
                Some(Severidade::Critico) => Status::Critico,
                Some(Severidade::Alerta) => Status::Alerta,
                _ if m.entregou_em.is_some() => Status::Entregue,
                _ => Status::Normal,
            },
        }
    }

    pub fn aluno_do_assento(&self, assento: usize) -> Option<&Aluno> {
        self.maquinas[assento].aluno.map(|i| &self.turma.alunos[i])
    }

    pub fn eventos_do_assento(&self, assento: usize) -> impl Iterator<Item = &Evento> {
        self.eventos
            .iter()
            .rev()
            .filter(move |e| e.assento == Some(assento))
    }

    pub fn restante_seg(&self) -> i64 {
        self.duracao_min as i64 * 60 - self.decorrido_seg as i64
    }

    pub fn presenca(&self) -> (usize, usize) {
        let presentes = self.maquinas.iter().filter(|m| m.aluno.is_some()).count();
        (presentes, self.turma.total_esperado())
    }

    /// (online com aluno, em alerta/crítico, desconectadas)
    pub fn resumo_maquinas(&self) -> (usize, usize, usize) {
        let mut r = (0, 0, 0);
        for i in 0..self.maquinas.len() {
            match self.status(i) {
                Status::Normal | Status::Entregue => r.0 += 1,
                Status::Alerta | Status::Critico => {
                    r.0 += 1;
                    r.1 += 1
                }
                Status::Desconectada => r.2 += 1,
                _ => {}
            }
        }
        r
    }

    /// Alunos que já avisaram que terminaram.
    pub fn entregas(&self) -> usize {
        self.maquinas
            .iter()
            .filter(|m| m.aluno.is_some() && m.entregou_em.is_some())
            .count()
    }

    /// Assentos com chamado aberto, do mais antigo ao mais recente.
    pub fn chamados(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.maquinas.len())
            .filter(|&i| self.maquinas[i].chamou_em.is_some())
            .collect();
        v.sort_by_key(|&i| self.maquinas[i].chamou_em);
        v
    }

    /// Alunos da turma que não entraram em nenhuma máquina.
    pub fn ausentes(&self) -> Vec<&Aluno> {
        (0..self.turma.alunos.len())
            .filter(|i| !self.maquinas.iter().any(|m| m.aluno == Some(*i)))
            .map(|i| &self.turma.alunos[i])
            .collect()
    }

    /// Ocorrências suspeitas por 10 minutos de avaliação.
    pub fn taxa_alertas(&self) -> f32 {
        let total = self.eventos.iter().filter(|e| e.tipo.suspeito()).count() as f32;
        let minutos = (self.decorrido_seg as f32 / 60.0).max(1.0);
        total / minutos * 10.0
    }

    // ---------- ações do professor (mock) ----------

    pub fn iniciar(&mut self) {
        if self.fase != FaseSessao::Preparando {
            return;
        }
        self.fase = FaseSessao::EmAndamento;
        self.inicio = Some(Local::now());
        self.registrar(
            None,
            TipoEvento::SessaoIniciada,
            Severidade::Info,
            "Avaliação iniciada",
            "Monitoramento ativo em todas as máquinas",
        );
        if self.ao_vivo || self.turma.alunos.is_empty() {
            self.fila_entrada.clear();
            return;
        }
        // Quem vai entrar e quando: a maioria nos primeiros 20 s, alguns atrasados, alguns faltam.
        let mut alunos: Vec<usize> = (0..self.turma.alunos.len()).collect();
        alunos.shuffle(&mut self.rng);
        let faltas = (alunos.len() / 12).max(1);
        alunos.truncate(alunos.len() - faltas);
        self.fila_entrada = alunos
            .into_iter()
            .enumerate()
            .map(|(k, a)| {
                let seg = if k % 11 == 10 {
                    35 + self.rng.gen_range(0..40)
                } else {
                    1 + self.rng.gen_range(0..18)
                };
                (seg, a)
            })
            .collect();
    }

    /// Painel reaberto com a avaliação ainda correndo nas máquinas: volta ao ponto em que ela
    /// está (tempo decorrido sem as pausas, duração com o tempo acrescentado).
    pub fn retomar_em_andamento(
        &mut self,
        inicio: DateTime<Local>,
        decorrido_seg: u64,
        duracao_min: u32,
        pausada: bool,
    ) {
        if self.fase != FaseSessao::Preparando {
            return;
        }
        self.fase = if pausada {
            FaseSessao::Pausada
        } else {
            FaseSessao::EmAndamento
        };
        self.inicio = Some(inicio);
        self.decorrido_seg = decorrido_seg;
        self.duracao_min = duracao_min.max(1);
        self.fila_entrada.clear();
        self.registrar(
            None,
            TipoEvento::SessaoRetomada,
            Severidade::Info,
            "Painel reaberto",
            "A avaliação seguiu nas máquinas e foi retomada aqui",
        );
    }

    pub fn pausar(&mut self) {
        if self.fase == FaseSessao::EmAndamento {
            self.fase = FaseSessao::Pausada;
            self.registrar(
                None,
                TipoEvento::SessaoPausada,
                Severidade::Info,
                "Avaliação pausada",
                "O monitoramento continua registrando eventos",
            );
        }
    }

    pub fn retomar(&mut self) {
        if self.fase == FaseSessao::Pausada {
            self.fase = FaseSessao::EmAndamento;
            self.registrar(
                None,
                TipoEvento::SessaoRetomada,
                Severidade::Info,
                "Avaliação retomada",
                "",
            );
        }
    }

    pub fn encerrar(&mut self) {
        if matches!(self.fase, FaseSessao::EmAndamento | FaseSessao::Pausada) {
            self.fase = FaseSessao::Encerrada;
            self.transmissao = None;
            for m in &mut self.maquinas {
                m.bloqueada = false;
                m.recebendo_transmissao = false;
                m.chamou_em = None;
            }
            self.registrar(
                None,
                TipoEvento::SessaoEncerrada,
                Severidade::Info,
                "Avaliação encerrada",
                "Monitoramento desligado nas máquinas dos alunos",
            );
        }
    }

    pub fn adicionar_tempo(&mut self, minutos: u32) {
        self.duracao_min += minutos;
        self.registrar(
            None,
            TipoEvento::TempoAdicionado,
            Severidade::Info,
            &format!("Mais {minutos} min de avaliação"),
            "",
        );
    }

    /// Marca as ocorrências do assento como revisadas e devolve a severidade que estava pendente.
    pub fn marcar_visto(&mut self, assento: usize) -> Option<Severidade> {
        let antes = self.maquinas[assento].pendente.take();
        if antes.is_some() {
            self.registrar(
                Some(assento),
                TipoEvento::AlertaVisto,
                Severidade::Info,
                "Ocorrência revisada pelo professor",
                "",
            );
        }
        antes
    }

    /// Volta a deixar o assento pendente (desfazer o "visto").
    pub fn restaurar_pendente(&mut self, assento: usize, severidade: Severidade) {
        let m = &mut self.maquinas[assento];
        if m.pendente.map_or(true, |p| severidade > p) {
            m.pendente = Some(severidade);
        }
    }

    /// O aluno chama o professor (vem do app do aluno).
    pub fn chamar(&mut self, assento: usize) -> Option<u64> {
        let m = &self.maquinas[assento];
        if m.aluno.is_none() || m.chamou_em.is_some() || m.entregou_em.is_some() {
            return None;
        }
        self.maquinas[assento].chamou_em = Some(Local::now());
        let nome = self
            .aluno_do_assento(assento)
            .map(|a| a.nome_curto())
            .unwrap_or_default();
        Some(self.registrar(
            Some(assento),
            TipoEvento::Chamado,
            Severidade::Info,
            &format!("{nome} chamou o professor"),
            "Pela pílula do Atalaia",
        ))
    }

    /// O professor atende o chamado: o aluno vê "a caminho".
    pub fn atender(&mut self, assento: usize) -> bool {
        if self.maquinas[assento].chamou_em.take().is_none() {
            return false;
        }
        let nome = self
            .aluno_do_assento(assento)
            .map(|a| a.nome_curto())
            .unwrap_or_default();
        self.registrar(
            Some(assento),
            TipoEvento::ChamadoAtendido,
            Severidade::Info,
            &format!("Chamado de {nome} atendido"),
            "O aluno vê que você está a caminho",
        );
        true
    }

    /// O aluno avisa que terminou: o monitoramento da máquina é desligado.
    pub fn entregar(&mut self, assento: usize) -> Option<u64> {
        let m = &mut self.maquinas[assento];
        if m.aluno.is_none() || m.entregou_em.is_some() {
            return None;
        }
        m.entregou_em = Some(Local::now());
        m.chamou_em = None;
        m.bloqueada = false;
        m.recebendo_transmissao = false;
        let nome = self
            .aluno_do_assento(assento)
            .map(|a| a.nome_curto())
            .unwrap_or_default();
        Some(self.registrar(
            Some(assento),
            TipoEvento::Entrega,
            Severidade::Info,
            &format!("{nome} terminou a avaliação"),
            "Monitoramento desta máquina desligado",
        ))
    }

    /// O professor cancela a prova deste aluno: o cartão fica desativado, os pedidos dele
    /// (chamado, término) deixam de valer e o cancelamento entra no relatório.
    pub fn cancelar_prova(&mut self, assento: usize) -> Option<u64> {
        let m = &mut self.maquinas[assento];
        if m.aluno.is_none() || m.cancelada_em.is_some() {
            return None;
        }
        m.cancelada_em = Some(Local::now());
        m.chamou_em = None;
        m.pendente = None;
        m.bloqueada = true;
        m.recebendo_transmissao = false;
        let nome = self
            .aluno_do_assento(assento)
            .map(|a| a.nome_curto())
            .unwrap_or_default();
        Some(self.registrar(
            Some(assento),
            TipoEvento::ProvaCancelada,
            Severidade::Alerta,
            &format!("Prova de {nome} cancelada pelo professor"),
            "Tela bloqueada até o fim da avaliação",
        ))
    }

    /// Alunos com a prova cancelada pelo professor, em ordem de cancelamento.
    pub fn canceladas(&self) -> Vec<usize> {
        let mut v: Vec<usize> = (0..self.maquinas.len())
            .filter(|&i| {
                self.maquinas[i].aluno.is_some() && self.maquinas[i].cancelada_em.is_some()
            })
            .collect();
        v.sort_by_key(|&i| self.maquinas[i].cancelada_em);
        v
    }

    pub fn capturar_tela(&mut self, assento: usize) {
        self.registrar(
            Some(assento),
            TipoEvento::CapturaTela,
            Severidade::Info,
            "Captura de tela solicitada",
            "Imagem anexada ao histórico",
        );
    }

    pub fn encerrar_processo(&mut self, assento: usize, pid: u32) {
        let m = &mut self.maquinas[assento];
        if let Some(pos) = m.processos.iter().position(|p| p.pid == pid) {
            let p = m.processos.remove(pos);
            if matches!(m.tela, Tela::Navegador { .. }) && p.nome.contains("chrome") {
                m.tela = Tela::Ide {
                    arquivo: "Main.java".into(),
                };
            }
            // Fechar o navegador fecha as abas.
            if p.nome.contains("chrome") {
                m.abas.clear();
            }
            self.registrar(
                Some(assento),
                TipoEvento::ProcessoEncerrado(p.nome.clone()),
                Severidade::Info,
                &format!("{} encerrado pelo professor", p.nome),
                &format!("PID {}", p.pid),
            );
        }
    }

    pub fn bloquear_telas(&mut self, alvos: &[usize], bloquear: bool) {
        for &a in alvos {
            if self.maquinas[a].aluno.is_none() {
                continue;
            }
            self.maquinas[a].bloqueada = bloquear;
            let (tipo, titulo) = if bloquear {
                (TipoEvento::TelaBloqueada, "Tela bloqueada")
            } else {
                (TipoEvento::TelaDesbloqueada, "Tela desbloqueada")
            };
            self.registrar(Some(a), tipo, Severidade::Info, titulo, "");
        }
    }

    pub fn enviar_mensagem(&mut self, alvos: &[usize], texto: &str) {
        for &a in alvos {
            if self.maquinas[a].aluno.is_some() {
                self.registrar(
                    Some(a),
                    TipoEvento::Mensagem,
                    Severidade::Info,
                    "Mensagem enviada",
                    texto,
                );
            }
        }
    }

    pub fn iniciar_transmissao(&mut self, alvos: &[usize], modo: ModoTransmissao) {
        self.transmissao = Some(modo);
        for &a in alvos {
            if self.maquinas[a].aluno.is_some() {
                self.maquinas[a].recebendo_transmissao = true;
            }
        }
        let n = alvos
            .iter()
            .filter(|&&a| self.maquinas[a].aluno.is_some())
            .count();
        let modo_txt = match modo {
            ModoTransmissao::TelaCheia => "tela cheia, entrada bloqueada",
            ModoTransmissao::Janela => "em janela",
        };
        self.registrar(
            None,
            TipoEvento::TransmissaoIniciada,
            Severidade::Info,
            &if n == 1 {
                "Transmitindo para 1 aluno".to_string()
            } else {
                format!("Transmitindo para {n} alunos")
            },
            modo_txt,
        );
    }

    pub fn encerrar_transmissao(&mut self) {
        if self.transmissao.take().is_some() {
            for m in &mut self.maquinas {
                m.recebendo_transmissao = false;
            }
            self.registrar(
                None,
                TipoEvento::TransmissaoEncerrada,
                Severidade::Info,
                "Transmissão encerrada",
                "",
            );
        }
    }

    // ---------- ao vivo: o que vem das máquinas de verdade ----------

    /// Passa a mostrar as máquinas de verdade: sem simulação, todas desligadas até o agente falar.
    pub fn ligar_ao_vivo(&mut self) {
        self.ao_vivo = true;
        self.fila_entrada.clear();
        self.maquinas = vec![maquina_vazia(); self.assentos.len()];
    }

    /// Evento que veio de fora (da central), com a hora em que aconteceu. Devolve o id.
    pub fn registrar_externo(
        &mut self,
        assento: Option<usize>,
        tipo: TipoEvento,
        severidade: Severidade,
        titulo: &str,
        detalhe: &str,
        hora: DateTime<Local>,
    ) -> u64 {
        let id = self.registrar(assento, tipo, severidade, titulo, detalhe);
        if let Some(evento) = self.eventos.last_mut().filter(|e| e.id == id) {
            evento.hora = hora;
        }
        id
    }

    /// Aluno da turma com esta matrícula; quem não está na lista entra nela.
    pub fn aluno_por_matricula(&mut self, matricula: &str, nome: &str) -> usize {
        if let Some(i) = self
            .turma
            .alunos
            .iter()
            .position(|a| a.matricula == matricula)
        {
            if !nome.trim().is_empty() {
                self.turma.alunos[i].nome = nome.trim().to_string();
            }
            return i;
        }
        let matiz = matricula
            .bytes()
            .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32))
            % 360;
        self.turma.alunos.push(Aluno {
            matricula: matricula.to_string(),
            nome: if nome.trim().is_empty() {
                matricula.to_string()
            } else {
                nome.trim().to_string()
            },
            curso: self.turma.curso.clone(),
            matiz: matiz as u16,
        });
        self.turma.alunos.len() - 1
    }

    /// Dispara uma burla do painel de demonstração. Sem `assento`, escolhe um aluno ao acaso.
    pub fn demo(&mut self, tipo: Demo, assento: Option<usize>) -> Option<u64> {
        let alvo = assento.or_else(|| self.aluno_aleatorio())?;
        match tipo {
            Demo::Chamar => self.chamar(alvo),
            Demo::Entregar => self.entregar(alvo),
            _ => Some(self.aplicar_burla(tipo, alvo)),
        }
    }

    // ---------- simulação ----------

    /// Avança a simulação em 1 segundo. Retorna os ids dos eventos novos (para toasts).
    pub fn passo(&mut self) -> Vec<u64> {
        let antes = self.proximo_id;
        if self.fase == FaseSessao::EmAndamento {
            self.decorrido_seg += 1;
        }
        if self.ao_vivo {
            return Vec::new();
        }
        if matches!(self.fase, FaseSessao::EmAndamento | FaseSessao::Pausada) {
            self.tique += 1;
            self.processar_entradas();
            self.processar_retornos();
            self.processar_voltas();
            self.ocorrencia_espontanea();
            self.acoes_dos_alunos();
        }
        (antes..self.proximo_id).collect()
    }

    /// Sorteia, com pouca frequência, uma ocorrência espontânea. A maior parte é ruído
    /// informativo; alertas e críticos são ocasionais e tendem a se repetir nos mesmos alunos.
    fn ocorrencia_espontanea(&mut self) {
        if self.decorrido_seg <= CARENCIA_SEG || !self.rng.gen_bool(CHANCE_POR_SEGUNDO) {
            return;
        }
        let total: u32 = PESOS.iter().map(|(_, p)| p).sum();
        let mut ponto = self.rng.gen_range(0..total);
        let mut sorteio = PESOS[0].0;
        for (s, peso) in PESOS {
            if ponto < peso {
                sorteio = s;
                break;
            }
            ponto -= peso;
        }
        match sorteio {
            Sorteio::Burla(tipo) => {
                // Poucos alunos concentram as ocorrências: metade das vezes é um reincidente.
                let reincidentes: Vec<usize> = (0..self.maquinas.len())
                    .filter(|&i| {
                        let m = &self.maquinas[i];
                        m.aluno.is_some()
                            && m.online
                            && m.ocorrencias > 0
                            && m.entregou_em.is_none()
                    })
                    .collect();
                let alvo = if !reincidentes.is_empty() && self.rng.gen_bool(0.5) {
                    reincidentes.choose(&mut self.rng).copied()
                } else {
                    self.aluno_aleatorio()
                };
                if let Some(a) = alvo {
                    self.aplicar_burla(tipo, a);
                }
            }
            ruido => {
                if let Some(a) = self.aluno_aleatorio() {
                    self.aplicar_ruido(ruido, a);
                }
            }
        }
    }

    /// Chamados ao professor de vez em quando e, perto do fim, as entregas.
    fn acoes_dos_alunos(&mut self) {
        if self.fase != FaseSessao::EmAndamento || self.decorrido_seg <= CARENCIA_SEG {
            return;
        }
        if self.chamados().len() < 2 && self.rng.gen_bool(CHANCE_CHAMADO) {
            if let Some(a) = self.aluno_aleatorio() {
                self.chamar(a);
            }
        }
        let progresso = self.decorrido_seg as f32 / (self.duracao_min as f32 * 60.0).max(1.0);
        if progresso >= INICIO_ENTREGAS && self.rng.gen_bool(CHANCE_ENTREGA) {
            if let Some(a) = self.aluno_aleatorio() {
                self.entregar(a);
            }
        }
    }

    fn aplicar_ruido(&mut self, sorteio: Sorteio, a: usize) {
        let nome = self
            .aluno_do_assento(a)
            .map(|al| al.nome_curto())
            .unwrap_or_else(|| self.assentos[a].pc.clone());
        match sorteio {
            Sorteio::TrocaJanela => {
                let seg = self.rng.gen_range(2..9);
                let destino = *[
                    "Explorador de Arquivos",
                    "Terminal",
                    "Configurações",
                    "Calculadora",
                ]
                .choose(&mut self.rng)
                .unwrap();
                self.janela_temporaria(a, destino, seg);
                self.registrar(
                    Some(a),
                    TipoEvento::TrocaJanela,
                    Severidade::Info,
                    &format!("{nome} alternou de janela"),
                    &format!("{destino} · {seg} s fora da IDE"),
                );
            }
            Sorteio::Colagem => {
                let linhas = self.rng.gen_range(3..24);
                self.registrar(
                    Some(a),
                    TipoEvento::Colagem,
                    Severidade::Info,
                    &format!("{nome} colou {linhas} linhas"),
                    "Área de transferência · origem na própria máquina",
                );
            }
            Sorteio::SitePermitido => {
                let Some(dominio) = self.sites_permitidos.choose(&mut self.rng).cloned() else {
                    return;
                };
                // Não cobre uma tentativa bloqueada que ainda está na tela.
                if matches!(self.maquinas[a].tela, Tela::Ide { .. } | Tela::Terminal) {
                    self.maquinas[a].tela = Tela::Navegador {
                        dominio: dominio.clone(),
                        bloqueado: false,
                    };
                }
                let pid = self.rng.gen_range(12000..16000);
                self.abrir_aba(a, pid, &dominio, false);
                self.registrar(
                    Some(a),
                    TipoEvento::SitePermitido(dominio.clone()),
                    Severidade::Info,
                    &format!("{nome} abriu {dominio}"),
                    "Domínio na lista de permitidos",
                );
            }
            Sorteio::Burla(_) => {}
        }
    }

    fn processar_entradas(&mut self) {
        let agora = self.decorrido_seg;
        let prontos: Vec<usize> = self
            .fila_entrada
            .iter()
            .filter(|(s, _)| *s <= agora)
            .map(|(_, a)| *a)
            .collect();
        self.fila_entrada.retain(|(s, _)| *s > agora);
        for aluno in prontos {
            // Com lugar marcado, vai para a máquina dele; senão (ou se ela estiver desligada ou
            // ocupada), para a primeira livre que não está reservada para outro aluno.
            let reservado = if self.lugares_marcados {
                self.lugar_de(aluno)
            } else {
                None
            };
            let livre = |i: usize| self.maquinas[i].online && self.maquinas[i].aluno.is_none();
            let alvo = reservado
                .filter(|&r| livre(r))
                .or_else(|| {
                    (0..self.maquinas.len()).find(|&i| {
                        livre(i) && (!self.lugares_marcados || self.lugares[i].is_none())
                    })
                })
                .or_else(|| (0..self.maquinas.len()).find(|&i| livre(i)));
            let Some(a) = alvo else { continue };
            let atrasado = agora > 30;
            let arquivo = [
                "Main.java",
                "Conta.java",
                "Banco.java",
                "consultas.sql",
                "lista.py",
            ][aluno % 5]
                .to_string();
            let m = &mut self.maquinas[a];
            m.aluno = Some(aluno);
            m.entrou_em = Some(Local::now());
            m.atrasado = atrasado;
            m.tela = if aluno % 7 == 3 {
                Tela::Terminal
            } else {
                Tela::Ide { arquivo }
            };
            m.processos = processos_base(&mut self.rng);
            // A maioria já entra com o navegador aberto no AVA e, às vezes, numa documentação.
            if aluno % 5 != 4 {
                let pid = self.rng.gen_range(12000..16000);
                m.processos.push(processo(
                    pid,
                    "chrome.exe",
                    "Google Chrome",
                    260 + (aluno as u32 % 7) * 30,
                    false,
                ));
                m.abas.push(Aba {
                    dominio: "ava.ifrn.edu.br".into(),
                    titulo: titulo_do_site("ava.ifrn.edu.br"),
                    bloqueada: false,
                    ativa: aluno % 3 != 0,
                });
                if aluno % 3 == 0 {
                    let doc = self
                        .sites_permitidos
                        .get(2 + aluno % 3)
                        .cloned()
                        .unwrap_or_else(|| "docs.oracle.com".into());
                    m.abas.push(Aba {
                        titulo: titulo_do_site(&doc),
                        dominio: doc,
                        bloqueada: false,
                        ativa: true,
                    });
                }
            }
            let nome = self.turma.alunos[aluno].nome_curto();
            if atrasado {
                self.registrar(
                    Some(a),
                    TipoEvento::EntradaAtrasada,
                    Severidade::Info,
                    &format!("{nome} entrou atrasado"),
                    "Matrícula confirmada após o início",
                );
            } else {
                self.registrar(
                    Some(a),
                    TipoEvento::Entrada,
                    Severidade::Info,
                    &format!("{nome} entrou"),
                    "Matrícula confirmada",
                );
            }
        }
    }

    fn processar_retornos(&mut self) {
        let agora = self.tique;
        let prontos: Vec<(usize, TipoEvento)> = self
            .retornos
            .iter()
            .filter(|(s, _, _)| *s <= agora)
            .map(|(_, a, t)| (*a, t.clone()))
            .collect();
        self.retornos.retain(|(s, _, _)| *s > agora);
        for (a, tipo) in prontos {
            self.maquinas[a].online = true;
            let titulo = match tipo {
                TipoEvento::AgenteRestaurado => "Agente restaurado automaticamente",
                _ => "Máquina reconectada",
            };
            self.registrar(Some(a), tipo, Severidade::Info, titulo, "");
        }
    }

    fn processar_voltas(&mut self) {
        let agora = self.tique;
        let prontas: Vec<(usize, Tela)> = self
            .voltas
            .iter()
            .filter(|(t, _, _)| *t <= agora)
            .map(|(_, a, t)| (*a, t.clone()))
            .collect();
        self.voltas.retain(|(t, _, _)| *t > agora);
        for (a, tela) in prontas {
            // Só volta se ninguém trocou a janela de novo nesse meio-tempo.
            if matches!(self.maquinas[a].tela, Tela::Outra { .. }) {
                self.maquinas[a].tela = tela;
            }
        }
    }

    /// Põe um programa em primeiro plano por alguns segundos e depois volta à janela anterior.
    fn janela_temporaria(&mut self, a: usize, titulo: &str, segundos: u64) {
        let antes = std::mem::replace(
            &mut self.maquinas[a].tela,
            Tela::Outra {
                titulo: titulo.into(),
            },
        );
        let antes = if let Tela::Outra { .. } = antes {
            Tela::Ide {
                arquivo: String::new(),
            }
        } else {
            antes
        };
        self.voltas.push((self.tique + segundos, a, antes));
    }

    /// Abre (ou traz para a frente) uma aba no navegador do aluno, abrindo o navegador se
    /// preciso. No máximo oito abas: a mais antiga fecha.
    fn abrir_aba(&mut self, a: usize, pid: u32, dominio: &str, bloqueada: bool) {
        let m = &mut self.maquinas[a];
        if !m.processos.iter().any(|p| p.nome == "chrome.exe") {
            m.processos
                .push(processo(pid, "chrome.exe", "Google Chrome", 412, bloqueada));
        }
        for aba in &mut m.abas {
            aba.ativa = false;
        }
        match m.abas.iter_mut().find(|x| x.dominio == dominio) {
            Some(aba) => {
                aba.ativa = true;
                aba.bloqueada = bloqueada;
            }
            None => {
                if m.abas.len() >= 8 {
                    m.abas.remove(0);
                }
                m.abas.push(Aba {
                    dominio: dominio.into(),
                    titulo: titulo_do_site(dominio),
                    bloqueada,
                    ativa: true,
                });
            }
        }
    }

    fn aluno_aleatorio(&mut self) -> Option<usize> {
        let ocupados: Vec<usize> = (0..self.maquinas.len())
            .filter(|&i| {
                self.maquinas[i].aluno.is_some()
                    && self.maquinas[i].online
                    && self.maquinas[i].entregou_em.is_none()
            })
            .collect();
        ocupados.choose(&mut self.rng).copied()
    }

    fn aplicar_burla(&mut self, tipo: Demo, a: usize) -> u64 {
        let nome = self
            .aluno_do_assento(a)
            .map(|al| al.nome_curto())
            .unwrap_or_else(|| self.assentos[a].pc.clone());
        let pid = self.rng.gen_range(2000..30000);
        let bloqueio = self.bloqueio_ativo;
        let acao = if bloqueio {
            "bloqueado e registrado"
        } else {
            "registrado"
        };
        match tipo {
            Demo::SiteIa => {
                let dominio = *[
                    "chatgpt.com",
                    "claude.ai",
                    "gemini.google.com",
                    "copilot.microsoft.com",
                    "deepseek.com",
                    "perplexity.ai",
                ]
                .choose(&mut self.rng)
                .unwrap();
                self.maquinas[a].tela = Tela::Navegador {
                    dominio: dominio.into(),
                    bloqueado: bloqueio,
                };
                self.abrir_aba(a, pid, dominio, bloqueio);
                if let Some(p) = self.maquinas[a]
                    .processos
                    .iter_mut()
                    .find(|p| p.nome == "chrome.exe")
                {
                    p.suspeito = true;
                }
                self.registrar(
                    Some(a),
                    TipoEvento::SiteBloqueado(dominio.into()),
                    Severidade::Critico,
                    &format!("{nome} tentou acessar {dominio}"),
                    &format!("Domínio fora da lista de permitidos · {acao}"),
                )
            }
            Demo::ExtensaoIde => {
                let ext = *["GitHub Copilot", "Codeium", "Tabnine", "Continue"]
                    .choose(&mut self.rng)
                    .unwrap();
                self.registrar(
                    Some(a),
                    TipoEvento::ExtensaoIde(ext.into()),
                    Severidade::Critico,
                    &format!("{nome} ativou {ext} na IDE"),
                    &format!("Extensão de IA no VS Code · {acao}"),
                )
            }
            Demo::ProgramaMensagem => {
                let (prog, exe) = *[
                    ("WhatsApp", "WhatsApp.exe"),
                    ("Discord", "Discord.exe"),
                    ("Telegram", "Telegram.exe"),
                ]
                .choose(&mut self.rng)
                .unwrap();
                if !bloqueio {
                    self.maquinas[a]
                        .processos
                        .push(processo(pid, exe, prog, 180, true));
                    self.janela_temporaria(a, prog, 20);
                }
                self.registrar(
                    Some(a),
                    TipoEvento::ProgramaBloqueado(prog.into()),
                    Severidade::Alerta,
                    &format!("{nome} abriu {prog}"),
                    &format!("{exe} está na lista de bloqueio · {acao}"),
                )
            }
            Demo::EncerrarAgente => {
                self.maquinas[a].online = false;
                let volta = self.tique + 6;
                self.retornos.push((volta, a, TipoEvento::AgenteRestaurado));
                self.registrar(
                    Some(a),
                    TipoEvento::AgenteEncerrado,
                    Severidade::Critico,
                    &format!("Agente parou de responder em {}", self.assentos[a].pc),
                    &format!("{nome} · tentativa de encerrar atalaia-agente.exe"),
                )
            }
            Demo::Desconectar => {
                self.maquinas[a].online = false;
                let volta = self.tique + 10 + self.rng.gen_range(0..10);
                self.retornos.push((volta, a, TipoEvento::Reconexao));
                self.registrar(
                    Some(a),
                    TipoEvento::Desconexao,
                    Severidade::Critico,
                    &format!("{} desconectou da rede", self.assentos[a].pc),
                    &format!("{nome} · sem sinal do agente"),
                )
            }
            Demo::Usb => self.registrar(
                Some(a),
                TipoEvento::Usb,
                Severidade::Alerta,
                &format!("{nome} conectou um pendrive"),
                "Dispositivo USB de armazenamento · SanDisk 32 GB",
            ),
            Demo::MaquinaVirtual => {
                self.maquinas[a].processos.push(processo(
                    pid,
                    "VirtualBoxVM.exe",
                    "VirtualBox",
                    2048,
                    true,
                ));
                self.janela_temporaria(a, "Windows 10 · Oracle VirtualBox", 30);
                self.registrar(
                    Some(a),
                    TipoEvento::MaquinaVirtual,
                    Severidade::Critico,
                    &format!("{nome} iniciou uma máquina virtual"),
                    "VirtualBox detectado",
                )
            }
            // Ações do aluno, não burlas: tratadas em `demo`.
            Demo::Chamar | Demo::Entregar => 0,
        }
    }

    fn registrar(
        &mut self,
        assento: Option<usize>,
        tipo: TipoEvento,
        severidade: Severidade,
        titulo: &str,
        detalhe: &str,
    ) -> u64 {
        let id = self.proximo_id;
        self.proximo_id += 1;
        let d = self.detectar;
        let desligada = match tipo {
            TipoEvento::Usb => !d.usb,
            TipoEvento::MaquinaVirtual => !d.maquina_virtual,
            TipoEvento::ExtensaoIde(_) => !d.extensao_ide,
            TipoEvento::Colagem => !d.colagem,
            _ => false,
        };
        if desligada {
            return id;
        }
        if let Some(a) = assento {
            let m = &mut self.maquinas[a];
            if tipo.suspeito() {
                m.ocorrencias += 1;
            }
            if severidade > Severidade::Info && m.pendente.map_or(true, |p| severidade > p) {
                m.pendente = Some(severidade);
            }
        }
        self.eventos.push(Evento {
            id,
            hora: Local::now(),
            assento,
            tipo,
            severidade,
            titulo: titulo.into(),
            detalhe: detalhe.into(),
        });
        id
    }

    pub fn evento(&self, id: u64) -> Option<&Evento> {
        self.eventos.iter().rev().find(|e| e.id == id)
    }
}

fn processo(pid: u32, nome: &str, descricao: &str, memoria_mb: u32, suspeito: bool) -> Processo {
    Processo {
        pid,
        nome: nome.into(),
        descricao: descricao.into(),
        memoria_mb,
        suspeito,
    }
}

fn processos_base(rng: &mut SmallRng) -> Vec<Processo> {
    let mut v = vec![
        processo(
            rng.gen_range(4000..9000),
            "Code.exe",
            "Visual Studio Code",
            380 + rng.gen_range(0..120),
            false,
        ),
        processo(
            rng.gen_range(9000..12000),
            "java.exe",
            "Java Runtime",
            160 + rng.gen_range(0..80),
            false,
        ),
        processo(
            rng.gen_range(1000..2000),
            "explorer.exe",
            "Explorador do Windows",
            90,
            false,
        ),
        processo(
            rng.gen_range(600..900),
            "atalaia-agente.exe",
            "Agente Atalaia",
            18,
            false,
        ),
    ];
    v.sort_by_key(|p| p.pid);
    v
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn turma_sem_lista_so_inclui_quem_se_identificou() {
        let mut sala = Sala::nova(suap::turma_manual("X", "Y", "Z", "", 1));
        sala.ligar_ao_vivo();
        sala.iniciar();
        for _ in 0..60 {
            sala.passo();
        }
        assert!(sala.turma.alunos.is_empty());
        assert_eq!(sala.presenca(), (0, 1));
        assert!(sala.ausentes().is_empty());
        let ana = sala.aluno_por_matricula("20251094000001", "Ana Lima");
        sala.maquinas[0].aluno = Some(ana);
        let bruno = sala.aluno_por_matricula("20251094000002", "Bruno Sena");
        sala.maquinas[1].aluno = Some(bruno);
        assert_eq!(sala.presenca(), (2, 1));
        assert_eq!(sala.turma.alunos_esperados, Some(1));
        assert_eq!(sala.aluno_por_matricula("20251094000001", "Ana Lima"), ana);
        assert_eq!(sala.turma.alunos.len(), 2);
        let registro = crate::historico::de_sala(&sala, 1, Local::now());
        assert_eq!(registro.esperados, Some(1));
        assert_eq!(registro.matriculados, 2);
        assert_eq!(registro.presenca_texto(), "2 de 1 esperados");
    }

    #[test]
    fn demonstracao_sem_lista_tambem_pode_iniciar_vazia() {
        let mut sala = Sala::nova(suap::turma_manual("X", "Y", "Z", "", 25));
        sala.iniciar();
        for _ in 0..60 {
            sala.passo();
        }
        assert_eq!(sala.fase, FaseSessao::EmAndamento);
        assert_eq!(sala.presenca(), (0, 25));
        assert!(sala.turma.alunos.is_empty());
    }

    fn sala_rodando(passos: u32) -> Sala {
        let mut sala = Sala::nova(suap::turmas_de_hoje().remove(0));
        sala.iniciar();
        for _ in 0..passos {
            sala.passo();
        }
        sala
    }

    #[test]
    fn trocar_maquinas_leva_o_historico() {
        let mut sala = sala_rodando(0);
        sala.ligar_ao_vivo();
        sala.maquinas[0].online = true;
        sala.maquinas[0].ocorrencias = 3;
        let id = sala.registrar_externo(
            Some(0),
            TipoEvento::Usb,
            Severidade::Alerta,
            "USB",
            "",
            Local::now(),
        );
        let outro = sala.registrar_externo(
            Some(4),
            TipoEvento::Usb,
            Severidade::Alerta,
            "USB",
            "",
            Local::now(),
        );
        let (antes_0, antes_4) = (sala.maquinas[0].ocorrencias, sala.maquinas[4].ocorrencias);
        sala.trocar_maquinas(0, 4);
        assert!(sala.maquinas[4].online && sala.maquinas[4].ocorrencias == antes_0);
        assert_eq!(sala.maquinas[0].ocorrencias, antes_4);
        assert!(!sala.maquinas[0].online);
        assert_eq!(
            sala.eventos.iter().find(|e| e.id == id).unwrap().assento,
            Some(4)
        );
        assert_eq!(
            sala.eventos.iter().find(|e| e.id == outro).unwrap().assento,
            Some(0)
        );
        sala.trocar_maquinas(4, 999);
        assert!(
            sala.maquinas[4].online,
            "assento fora da planta não mexe em nada"
        );
    }

    #[test]
    fn simulador_calmo() {
        let sala = sala_rodando(90);
        assert!(
            sala.resumo_maquinas().1 <= 3,
            "poucas máquinas em alerta aos 90 s"
        );

        let sala = sala_rodando(600);
        let taxa = sala.taxa_alertas();
        assert!(
            (1.0..=12.0).contains(&taxa),
            "taxa de alertas plausível em 10 min: {taxa}"
        );
        let espontaneos = sala
            .eventos
            .iter()
            .filter(|e| {
                e.tipo.suspeito()
                    || matches!(
                        e.tipo,
                        TipoEvento::TrocaJanela
                            | TipoEvento::Colagem
                            | TipoEvento::SitePermitido(_)
                    )
            })
            .count();
        assert!(
            (12..=30).contains(&espontaneos),
            "~1 ocorrência a cada 25–40 s: {espontaneos}"
        );
        eprintln!(
            "10 min: {espontaneos} ocorrências, taxa {taxa:.1}, {} máquinas em alerta",
            sala.resumo_maquinas().1
        );
    }

    #[test]
    fn chamado_e_entrega() {
        let mut sala = sala_rodando(30);
        let a = (0..sala.maquinas.len())
            .find(|&i| sala.maquinas[i].aluno.is_some())
            .unwrap();
        assert!(sala.chamar(a).is_some());
        assert!(sala.chamar(a).is_none(), "um chamado aberto por vez");
        assert_eq!(sala.chamados(), vec![a]);
        assert!(sala.atender(a));
        assert!(sala.chamados().is_empty());
        sala.entregar(a);
        assert_eq!(sala.status(a), Status::Entregue);
        assert_eq!(sala.entregas(), 1);
        assert!(sala.chamar(a).is_none(), "quem terminou não chama");
    }

    #[test]
    fn todos_terminam_perto_do_fim() {
        let sala = sala_rodando(90 * 60);
        let presentes = sala.presenca().0;
        assert!(
            sala.entregas() * 10 >= presentes * 8,
            "{} de {presentes} terminaram",
            sala.entregas()
        );
    }

    #[test]
    fn demo_e_imediato() {
        let mut sala = sala_rodando(30);
        let antes = sala.eventos.len();
        assert!(sala.demo(Demo::SiteIa, None).is_some());
        assert_eq!(sala.eventos.len(), antes + 1);
    }

    #[test]
    fn prova_cancelada_desativa_o_cartao_e_vai_para_o_relatorio() {
        let mut sala = Sala::nova(suap::turmas_de_hoje().remove(0));
        sala.iniciar();
        let a = (0..200)
            .find_map(|_| {
                sala.passo();
                (0..sala.maquinas.len()).find(|&i| sala.maquinas[i].aluno.is_some())
            })
            .expect("algum aluno entra");
        assert!(sala.cancelar_prova(a).is_some());
        assert_eq!(sala.status(a), Status::Cancelada);
        assert!(
            sala.cancelar_prova(a).is_none(),
            "cancelar de novo não registra outra vez"
        );
        assert_eq!(sala.canceladas(), vec![a]);
        assert!(
            sala.eventos
                .iter()
                .any(|e| e.tipo == TipoEvento::ProvaCancelada && e.assento == Some(a))
        );
        let pdf = crate::exportar::relatorio_pdf(&sala);
        assert!(!pdf.is_empty());
    }
}

/// Máquina desligada e sem ninguém: o ponto de partida ao vivo.
fn maquina_vazia() -> Maquina {
    Maquina {
        aluno: None,
        nome_origem: String::new(),
        online: false,
        entrou_em: None,
        atrasado: false,
        processos: Vec::new(),
        abas: Vec::new(),
        tela: Tela::Desligada,
        pendente: None,
        ocorrencias: 0,
        bloqueada: false,
        recebendo_transmissao: false,
        chamou_em: None,
        entregou_em: None,
        cancelada_em: None,
    }
}

/// Máquinas de um laboratório antes da aula: quase todas ligadas, nenhuma com aluno.
fn maquinas_novas(n: usize, rng: &mut SmallRng) -> Vec<Maquina> {
    (0..n)
        .map(|_| {
            let online = rng.gen_bool(0.93);
            Maquina {
                aluno: None,
                nome_origem: String::new(),
                online,
                entrou_em: None,
                atrasado: false,
                processos: Vec::new(),
                abas: Vec::new(),
                tela: if online {
                    Tela::Ide {
                        arquivo: String::new(),
                    }
                } else {
                    Tela::Desligada
                },
                pendente: None,
                ocorrencias: 0,
                bloqueada: false,
                recebendo_transmissao: false,
                chamou_em: None,
                entregou_em: None,
                cancelada_em: None,
            }
        })
        .collect()
}
