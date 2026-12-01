//! Modelos do domínio. Tudo aqui é simulado: nada fala com rede, SUAP ou sistema operacional.

use chrono::{DateTime, Local};

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Aluno {
    pub matricula: String,
    pub nome: String,
    pub curso: String,
    /// Matiz (0–360) do avatar gerado, no lugar da foto do SUAP.
    pub matiz: u16,
}

impl Aluno {
    pub fn iniciais(&self) -> String {
        // Só palavras que começam com letra: sem nome informado, o "nome" é a matrícula, e o
        // avatar mostraria o primeiro dígito como se fosse uma inicial.
        let partes: Vec<&str> = self
            .nome
            .trim_end_matches(" (simulado)")
            .split_whitespace()
            .filter(|p| p.chars().next().is_some_and(char::is_alphabetic))
            .collect();
        let primeira = partes.first().and_then(|p| p.chars().next());
        let ultima = partes.last().and_then(|p| p.chars().next());
        match (primeira, ultima) {
            (Some(a), Some(b)) if partes.len() > 1 => format!("{a}{b}"),
            (Some(a), _) => a.to_string(),
            _ => "?".into(),
        }
    }

    /// Primeiro e último nome.
    pub fn nome_curto(&self) -> String {
        let nome = self.nome.strip_suffix(" (simulado)").unwrap_or(&self.nome);
        let partes: Vec<&str> = nome.split_whitespace().collect();
        let curto = match partes.as_slice() {
            [] => String::new(),
            [um] => um.to_string(),
            [primeiro, .., ultimo] => format!("{primeiro} {ultimo}"),
        };
        if nome != self.nome {
            format!("{curto} (simulado)")
        } else {
            curto
        }
    }
}

/// Chave para ordenar nomes em ordem alfabética sem tropeçar em acentos e maiúsculas.
pub fn chave_ordem(nome: &str) -> String {
    nome.chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'Á' | 'À' | 'Â' | 'Ã' => 'a',
            'é' | 'ê' | 'É' | 'Ê' => 'e',
            'í' | 'Í' => 'i',
            'ó' | 'ô' | 'õ' | 'Ó' | 'Ô' | 'Õ' => 'o',
            'ú' | 'ü' | 'Ú' | 'Ü' => 'u',
            'ç' | 'Ç' => 'c',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Turma {
    pub codigo: String,
    /// A lista contém dados de demonstração.
    pub lista_simulada: bool,
    /// Estimativa informada pelo professor quando não há lista nominal. Não cria alunos.
    pub alunos_esperados: Option<usize>,
    pub disciplina: String,
    pub sigla: String,
    pub curso: String,
    pub professor: String,
    pub horario: String,
    pub laboratorio: String,
    pub duracao_min: u32,
    pub alunos: Vec<Aluno>,
}

impl Turma {
    /// Referência para presença. A estimativa pode ser ultrapassada por entradas reais.
    pub fn total_esperado(&self) -> usize {
        self.alunos_esperados.unwrap_or(self.alunos.len())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lado {
    Esquerdo,
    Direito,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Assento {
    pub id: usize,
    /// 1..=7, a fileira 1 fica mais perto da mesa do professor.
    pub fileira: u8,
    pub lado: Lado,
    /// 0..3 da esquerda para a direita dentro do lado.
    pub posicao: u8,
    pub pc: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severidade {
    Info,
    Alerta,
    Critico,
}

impl Severidade {
    pub fn rotulo(self) -> &'static str {
        match self {
            Severidade::Info => "Info",
            Severidade::Alerta => "Alerta",
            Severidade::Critico => "Crítico",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Máquina ligada, sem aluno.
    Livre,
    Normal,
    Alerta,
    Critico,
    /// Tinha aluno e perdeu a conexão.
    Desconectada,
    /// Desligada e sem aluno.
    Desligada,
    /// O aluno avisou que terminou: o monitoramento da máquina foi desligado.
    Entregue,
    /// O professor cancelou a prova deste aluno: o cartão fica desativado.
    Cancelada,
}

impl Status {
    pub fn rotulo(self) -> &'static str {
        match self {
            Status::Livre => "Livre",
            Status::Normal => "Normal",
            Status::Alerta => "Alerta",
            Status::Critico => "Crítico",
            Status::Desconectada => "Desconectada",
            Status::Desligada => "Desligada",
            Status::Entregue => "Entregue",
            Status::Cancelada => "Prova cancelada",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TipoEvento {
    SessaoIniciada,
    SessaoPausada,
    SessaoRetomada,
    SessaoEncerrada,
    TempoAdicionado,
    Entrada,
    EntradaAtrasada,
    SiteBloqueado(String),
    ProgramaBloqueado(String),
    ExtensaoIde(String),
    AgenteEncerrado,
    AgenteRestaurado,
    Desconexao,
    Reconexao,
    Usb,
    MaquinaVirtual,
    /// Ruído informativo: o aluno saiu da IDE por alguns segundos.
    TrocaJanela,
    /// Ruído informativo: texto colado no editor.
    Colagem,
    /// Ruído informativo: navegação em um domínio permitido.
    SitePermitido(String),
    CapturaTela,
    ProcessoEncerrado(String),
    Mensagem,
    TelaBloqueada,
    TelaDesbloqueada,
    TransmissaoIniciada,
    TransmissaoEncerrada,
    AlertaVisto,
    /// O aluno pediu a presença do professor.
    Chamado,
    ChamadoAtendido,
    /// O aluno avisou que terminou a avaliação.
    Entrega,
    /// O professor cancelou a prova de um aluno.
    ProvaCancelada,
    /// Ocorrência do agente sem tipo próprio na interface (IA local, VPN, relógio...), pelo
    /// código que ele usa (`ia_local`, `interface_rede`...).
    Outro(String),
}

impl TipoEvento {
    pub fn rotulo(&self) -> &'static str {
        use TipoEvento::*;
        match self {
            SessaoIniciada | SessaoPausada | SessaoRetomada | SessaoEncerrada | TempoAdicionado => {
                "Sessão"
            }
            Entrada | EntradaAtrasada => "Entrada",
            SiteBloqueado(_) => "Site bloqueado",
            ProgramaBloqueado(_) => "Programa bloqueado",
            ExtensaoIde(_) => "Extensão de IDE",
            AgenteEncerrado | AgenteRestaurado => "Agente",
            Desconexao | Reconexao => "Rede",
            Usb => "USB",
            MaquinaVirtual => "Máquina virtual",
            TrocaJanela => "Troca de janela",
            Colagem => "Área de transferência",
            SitePermitido(_) => "Site permitido",
            CapturaTela => "Captura de tela",
            ProcessoEncerrado(_) => "Processo encerrado",
            Mensagem => "Mensagem",
            TelaBloqueada | TelaDesbloqueada => "Bloqueio de tela",
            TransmissaoIniciada | TransmissaoEncerrada => "Transmissão",
            AlertaVisto => "Revisão",
            Chamado | ChamadoAtendido => "Chamado",
            Entrega => "Entrega",
            ProvaCancelada => "Prova cancelada",
            Outro(codigo) => rotulo_do_agente(codigo),
        }
    }

    /// Nome do ícone em `ui/icons` (sem extensão).
    pub fn icone(&self) -> &'static str {
        use TipoEvento::*;
        match self {
            SessaoIniciada | SessaoRetomada => "play",
            SessaoPausada => "pause",
            SessaoEncerrada => "circle-stop",
            TempoAdicionado => "clock-plus",
            Entrada | EntradaAtrasada => "log-out",
            SiteBloqueado(_) => "globe",
            ProgramaBloqueado(_) => "ban",
            ExtensaoIde(_) => "puzzle",
            AgenteEncerrado => "shield-alert",
            AgenteRestaurado => "shield-check",
            Desconexao => "wifi-off",
            Reconexao => "wifi",
            Usb => "usb",
            MaquinaVirtual => "cpu",
            TrocaJanela => "app-window",
            Colagem => "copy",
            SitePermitido(_) => "globe",
            CapturaTela => "camera",
            ProcessoEncerrado(_) => "circle-x",
            Mensagem => "message-square",
            TelaBloqueada => "lock",
            TelaDesbloqueada => "lock-open",
            TransmissaoIniciada | TransmissaoEncerrada => "screen-share",
            AlertaVisto => "check",
            Chamado => "hand",
            ChamadoAtendido => "check",
            Entrega => "circle-check",
            ProvaCancelada => "circle-x",
            Outro(codigo) => icone_do_agente(codigo),
        }
    }

    /// Conta como ocorrência suspeita (entra nas taxas e no ranking).
    pub fn suspeito(&self) -> bool {
        use TipoEvento::*;
        matches!(
            self,
            SiteBloqueado(_)
                | ProgramaBloqueado(_)
                | ExtensaoIde(_)
                | AgenteEncerrado
                | Desconexao
                | Usb
                | MaquinaVirtual
        ) || matches!(self, Outro(codigo) if suspeito_do_agente(codigo))
    }
}

/// Ocorrências do agente que contam como suspeitas.
fn suspeito_do_agente(codigo: &str) -> bool {
    matches!(
        codigo,
        "ia_local"
            | "janela_ia"
            | "dns_cifrado"
            | "interface_rede"
            | "troca_usuario"
            | "sessao_remota"
            | "relogio_alterado"
            | "maquina_suspensa"
            | "programa_portatil"
            | "auxiliar_ausente"
            | "auxiliar_falso"
            | "painel_falso"
            | "site_nao_permitido"
            | "internet"
    )
}

fn rotulo_do_agente(codigo: &str) -> &'static str {
    match codigo {
        "ia_local" => "IA local",
        "janela_ia" => "Janela de IA",
        "dns_cifrado" => "DNS cifrado",
        "internet" | "site_nao_permitido" => "Site fora da lista",
        "interface_rede" | "interface_rede_caiu" | "rede_caiu" | "rede_voltou" => "Rede",
        "troca_usuario" | "sessao_remota" | "usuario_saiu" | "usuario_voltou" => {
            "Sessão do Windows"
        }
        "relogio_alterado" => "Relógio",
        "maquina_suspensa" => "Suspensão",
        "programa_portatil" => "Programa portátil",
        "auxiliar_ausente" | "auxiliar_falso" | "detector_indisponivel" => "Agente",
        "painel_inacessivel" | "painel_reencontrado" | "painel_falso" => "Conexão com o painel",
        "matricula_desconhecida"
        | "matricula_repetida"
        | "matricula_em_uso"
        | "troca_de_computador" => "Identificação",
        "extensao_removida" => "Extensão de IDE",
        "aba_fechada" => "Aba fechada",
        "chamado_cancelado" => "Chamado",
        "aviso_aceito" => "Aviso ao aluno",
        "nao_sou_eu" => "Identificação",
        _ => "Ocorrência",
    }
}

fn icone_do_agente(codigo: &str) -> &'static str {
    match codigo {
        "ia_local" => "cpu",
        "janela_ia" => "app-window",
        "dns_cifrado" | "internet" | "site_nao_permitido" | "aba_fechada" => "globe",
        "interface_rede" | "rede_voltou" | "painel_reencontrado" => "wifi",
        "interface_rede_caiu" | "rede_caiu" | "painel_inacessivel" => "wifi-off",
        "relogio_alterado" | "maquina_suspensa" => "clock-plus",
        "matricula_desconhecida"
        | "matricula_repetida"
        | "matricula_em_uso"
        | "troca_de_computador"
        | "nao_sou_eu"
        | "troca_usuario"
        | "sessao_remota" => "log-out",
        "chamado_cancelado" => "hand",
        "aviso_aceito" => "check",
        "extensao_removida" => "puzzle",
        _ => "shield-alert",
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Evento {
    pub id: u64,
    pub hora: DateTime<Local>,
    pub assento: Option<usize>,
    pub tipo: TipoEvento,
    pub severidade: Severidade,
    pub titulo: String,
    pub detalhe: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Processo {
    pub pid: u32,
    pub nome: String,
    pub descricao: String,
    pub memoria_mb: u32,
    pub suspeito: bool,
}

/// O que está na tela da máquina (só lido numa captura pedida pelo professor).
#[derive(Clone, Debug, PartialEq)]
pub enum Tela {
    Ide {
        arquivo: String,
    },
    Terminal,
    Navegador {
        dominio: String,
        bloqueado: bool,
    },
    /// Qualquer outro programa em primeiro plano, pelo título da janela.
    Outra {
        titulo: String,
    },
    Bloqueada,
    Transmissao,
    Desligada,
}

impl Tela {
    /// Programa em primeiro plano e o rótulo curto do cartão da grade: o ícone já diz o
    /// programa, então o texto fica só com o arquivo, o domínio ou o nome da janela.
    /// Programa: 0 nenhum, 1 IDE, 2 terminal, 3 navegador, 4 site bloqueado, 5 outra janela,
    /// 6 tela bloqueada, 7 transmissão, 8 mensagens, 9 máquina virtual.
    pub fn programa(&self) -> (i32, String) {
        match self {
            Tela::Ide { arquivo } if arquivo.is_empty() => (1, "Visual Studio Code".into()),
            Tela::Ide { arquivo } => (1, arquivo.clone()),
            Tela::Terminal => (2, "Prompt de Comando".into()),
            Tela::Navegador {
                dominio,
                bloqueado: false,
            } => (3, dominio.clone()),
            Tela::Navegador {
                dominio,
                bloqueado: true,
            } => (4, dominio.clone()),
            Tela::Outra { titulo } => {
                let t = titulo.to_lowercase();
                let app = if t == "terminal" {
                    2
                } else if ["whatsapp", "discord", "telegram"]
                    .iter()
                    .any(|m| t.contains(m))
                {
                    8
                } else if t.contains("virtualbox") || t.contains("vmware") {
                    9
                } else {
                    5
                };
                (app, titulo.clone())
            }
            Tela::Bloqueada => (6, "Tela bloqueada".into()),
            Tela::Transmissao => (7, "Transmissão do professor".into()),
            Tela::Desligada => (0, String::new()),
        }
    }
}

/// Um grupo de sites básicos (login, certificados…) que o navegador precisa para funcionar.
#[derive(Clone, Debug, PartialEq)]
pub struct SiteBasico {
    pub nome: String,
    pub dominios: Vec<String>,
    pub ligado: bool,
}

/// Uma aba aberta no navegador do aluno (endereço e título, nunca o conteúdo da página).
#[derive(Clone, Debug, PartialEq)]
pub struct Aba {
    pub dominio: String,
    pub titulo: String,
    /// O Atalaia mostrou a página de bloqueio no lugar do site.
    pub bloqueada: bool,
    /// A aba em primeiro plano.
    pub ativa: bool,
}

/// Título que o navegador mostraria para um domínio conhecido (simulado).
pub fn titulo_do_site(dominio: &str) -> String {
    let t = match dominio {
        "suap.ifrn.edu.br" => "SUAP · IFRN",
        "ava.ifrn.edu.br" => "AVA · Programação Orientada a Objetos",
        "docs.oracle.com" => "Java Platform SE 21 · Documentação",
        "docs.python.org" => "Documentação do Python 3",
        "developer.mozilla.org" => "MDN Web Docs",
        "chatgpt.com" => "ChatGPT",
        "claude.ai" => "Claude",
        "gemini.google.com" => "Gemini",
        "copilot.microsoft.com" => "Microsoft Copilot",
        "deepseek.com" => "DeepSeek",
        "perplexity.ai" => "Perplexity",
        outro => return outro.to_string(),
    };
    t.to_string()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Maquina {
    pub aluno: Option<usize>,
    /// Origem do nome recebida da central, visível nos detalhes.
    pub nome_origem: String,
    pub online: bool,
    pub entrou_em: Option<DateTime<Local>>,
    pub atrasado: bool,
    pub processos: Vec<Processo>,
    /// Abas abertas no navegador (vazio quando não há navegador aberto).
    pub abas: Vec<Aba>,
    pub tela: Tela,
    /// Maior severidade ainda não revisada pelo professor.
    pub pendente: Option<Severidade>,
    pub ocorrencias: u32,
    pub bloqueada: bool,
    pub recebendo_transmissao: bool,
    /// Chamado ao professor ainda não atendido.
    pub chamou_em: Option<DateTime<Local>>,
    /// Hora em que o aluno avisou que terminou.
    pub entregou_em: Option<DateTime<Local>>,
    /// Hora em que o professor cancelou a prova deste aluno.
    pub cancelada_em: Option<DateTime<Local>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaseSessao {
    Preparando,
    EmAndamento,
    Pausada,
    Encerrada,
}

impl FaseSessao {
    pub fn rotulo(self) -> &'static str {
        match self {
            FaseSessao::Preparando => "Aguardando início",
            FaseSessao::EmAndamento => "Em andamento",
            FaseSessao::Pausada => "Pausada",
            FaseSessao::Encerrada => "Encerrada",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModoTransmissao {
    TelaCheia,
    Janela,
}

/// Conferência do registro da central (cadeia de hash) para o relatório.
#[derive(Clone, Debug, PartialEq)]
pub struct Lacre {
    /// Eventos no registro da central (inclui os do próprio painel).
    pub eventos: usize,
    /// Último hash da cadeia: anotado na ata, prova depois que o registro é o mesmo.
    pub hash: String,
    /// A cadeia conferiu do primeiro ao último evento.
    pub integro: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RegraPrograma {
    pub categoria: String,
    pub nome: String,
    pub executavel: String,
    pub ativo: bool,
}
