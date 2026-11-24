//! Lado Windows da sessão do aluno. **A fazer (Rodrigues)** — ver `docs/INTEGRACAO.md`, item 4.
//!
//! `conectar()` precisa:
//! 1. abrir o canal nomeado com o núcleo (o mesmo do auxiliar atual, `agente/src/win/auxiliar.rs`;
//!    o núcleo confere o executável do outro lado) e mandar/receber JSON por linha com as funções
//!    de `crate::mensagens`;
//! 2. numa thread, ler as linhas do núcleo: as que viram `ParaTela` vão para a fila da tela; as de
//!    comando (`captura`, `abas`, `fechar_aba`, palavras da lista de títulos) são atendidas aqui e
//!    respondidas ao núcleo, sem passar pelo app;
//! 3. numa thread, mandar ao núcleo o que chegar em `DoAluno` (`para_json`);
//! 4. em segundo plano: janela em foco (`programa`, `titulo`) quando mudar, comparação dos títulos
//!    com as palavras da lista, captura em JPEG (largura máxima pedida), abas por UI Automation
//!    (Chrome, Edge, Firefox; domínio só da aba ativa) e fechar aba por título, abrindo
//!    `bloqueado.html` no lugar quando `pagina_bloqueio` estiver ligada.
//!
//! Os formatos das linhas de comando entre núcleo e esta biblioteca são internos ao agente:
//! podem ser os que o auxiliar já usa.

use crate::Sessao;

pub fn conectar() -> Result<Sessao, String> {
    Err("canal com o núcleo ainda não implementado nesta versão do agente".into())
}
