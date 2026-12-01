# Casos de uso

Este documento descreve **quem usa o Atalaia e para quê**, na arquitetura da integração (v0.3.0):
o painel do professor (app Slint, `crates/professor`) com a central embutida (`crates/central`), o
agente em cada máquina do laboratório (`agente/`) e o app do aluno (`crates/aluno`). Os casos de
uso saíram do código, do contrato em [`protocolo.md`](protocolo.md#extensões-da-integração-v1--recursos)
e dos requisitos do edital (itens 3.2 e 3.3). Os casos centrais estão detalhados em
[`casos-de-uso-expandidos.md`](casos-de-uso-expandidos.md).

A integração está em andamento. A coluna **Situação** da lista diz o que já funciona de ponta a
ponta e o que ainda falta, com base em [`INTEGRACAO.md`](INTEGRACAO.md).

## Atores

O Atalaia tem dois subsistemas: o **painel do professor** (com a central) e o **agente** em cada
máquina, junto com o app do aluno que ele abre na sessão do estudante. Na UML, um ator é sempre algo
**fora** do sistema descrito. Por isso o agente só aparece como ator nos diagramas do painel, e o
painel só aparece como ator no diagrama do agente, os dois com o estereótipo «sistema».

| Ator | Tipo | Quem é | O que espera do sistema |
|---|---|---|---|
| **Professor** | Humano, principal | Quem aplica a avaliação prática, no computador do professor | Saber na hora quando algo fora do combinado acontece, agir sobre a máquina ou a turma e ter um registro confiável depois |
| **Estudante** | Humano, principal | Quem faz a avaliação, com conta comum na máquina do laboratório | Saber que está sendo monitorado, falar com o professor e avisar que terminou |
| **Administrador de TI** | Humano, principal | Técnico do laboratório, com conta de administrador | Instalar e remover o agente e o painel sem alterar a configuração das máquinas |
| **Coordenação** | Humano, secundário | Coordenação do curso, banca de revisão de nota ou comissão disciplinar | Conferir que o registro de uma avaliação não foi alterado depois |
| **Relógio** | Tempo | A passagem do tempo, na central e no agente | Dispara a detecção de silêncio (7 s), a ronda do vigia e o prazo máximo da sessão |
| **Agente** | «sistema», nos diagramas do painel | O serviço `AtalaiaNucleo` (ou o `AtalaiaVigia`) de cada máquina | Recebe a sessão, as regras e os comandos; entrega as ocorrências e as respostas |
| **Painel** | «sistema», no diagrama do agente | A central dentro do app do professor, na rede do laboratório | Recebe as ocorrências, inclusive as que ficaram retidas na máquina |

## Diagramas de casos de uso

Os diagramas seguem a notação da UML 2:

| Elemento | Desenho |
|---|---|
| Ator humano ou tempo | Boneco, fora da fronteira |
| Ator que é outro sistema | Retângulo com «sistema», fora da fronteira |
| Caso de uso | Elipse dentro da fronteira do subsistema, que tem o nome dele no topo |
| Associação (o ator participa do caso de uso) | Linha contínua, sem seta |
| «include» (o caso base **sempre** executa o incluído) | Tracejado com seta aberta, do caso base para o incluído |
| «extend» (a extensão **só** acontece em certa condição) | Tracejado com seta aberta, da extensão para o caso base |

Com 33 casos, um diagrama só teria linhas cruzadas. Há um diagrama por subsistema e momento de
uso, com no máximo quatro casos ligados a cada ator. Um caso pode aparecer em mais de um diagrama
(o UC04 e o UC16, por exemplo): é o mesmo caso visto de outro contexto. Os desenhos são gerados por
[`diagramas/casos_de_uso.py`](diagramas/casos_de_uso.py), que guarda a posição de cada elemento.
Para mudar um diagrama, edite o script e rode `python docs/diagramas/casos_de_uso.py`.

### 1. Preparação e manutenção da sala

![Diagrama de casos de uso: preparação e manutenção da sala](imagens/casos-de-uso-1-preparacao.svg)

- **UC02 inclui UC03.** Toda instalação do agente procura o painel na rede e confere a resposta
  assinada. Quem instala não faz esse passo à mão, por isso o UC03 não tem ator.
- Na instalação, o administrador também informa o lugar da máquina (`--laboratorio LAB3 --pc 12`).
  O professor pode mover a máquina na planta depois (UC33).

### 2. Painel do professor: condução da avaliação

![Diagrama de casos de uso: condução da avaliação](imagens/casos-de-uso-2-conducao.svg)

- **UC22 e UC04 estendem UC05.** Importar a lista da turma e mexer nas regras são opcionais na
  preparação da avaliação.
- **UC23**: a pausa congela o cronômetro e cobre a tela dos alunos, mas os detectores continuam
  ligados. Retomar empurra o prazo máximo pelo tempo que ficou pausada.
- O **Relógio** encerra a avaliação (UC17) quando o prazo máximo chega sem pausa.

### 3. Painel do professor: acompanhamento

![Diagrama de casos de uso: acompanhamento](imagens/casos-de-uso-3-acompanhamento.svg)

- **UC11, UC28 e UC12 estendem UC10.** São ações nos detalhes de uma máquina, só quando o
  professor pede. A central só manda o comando se o agente anunciou o recurso no `ola`.
- **UC27 estende UC12**: o professor encerra um programa a partir da lista de programas abertos.

### 4. Painel do professor: comunicação e conexão

![Diagrama de casos de uso: comunicação e conexão](imagens/casos-de-uso-4-comunicacao.svg)

- Mensagem (UC25), bloqueio de telas (UC26) e chamado atendido (UC30) vão para uma máquina, para
  as selecionadas ou para todas, sem esperar resposta.
- O **Relógio** dispara o UC15: 7 s sem sinal deixam a máquina como desconectada.

### 5. Agente e app do aluno na máquina do estudante

![Diagrama de casos de uso: agente e app do aluno](imagens/casos-de-uso-5-agente.svg)

- O **Estudante** participa do UC07 porque é o que ele faz na máquina que gera a ocorrência.
- **UC08 e UC32 estendem UC07.** O encerramento do programa só acontece com o "Bloqueio ativo"; a
  aba só é fechada com a regra `fechar_abas`, e a página de bloqueio só abre com `pagina_bloqueio`.
- O **Relógio** dispara o UC14: a ronda do núcleo e a do vigia percebem parada, congelamento,
  suspensão e relógio alterado.

### 6. Relatório e conferência do registro

![Diagrama de casos de uso: relatório e conferência](imagens/casos-de-uso-6-registro.svg)

## Lista dos casos de uso

Situação: **pronto** funciona de ponta a ponta; **falta a tela** quer dizer que a central já faz e o
painel ainda não oferece; **falta o agente** e **falta o app do aluno** apontam o lado que ainda
não implementou o contrato.

| # | Caso de uso | Ator principal | Resumo | Onde está | Situação |
|---|---|---|---|---|---|
| UC01 | Instalar o painel do professor | Administrador | Instala o app do professor, que liga a central ao abrir | `crates/professor`, `instalacao/` | Pronto; instalador gráfico em andamento |
| UC02 | Parear e instalar o agente | Administrador | Copia o código `ATL1-...` do painel e instala os dois serviços, com o lugar da máquina | `agente/src/win/servico.rs` (`instalar`), `agente/src/estado.rs` | Pronto |
| UC03 | Descobrir o painel na rede | — (incluído no UC02) | Broadcast UDP e resposta assinada | `agente/src/canal.rs`, `crates/central/src/farol.rs` | Pronto |
| UC04 | Ajustar as regras | Professor | Sites permitidos, programas bloqueados e detecções; durante a avaliação valem na hora | `Central::atualizar_politica`, `AoVivo::sincronizar_regras` | Pronto; chaves `fechar_abas`, `pagina_bloqueio` e `detectar_*` faltam no agente |
| UC05 | Iniciar a avaliação | Professor | Turma, laboratório, lugares, duração e regras; os agentes ligam os detectores | `Central::iniciar_sessao`, `Nucleo::aplicar_sessao` | Pronto |
| UC06 | Ser avisado e identificar-se | Estudante | Aviso de monitoramento e "Você é Fulano?"; a matrícula vem do login do Windows | `crates/aluno`, `agente/src/nucleo.rs`, `crates/central/src/conexao.rs` | Matrícula e resposta `aluno` prontas; falta o app do aluno no canal |
| UC07 | Detectar ocorrência | Estudante | Programa, site, extensão de IA, janela, IA local, dispositivo, rede, VM, troca de usuário | `agente/src/win/monitor.rs`, `detectores/` | Pronto |
| UC08 | Encerrar programa não autorizado | — (estende o UC07) | Com "Bloqueio ativo", encerra o programa e registra `processo_encerrado` | `agente/src/win/processo.rs` | Pronto (Windows) |
| UC09 | Acompanhar a sala em tempo real | Professor | Planta com cada máquina normal, em alerta ou desconectada | `Central::novidades`, `AoVivo::recolher` | Pronto |
| UC10 | Inspecionar uma máquina | Professor | Linha do tempo da máquina e "marcar como visto" | `Central::marcar_vistos` | Pronto |
| UC11 | Capturar a tela | Professor (estende o UC10) | Captura sob demanda, só durante a avaliação | `Central::capturar_tela` | Falta o agente; a imagem ainda não aparece nos detalhes |
| UC12 | Listar programas abertos | Professor (estende o UC10) | Programas do usuário da máquina | `Central::listar_processos` | Pronto |
| UC13 | Identificar estudante ou renomear máquina | Professor | Associa matrícula e nome, ou dá um apelido | `Central::identificar`, `Central::apelidar` | Falta a tela |
| UC14 | Detectar interrupção do agente | Relógio | Parada, congelamento, suspensão, relógio alterado ou retomada viram alerta | `agente/src/nucleo.rs`, `agente/src/win/servico.rs` | Pronto |
| UC15 | Detectar máquina desconectada | Relógio | 7 s sem sinal ou conexão caída | `vigiar` em `crates/central/src/central.rs` | Pronto |
| UC16 | Entregar ocorrências retidas | Agente (no painel) ou Painel (no agente) | Eventos ficam em disco até a confirmação e chegam com a hora original | `agente/src/fila.rs`, `Nucleo::receber_eventos` | Pronto |
| UC17 | Encerrar a avaliação | Professor ou Relógio | Grava o fim e avisa os agentes, que desligam os detectores | `Central::encerrar_sessao` | Pronto; o lacre (hash final guardado no encerramento) ainda não foi portado do painel Python |
| UC18 | Gerar relatório | Professor | PDF ou CSV por aluno ou por máquina | `crates/core/src/relatorio.rs`, `exportar.rs` | Pronto; falta o hash final no relatório |
| UC19 | Conferir a integridade do registro | Professor, Coordenação | Refaz a cadeia de hash da sessão | `Central::verificar_integridade`, `crates/central/src/cadeia.rs` | Falta a tela |
| UC20 | Remover máquina da sala | Professor | Tira da sala uma máquina que não existe mais | `Central::esquecer` | Falta a tela |
| UC21 | Desinstalar o agente | Administrador | Remove os dois serviços e as pastas do Atalaia | `agente/src/win/servico.rs` (`desinstalar`) | Pronto |
| UC22 | Importar a lista da turma | Professor (estende o UC05) | Turma do SUAP (simulado) ou lista em CSV/JSON | `crates/core/src/importar.rs`, `NovaSessao::lista` | Pronto |
| UC23 | Pausar e retomar a avaliação | Professor | Congela o cronômetro e cobre as telas; os detectores seguem ligados | `Central::pausar`, `Central::retomar` | Falta o agente (`sessao.pausada`) |
| UC24 | Dar mais tempo | Professor | Aumenta a duração e o prazo máximo | `Central::mais_tempo` | Pronto (o agente já aceita o `limite` novo) |
| UC25 | Enviar mensagem aos alunos | Professor | Mensagem para uma máquina, as selecionadas ou todas | `Central::enviar_mensagem` | Falta o agente e o app do aluno |
| UC26 | Bloquear as telas | Professor | Cobre ou libera a tela dos alunos | `Central::bloquear_telas` | Falta o agente e o app do aluno |
| UC27 | Encerrar programa a pedido | Professor (estende o UC12) | Encerra um programa da lista de abertos | `Central::encerrar_processo` | Falta o agente |
| UC28 | Ver e fechar abas do navegador | Professor (estende o UC10) | Lista as abas dos navegadores e fecha uma | `Central::abas`, `Central::fechar_aba` | Falta o agente; fechar aba ainda não está na tela |
| UC29 | Chamar o professor | Estudante | "Chamar professor" no app do aluno vira o evento `chamado` | `crates/aluno`, contrato do canal | Falta o app do aluno no canal e o agente |
| UC30 | Atender chamado | Professor | Tira o "Chamando" do app do aluno | `Central::chamado_atendido` | Falta o agente e o app do aluno |
| UC31 | Avisar que terminou | Estudante | "Terminei" vira o evento `entrega` | `crates/aluno`, contrato do canal | Falta o app do aluno no canal e o agente |
| UC32 | Fechar aba de site bloqueado | — (estende o UC07) | Fecha a aba por UI Automation e abre a página de bloqueio | biblioteca `agente/sessao` (prevista) | Falta o agente |
| UC33 | Mover máquina na planta | Professor | Troca o lugar da máquina; vale mais que o lugar da instalação | `Central::mover` | Falta a tela |

## Rastreabilidade com o edital

Cada requisito do edital aponta para os casos de uso que o atendem e para os testes que comprovam o
comportamento. Os testes da central rodam com `cargo test -p atalaia-central`; os do agente, com
`cargo test --manifest-path agente/Cargo.toml`; os de integração com o agente de verdade, em
`crates/central/tests/agente_real.rs` e `tests/test_agente_rust.py`.

| Requisito do edital | Casos de uso | Testes que cobrem |
|---|---|---|
| 3.2 a) Processos com lista de bloqueio | UC04, UC07 | `avaliacao_completa_com_o_agente_de_verdade`, `test_avaliacao_completa_com_programa_bloqueado` |
| 3.2 b) Acesso à internet e a domínios de IA | UC04, UC07, UC32 | Testes de `agente/src/politica.rs`; banca no Windows (`bench/banca/`) |
| 3.2 c) Agente encerrado, travado ou sem resposta | UC14, UC15 | `test_agente_morto_a_forca_volta_e_conta_quanto_tempo_ficou_fora`, `test_prazo_maximo_encerra_sozinho_mesmo_sem_painel` |
| 3.2 d) Painel em tempo real com três situações | UC09, UC10 | `agente_de_verdade_na_sala_do_painel` (`crates/professor/src/ao_vivo.rs`) |
| 3.2 e) Registro que o estudante não apaga | UC16, UC17, UC19 | `registro_so_de_acrescentar_e_cadeia_confere`, `acusa_a_linha_mexida` |
| 3.2 f) Relatório por estudante ou máquina | UC18 | Testes de `crates/core/src/exportar.rs` (CSV e PDF) |
| 3.2 g) Rede local, sem serviço externo | UC03, UC09 | `responde_so_a_pergunta_certa` (farol), `codigo_de_outro_laboratorio_e_recusado` |
| 3.2 h) Instalação documentada | UC01, UC02, UC21 | [`instalacao.md`](instalacao.md); testes do lugar da máquina em `agente/src/estado.rs` |
| 3.3 a) Extensões de IA em IDEs | UC07 | Testes de `agente/src/detectores/extensoes.rs` |
| 3.3 b) Captura de tela sob demanda | UC11 | Contrato definido; falta o agente |
| 3.3 c) Bloqueio ativo | UC08, UC27, UC32 | Banca no Windows |
| 3.3 d) USB, máquina virtual, troca de usuário | UC07 | Banca no Windows |
| 3.3 e) Windows e Linux | UC02 | Agente compilado para os dois; banca no `windows-latest` |
| 3.3 f) Máquina associada à matrícula | UC06, UC13, UC22 | `avaliacao_completa_com_o_agente_de_verdade` (identificação pelo login) |
| 3.3 g) Modo de sessão | UC05, UC17, UC23 | `test_fora_de_sessao_nada_e_observado`, `test_prazo_maximo_encerra_sozinho_mesmo_sem_painel` |

## O que fica fora

Para deixar claro o limite do sistema, estes pedidos **não** são casos de uso do Atalaia:

- bloquear a internet por firewall, DNS, proxy ou arquivo `hosts` (item 11.1 d). O agente fecha a
  aba do site proibido e, durante a avaliação, grava a lista de sites como política dos navegadores
  (desfeita no fim; decisão 26 em [`decisoes.md`](decisoes.md));
- transmitir a tela do professor e detectar texto colado (saíram na integração);
- gravar a tela continuamente, a webcam ou o áudio;
- ler o que o estudante digita, o conteúdo das páginas ou dos arquivos;
- funcionar fora do laboratório ou fora do horário da avaliação;
- dar nota ou concluir que houve fraude. O Atalaia mostra **indícios**, e quem decide é o professor.
