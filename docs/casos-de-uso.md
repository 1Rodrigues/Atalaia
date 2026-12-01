# Casos de uso

Modelo funcional do Atalaia: quem participa de cada ação e como os fluxos se relacionam. Os diagramas descrevem o escopo do sistema; as plataformas, limitações e evidências de implementação estão no [README](../README.md#requisitos-e-limites-da-versão).

## Atores

| Ator | Papel |
|---|---|
| Professor | Prepara e conduz avaliações, acompanha ocorrências e exporta relatórios. |
| Estudante | Identifica-se, toma ciência do monitoramento, solicita ajuda e informa a entrega. |
| Administrador de TI | Instala, configura e remove a solução no laboratório. |
| Coordenação | Consulta os registros disponibilizados pelo professor. |
| Relógio | Representa os prazos da avaliação e os intervalos de detecção de silêncio. |
| Agente / Painel | Sistemas externos à fronteira do subsistema representado em cada desenho. |

## Diagramas

Os SVGs usam elipses para casos de uso, atores fora da fronteira e relações UML `include` (comportamento incluído) e `extend` (comportamento condicional). O [gerador em Python](diagramas/casos_de_uso.py) usa apenas a biblioteca padrão: `python3 docs/diagramas/casos_de_uso.py`.

### Preparação e manutenção

![Casos de uso: preparação e manutenção](imagens/casos-de-uso-1-preparacao.svg)

A instalação usa o Setup no Windows, pacotes `.deb` no Ubuntu e a chave do laboratório. O administrador instala primeiro a mesa e depois cada PC do aluno, conforme o [guia de instalação](instalacao.md).

### Condução da avaliação

![Casos de uso: condução](imagens/casos-de-uso-2-conducao.svg)

O professor escolhe ou cria a turma, revisa as regras e inicia a avaliação. SUAP é opcional. Pausar e retomar alteram o estado da sessão; a pausa não desliga os detectores.

### Acompanhamento das máquinas

![Casos de uso: acompanhamento](imagens/casos-de-uso-3-acompanhamento.svg)

A captura é da tela do **aluno**, solicitada pelo professor durante a avaliação. A imagem inicial fica em memória e é mostrada ao aluno, que autoriza ou recusa o envio daquela mesma imagem. Os comandos dependem dos recursos anunciados pelo agente. A transmissão da tela do professor não faz parte desses casos.

### Comunicação e conexão

![Casos de uso: comunicação e conexão](imagens/casos-de-uso-4-comunicacao.svg)

Mensagens, chamados e bloqueio de tela complementam o acompanhamento. A central reconhece a falta de sinal; o agente conserva eventos em uma fila limitada para reenvio.

### Agente e app do aluno

![Casos de uso: agente e app do aluno](imagens/casos-de-uso-5-agente.svg)

O app recebe a sessão pelo canal local do agente. Identificação, ciência, chamados e entrega fazem parte desse fluxo. Encerramento de programas e fechamento de abas dependem das regras de bloqueio.

### Relatório e integridade

![Casos de uso: relatório e integridade](imagens/casos-de-uso-6-registro.svg)

PDF e CSV incluem identificação e histórico da avaliação. O professor pode exportar todos ou selecionar um aluno/máquina; o relatório de uma avaliação anterior respeita a seleção e os filtros da tela. A cadeia de hash permite conferir alterações nos registros; não substitui permissões de acesso ao banco.

## Catálogo

Os identificadores são mantidos para relacionar os desenhos aos fluxos. A presença de um caso no modelo não representa certificação de teste em todas as plataformas.

| ID | Caso de uso | Ator principal |
|---|---|---|
| UC01 | Instalar o painel do professor | Administrador |
| UC02 | Parear e instalar o agente | Administrador |
| UC03 | Descobrir o painel na rede | — (incluído no UC02) |
| UC04 | Ajustar as regras | Professor |
| UC05 | Iniciar a avaliação | Professor |
| UC06 | Ser avisado e identificar-se | Estudante |
| UC07 | Detectar ocorrência | Estudante |
| UC08 | Encerrar programa não autorizado | — (estende o UC07) |
| UC09 | Acompanhar a sala em tempo real | Professor |
| UC10 | Inspecionar uma máquina | Professor |
| UC11 | Capturar a tela | Professor (estende o UC10) |
| UC12 | Listar programas abertos | Professor (estende o UC10) |
| UC13 | Identificar estudante ou renomear máquina | Professor |
| UC14 | Detectar interrupção do agente | Relógio |
| UC15 | Detectar máquina desconectada | Relógio |
| UC16 | Entregar ocorrências retidas | Agente (no painel) ou Painel (no agente) |
| UC17 | Encerrar a avaliação | Professor ou Relógio |
| UC18 | Gerar relatório | Professor |
| UC19 | Conferir a integridade do registro | Professor, Coordenação |
| UC20 | Remover máquina da sala | Professor |
| UC21 | Desinstalar o agente | Administrador |
| UC22 | Importar a lista da turma | Professor (estende o UC05) |
| UC23 | Pausar e retomar a avaliação | Professor |
| UC24 | Dar mais tempo | Professor |
| UC25 | Enviar mensagem aos alunos | Professor |
| UC26 | Bloquear as telas | Professor |
| UC27 | Encerrar programa a pedido | Professor (estende o UC12) |
| UC28 | Ver e fechar abas do navegador | Professor (estende o UC10) |
| UC29 | Chamar o professor | Estudante |
| UC30 | Atender chamado | Professor |
| UC31 | Avisar que terminou | Estudante |
| UC32 | Fechar aba de site bloqueado | — (estende o UC07) |
| UC33 | Mover máquina na planta | Professor |

## Fluxos principais

### Preparar e iniciar · UC01–06, UC22

1. Administrador instala a mesa, gera a chave e instala os PCs de alunos com laboratório e cadeira.
2. Professor entra com SUAP ou usa a entrada manual; escolhe ou cria a turma.
3. Professor revisa Liberados, Proibidos e as opções de monitoramento; abre o painel e inicia a avaliação.
4. O agente abre o app na sessão do aluno. O aluno informa ou confirma sua identificação e toma ciência.
5. A central associa a participação à máquina. Matrícula em uso é recusada; retorno que depende de autorização é apresentado ao professor.

### Detectar, registrar e agir · UC07–12, UC14–16

1. Uma ação do aluno corresponde a uma regra de detecção habilitada.
2. O agente produz a ocorrência e a coloca na fila local.
3. A central recebe, registra e confirma o evento; o painel atualiza a máquina e sua atividade.
4. O professor consulta os detalhes, marca a ocorrência como vista ou solicita uma ação disponível.
5. Se a conexão cair, a central sinaliza a desconexão. Na reconexão, o agente reenvia eventos retidos; eventos fora dos limites de aceitação da sessão podem ser descartados.

### Encerrar e consultar · UC17–19, UC31

1. O aluno pode informar que terminou; essa ação encerra sua participação.
2. O professor encerra a avaliação. A central grava o encerramento e informa aos agentes.
3. O professor consulta o histórico e exporta PDF ou CSV em **Avaliação → Relatório…**.
4. O relatório identifica alunos e máquinas e reúne as ocorrências. Os limites de acesso, integridade e retenção estão em [Privacidade](../README.md#privacidade).

## Relação com o edital

| Requisito | Casos relacionados |
|---|---|
| 3.2(a–b) · Processos e rede | UC04, UC07, UC08, UC32 |
| 3.2(c) · Interrupção | UC14, UC15, UC16 |
| 3.2(d–f) · Painel, registro e relatório | UC09, UC10, UC17, UC18, UC19 |
| 3.2(g–h) · LAN e instalação | UC01, UC02, UC03, UC21 |
| 3.3(a) · Plugins | UC07 |
| 3.3(b) · Captura | UC11 |
| 3.3(c) · Bloqueio ativo | UC08, UC27, UC32 |
| 3.3(d) · USB, VM e usuário | UC07 |
| 3.3(e) · Windows e Linux | UC01, UC02; suporte Linux parcial |
| 3.3(f) · Matrícula | UC06, UC13, UC22 |
| 3.3(g) · Sessão | UC05, UC17, UC23 |

Veja também os [diagramas de sequência e estados](diagramas-de-sequencia.md).
