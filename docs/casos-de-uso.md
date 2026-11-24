# Casos de uso

Este documento descreve **quem usa o Atalaia e para quê**. Os casos de uso saíram do código
atual (`atalaia/painel` e `agente/`) e dos requisitos do edital (itens 3.2 e 3.3). As versões
detalhadas dos casos principais, com fluxo principal, alternativos e exceções, estão em
[`casos-de-uso-expandidos.md`](casos-de-uso-expandidos.md).

## Atores

O Atalaia tem dois subsistemas: o **painel do professor** e o **agente** em cada máquina do
laboratório. Na UML, um ator é sempre algo **fora** do sistema que está sendo descrito. Por isso o
agente só aparece como ator no diagrama do painel, e o painel só aparece como ator no diagrama do
agente, os dois com o estereótipo «sistema».

| Ator | Tipo | Quem é | O que espera do sistema |
|---|---|---|---|
| **Professor** | Humano, principal | Quem aplica a avaliação prática, no computador do professor | Saber na hora quando algo fora do combinado acontece numa máquina e ter um registro confiável depois |
| **Estudante** | Humano, principal | Quem faz a avaliação, com conta comum na máquina do laboratório | Saber que está sendo monitorado, o que é coletado e quando o monitoramento termina |
| **Administrador de TI** | Humano, principal | Técnico do laboratório, com conta de administrador | Instalar e remover o agente e o painel sem alterar a configuração das máquinas |
| **Coordenação** | Humano, secundário | Coordenação do curso, banca de revisão de nota ou comissão disciplinar | Conferir que o registro de uma avaliação não foi alterado depois |
| **Relógio** | Tempo | A passagem do tempo, no painel e no agente | Dispara a detecção de silêncio (7 s), a ronda do vigia e o prazo máximo da sessão |
| **Agente** | «sistema», só no diagrama do painel | O serviço `AtalaiaNucleo` (ou o `AtalaiaVigia`) de cada máquina | Recebe as regras e os comandos e entrega as ocorrências |
| **Painel** | «sistema», só no diagrama do agente | O painel do professor, na rede do laboratório | Recebe as ocorrências que ficaram retidas na máquina |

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

Um diagrama só com todos os 22 casos teria linhas cruzadas. Por isso há um diagrama por
subsistema e momento de uso. Um caso de uso pode aparecer em mais de um diagrama (o UC04, por
exemplo): é o mesmo caso visto de outro contexto. Os desenhos são gerados por
[`diagramas/casos_de_uso.py`](diagramas/casos_de_uso.py), que guarda a posição de cada elemento;
para mudar um diagrama, edite o script e rode `python docs/diagramas/casos_de_uso.py`.

### 1. Preparação e manutenção da sala

![Diagrama de casos de uso: preparação e manutenção da sala](imagens/casos-de-uso-1-preparacao.svg)

- **UC02 inclui UC03.** Toda instalação do agente procura o painel na rede e confere a resposta
  assinada. Quem instala não faz esse passo à mão: por isso o UC03 não tem ator.
- O Professor ajusta as regras (UC04) antes da avaliação e tira da sala as máquinas que não
  existem mais (UC20).

### 2. Painel do professor durante a avaliação

![Diagrama de casos de uso: painel do professor durante a avaliação](imagens/casos-de-uso-2-avaliacao.svg)

- **UC22 e UC04 estendem UC05.** Importar a lista da turma e mexer nas listas de bloqueio são
  opcionais ao iniciar. O ponto de extensão é a janela "Iniciar avaliação".
- **UC11 e UC12 estendem UC10.** Só acontecem quando o professor pede, na janela da máquina. A
  captura ainda depende da regra `permitir_captura` e de o agente oferecer o recurso.
- O **Agente** participa dos casos em que o painel depende dele: responder aos comandos (UC11,
  UC12) e entregar as ocorrências (UC16).
- O **Relógio** dispara o UC15: 7 s sem sinal deixam a máquina como desconectada.

### 3. Agente na máquina do estudante

![Diagrama de casos de uso: agente na máquina do estudante](imagens/casos-de-uso-3-agente.svg)

- O **Estudante** participa do UC06 (vê o aviso e é identificado pelo login) e do UC07: é o que
  ele faz na máquina que gera a ocorrência.
- **UC08 estende UC07.** O encerramento só acontece com o "Bloqueio ativo" ligado, para programa
  da lista aberto durante a avaliação.
- O **Relógio** dispara o UC14: a ronda do núcleo e a do vigia percebem parada, congelamento,
  suspensão e relógio alterado.
- O **Painel** recebe as ocorrências que ficaram na fila em disco (UC16).

### 4. Encerramento e registro

![Diagrama de casos de uso: encerramento e registro](imagens/casos-de-uso-4-registro.svg)

- O **Relógio** também encerra a avaliação (UC17) quando o prazo máximo chega.
- A **Coordenação** só confere o registro (UC19), comparando o hash final com o lacre anotado
  na ata.

## Lista dos casos de uso

| # | Caso de uso | Ator principal | Resumo | Onde está no código |
|---|---|---|---|---|
| UC01 | Instalar o painel | Administrador | Instala o painel no computador do professor e libera 8443/TCP e 48555/UDP no firewall | `instalacao/*/instalar-painel.*` |
| UC02 | Parear e instalar o agente | Administrador | Copia o código `ATL1-...` do painel e instala os dois serviços em cada máquina | `agente/src/win/servico.rs` (`instalar`), `agente/src/estado.rs` (`configurar`) |
| UC03 | Descobrir o painel na rede | — (incluído no UC02) | Pergunta por broadcast UDP onde está o painel e confere a resposta assinada | `agente/src/canal.rs` (`descobrir_painel`), `atalaia/painel/farol.py` |
| UC04 | Ajustar as regras | Professor | Edita programas, sites, extensões e palavras de título. Durante a avaliação, vale na hora | `Central.atualizar_politica`, `app.js` (`janelaRegras`) |
| UC05 | Iniciar a avaliação | Professor | Define nome, turma, duração e regras; os agentes ligam os detectores | `Central.iniciar_sessao`, `Nucleo::aplicar_sessao` |
| UC06 | Ser avisado e identificar-se | Estudante | Vê o aviso e a faixa de monitoramento; a matrícula chega ao painel | `agente/src/win/auxiliar.rs`, `Central._conferir_matricula` |
| UC07 | Detectar ocorrência | Estudante | Programa, site, extensão de IA, janela, IA local, dispositivo, rede, VM, troca de usuário | `agente/src/win/monitor.rs`, `detectores/`, `win/dispositivos.rs`, `win/ia_local.rs` |
| UC08 | Encerrar programa não autorizado | — (estende o UC07) | Com "Bloqueio ativo", encerra o programa da lista e registra `processo_encerrado` | `agente/src/win/processo.rs` (`encerrar`) |
| UC09 | Acompanhar a sala em tempo real | Professor | Vê cada máquina como normal, alerta ou desconectada, com balão e som a cada alerta | `Central.difundir`, `app.js` (`desenharSala`) |
| UC10 | Inspecionar uma máquina | Professor | Abre o histórico da máquina e marca os alertas como vistos | `Central.marcar_vistos`, `app.js` (`desenharJanelaMaquina`) |
| UC11 | Capturar a tela | Professor (estende o UC10) | Pede uma captura de uma máquina, só durante a avaliação | `Central.capturar_tela` |
| UC12 | Listar programas abertos | Professor (estende o UC10) | Pede a lista de programas do usuário de uma máquina | `Central.listar_processos` |
| UC13 | Identificar estudante ou renomear máquina | Professor | Associa matrícula e nome à máquina, ou dá um apelido ("Bancada 3") | `Central.identificar`, `Banco.apelidar` |
| UC14 | Detectar interrupção do agente | Relógio | Parada, congelamento, suspensão, relógio alterado ou retomada viram alerta | `agente/src/nucleo.rs` (`ronda`, `conferir_retomada`), `win/servico.rs` |
| UC15 | Detectar máquina desconectada | Relógio | 7 s sem sinal, ou conexão caída, deixam a máquina como desconectada | `Central._ronda`, `Central._marcar_desconectada` |
| UC16 | Entregar ocorrências retidas | Agente (no painel) ou Painel (no agente) | Eventos ficam em disco até o painel confirmar; voltam com a hora original | `agente/src/fila.rs`, `Central._gravar_lote` |
| UC17 | Encerrar a avaliação e lacrar o registro | Professor ou Relógio | Grava o fim, calcula o lacre (hash final + total) e avisa os agentes | `Central.encerrar_sessao`, `Banco.lacre` |
| UC18 | Gerar relatório | Professor | PDF ou CSV da sessão inteira ou de uma máquina | `atalaia/painel/relatorio.py` |
| UC19 | Conferir a integridade do registro | Professor, Coordenação | Refaz a cadeia de hash e compara com o lacre | `Banco.verificar_integridade`, `atalaia/comum/cadeia.py` |
| UC20 | Remover máquina da sala | Professor | Tira da sala uma máquina desconectada | `Central.esquecer` |
| UC21 | Desinstalar o agente | Administrador | Remove os dois serviços e as pastas do Atalaia | `agente/src/win/servico.rs` (`desinstalar`) |
| UC22 | Importar a lista da turma | Professor (estende o UC05) | Cola ou importa o CSV do SUAP (`matrícula;nome`) | `servidor.ler_lista_turma` |

## Rastreabilidade com o edital

Cada requisito do edital aponta para os casos de uso que o atendem e para os testes que
comprovam o comportamento. Os testes ficam em `tests/` e rodam com `python -m pytest -q`.

| Requisito do edital | Casos de uso | Testes que cobrem |
|---|---|---|
| 3.2 a) Processos com lista de bloqueio | UC04, UC07 | `test_programas_bloqueados_sao_reconhecidos`, `test_programas_comuns_nao_geram_falso_alarme`, `test_avaliacao_completa_com_programa_bloqueado` |
| 3.2 b) Acesso à internet e a domínios de IA | UC04, UC07 | `test_dominios`, `test_detector_de_rede_classifica_e_nao_repete`, `test_lista_de_sites_permitidos_chega_ao_agente_e_muda_na_hora` |
| 3.2 c) Agente encerrado, travado ou sem resposta | UC14, UC15 | `test_agente_morto_a_forca_volta_e_conta_quanto_tempo_ficou_fora`, `test_agente_encerrado_vira_desconectada_com_alerta`, `test_silencio_do_agente_e_detectado`, `test_vigia_distingue_vivo_pausado_e_morto` |
| 3.2 d) Painel em tempo real com três situações | UC09, UC10 | `test_ciclo_completo_de_uma_avaliacao`, `tests/test_interface.py` |
| 3.2 e) Registro que o estudante não apaga | UC16, UC17, UC19 | `test_registro_nao_pode_ser_alterado_nem_apagado`, `test_cadeia_detecta_linha_removida`, `test_lacre_do_encerramento_e_conferido`, `test_evento_injetado_em_sessao_encerrada_e_recusado` |
| 3.2 f) Relatório por estudante ou máquina | UC18 | `test_csv_neutraliza_formulas_vindas_do_estudante`, `test_pdf_grande_nao_gera_falsa_queda` |
| 3.2 g) Rede local, sem serviço externo | UC03, UC09 | `test_descoberta_do_painel_pela_rede`, `test_interface_so_responde_localmente_e_com_cabecalho` |
| 3.2 h) Instalação documentada | UC01, UC02, UC21 | [`instalacao.md`](instalacao.md); `tests/test_agente_rust.py` (configuração do agente) |
| 3.3 a) Extensões de IA em IDEs | UC07 | `test_detector_de_extensoes` |
| 3.3 b) Captura de tela sob demanda | UC11 | `test_captura_nao_usa_o_id_da_maquina_no_nome_do_arquivo`, `test_captura_invalida_responde_ok_falso` |
| 3.3 c) Bloqueio ativo | UC08 | `test_detector_de_processos_ve_abrir_fechar_e_encerra` |
| 3.3 d) USB, máquina virtual, troca de usuário | UC07 | `test_detector_de_sistema_usuarios_e_arquivos`; no Windows, a banca (`bench/banca/`) |
| 3.3 e) Windows e Linux | UC02 | `tests/test_agente_rust.py` (núcleo em Linux); banca no `windows-latest` |
| 3.3 f) Máquina associada à matrícula | UC06, UC13, UC22 | `test_lista_da_turma_do_suap`, `test_ponte_com_auxiliar_captura_matricula_e_janela`, `test_identificacao_em_rajada_vale_uma_vez` |
| 3.3 g) Modo de sessão | UC05, UC17 | `test_fora_de_sessao_nada_e_observado`, `test_prazo_maximo_encerra_sozinho_mesmo_sem_painel`, `test_eventos_fora_da_avaliacao_sao_descartados` |

## O que fica fora

Para deixar claro o limite do sistema, estes pedidos **não** são casos de uso do Atalaia:

- bloquear sites ou a internet (o agente não altera DNS, proxy nem firewall, item 11.1 d);
- gravar a tela continuamente, a webcam ou o áudio;
- ler o que o estudante digita, o conteúdo das páginas ou dos arquivos;
- funcionar fora do laboratório ou fora do horário da avaliação;
- dar nota ou concluir que houve fraude. O Atalaia mostra **indícios**, e quem decide é o
  professor.
