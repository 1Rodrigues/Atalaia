//! Parte do agente que roda na sessão do estudante (crate `atalaia-sessao`).
//!
//! O app do aluno (`crates/aluno`, Slint) só mostra a tela: tudo o que é Windows e tudo o que
//! fala com o núcleo do agente fica aqui. O app chama [`conectar`] uma vez, recolhe o que mostrar
//! com [`Sessao::proxima`] e manda o que o aluno fez com [`Sessao::enviar`].
//!
//! Por baixo, esta biblioteca:
//! - conversa com o núcleo pelo canal nomeado (JSON por linha, formato em [`mensagens`]);
//! - em segundo plano, responde aos comandos que precisam da sessão do aluno (captura, abas,
//!   fechar aba), manda a janela em foco e compara os títulos com a lista de palavras — o que o
//!   auxiliar Win32 (`agente/src/win/auxiliar.rs`) faz hoje.
//!
//! O formato do contrato está em [`mensagens`]; os tipos públicos são definidos neste módulo.
//!
//! Divisão: a API, as mensagens e o modo simulado são do Kellyson; o lado Windows
//! (`windows.rs`) é do Rodrigues; o lado Linux (`linux.rs`, Ubuntu com X11) segue o mesmo contrato.

#[cfg_attr(not(windows), allow(dead_code))]
mod comum;
#[cfg(target_os = "linux")]
mod linux;
pub mod mensagens;
mod simulada;
mod captura;
#[cfg(windows)]
mod windows;

use std::sync::mpsc::{Receiver, Sender};

/// O que o app do aluno mostra. Vem do núcleo do agente.
#[derive(Clone, Debug, PartialEq)]
pub enum ParaTela {
    /// Avaliação em andamento, pausada ou encerrada. `estado`: `iniciada`, `pausada` ou
    /// `encerrada`. Horas em segundos desde 1970; `limite` é o prazo máximo. `permitidos`: os sites
    /// que o professor liberou, que o aluno vê na pílula e na página de bloqueio.
    Sessao {
        estado: String,
        disciplina: String,
        turma: String,
        professor: String,
        inicio: f64,
        limite: Option<f64>,
        permitidos: Vec<String>,
    },
    /// Quem a central acha que está na máquina (login do Windows conferido com a lista da turma).
    /// `nome` vazio: matrícula fora da lista.
    Aluno {
        matricula: String,
        nome: String,
    },
    /// A central recusou a identificação (a matrícula está em uso em outra máquina, já entregou,
    /// a prova foi para outra máquina, o professor não autorizou a volta). O app mostra o motivo
    /// e pede a matrícula de novo.
    AlunoRecusado {
        motivo: String,
    },
    /// A prova deste aluno já tinha começado (aqui, antes de reiniciar ou sair da conta, ou em
    /// outra máquina): ela só continua se o professor autorizar. O app mostra a espera e o motivo.
    AlunoAguardando {
        motivo: String,
    },
    /// Identidade e aviso já confirmados nesta avaliação, após reabrir o app.
    Monitorado,
    Mensagem {
        texto: String,
        de: String,
    },
    /// Cobre a tela (ou libera). Também usado na pausa.
    BloquearTela {
        bloquear: bool,
        texto: String,
    },
    ChamadoAtendido,
    /// Autorização pontual; nunca substituída pela ciência geral do monitoramento.
    PedirCaptura { id: String, imagem: std::sync::Arc<Vec<u8>> },
    CancelarCaptura { id: String },
    /// O agente fechou a aba de um site fora da lista: a pílula fica âmbar.
    SiteBloqueado {
        dominio: String,
    },
    /// O núcleo mandou o app fechar (fim da avaliação nesta máquina, desinstalação).
    Encerrar,
}

/// O que o aluno fez no app. Vai para o núcleo, que transforma em evento.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DoAluno {
    /// Leu o aviso de monitoramento ("Estou ciente").
    Ciente,
    AutorizarCaptura { id: String, permitir: bool },
    Chamar,
    CancelarChamado,
    /// "Terminei": o aluno avisa que acabou a avaliação.
    Terminei,
    /// "Não sou eu": a máquina está com o nome de outra pessoa.
    NaoSouEu,
    /// Matrícula digitada pelo aluno, quando a conta do Windows não é a dele (conta genérica do
    /// laboratório). A central confere com a lista e responde com `aluno`.
    Identificar {
        matricula: String,
    },
    /// Nome informado pelo aluno quando não consta na lista da turma.
    InformarNome {
        nome: String,
    },
}

/// Ligação do app com o núcleo do agente.
pub struct Sessao {
    para_tela: Receiver<ParaTela>,
    do_aluno: Sender<DoAluno>,
}

impl Sessao {
    pub(crate) fn nova(para_tela: Receiver<ParaTela>, do_aluno: Sender<DoAluno>) -> Sessao {
        Sessao {
            para_tela,
            do_aluno,
        }
    }

    /// Próxima novidade para a tela, sem bloquear. O app chama a cada tique.
    pub fn proxima(&self) -> Option<ParaTela> {
        self.para_tela.try_recv().ok()
    }

    pub fn enviar(&self, acao: DoAluno) {
        let _ = self.do_aluno.send(acao);
    }
}

/// Abre o canal com o núcleo e liga as tarefas de fundo.
///
/// Com `ATALAIA_SESSAO_SIMULADA=1`, devolve uma sessão de exemplo que solta uma sequência de
/// novidades (para desenvolver a tela no Linux). Fora do Windows, sem a variável, é erro.
pub fn conectar() -> Result<Sessao, String> {
    if std::env::var("ATALAIA_SESSAO_SIMULADA").is_ok_and(|v| v == "1") {
        return Ok(simulada::conectar());
    }
    #[cfg(windows)]
    {
        windows::conectar()
    }
    #[cfg(target_os = "linux")]
    {
        linux::conectar()
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        Err(
            "o canal com o agente só existe no Windows e no Linux (use ATALAIA_SESSAO_SIMULADA=1)"
                .into(),
        )
    }
}

/// Mantém a janela do app na área de trabalho virtual atual.
#[cfg(windows)]
pub use windows::seguir_area_virtual;

/// Mantém a janela do app (X11) em todas as áreas de trabalho e a pílula fora da barra de tarefas.
#[cfg(target_os = "linux")]
pub use linux::fixar_janela;

/// Encerra o processo na hora, sem a rodada de finalização das bibliotecas carregadas.
///
/// Na saída normal o Windows chama a finalização de cada DLL com as outras threads já mortas; a
/// da UI Automation espera uma delas e o processo fica preso, segurando o executável (o núcleo não
/// consegue abrir outro app nem a atualização consegue trocar o arquivo). Aqui não há nada a
/// gravar na saída: o estado está no núcleo.
pub fn encerrar() -> ! {
    #[cfg(windows)]
    unsafe {
        use ::windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
        let _ = TerminateProcess(GetCurrentProcess(), 0);
    }
    std::process::exit(0)
}
