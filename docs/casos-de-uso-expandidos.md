# Casos de uso expandidos

Detalhamento dos casos de uso que concentram as regras do sistema, na arquitetura da integração:
painel do professor com a central embutida (`crates/central`), agente (`agente/`) e app do aluno
(`crates/aluno`). A lista completa, os diagramas e a rastreabilidade com o edital estão em
[`casos-de-uso.md`](casos-de-uso.md).

Cada caso segue o mesmo modelo: atores, pré-condições, fluxo principal, fluxos alternativos
(caminhos válidos que fogem do principal), exceções (o que dá errado e como o sistema reage),
pós-condições e regras de negócio. O número entre parênteses num fluxo alternativo diz em qual
passo do fluxo principal o desvio começa. Quando um passo depende de algo que ainda não foi
implementado, ele traz a marca **(previsto)**.

Sumário:

- [UC02 Parear e instalar o agente](#uc02--parear-e-instalar-o-agente)
- [UC05 Iniciar a avaliação](#uc05--iniciar-a-avaliação)
- [UC23 Pausar e retomar a avaliação](#uc23--pausar-e-retomar-a-avaliação)
- [UC06 Ser avisado e identificar-se](#uc06--ser-avisado-e-identificar-se)
- [UC07 Detectar ocorrência](#uc07--detectar-ocorrência)
- [UC11 Capturar a tela](#uc11--capturar-a-tela)
- [UC14 Detectar interrupção do agente](#uc14--detectar-interrupção-do-agente)
- [UC15 Detectar máquina desconectada e UC16 Entregar ocorrências retidas](#uc15--detectar-máquina-desconectada-e-uc16--entregar-ocorrências-retidas)
- [UC17 Encerrar a avaliação](#uc17--encerrar-a-avaliação)
- [UC19 Conferir a integridade do registro](#uc19--conferir-a-integridade-do-registro)

---

## UC02 — Parear e instalar o agente

| | |
|---|---|
| **Ator principal** | Administrador de TI |
| **Atores secundários** | — (o agente e a central são partes do próprio sistema) |
| **Pré-condições** | Painel do professor instalado (UC01) e aberto, com a central ligada. Conta de administrador na máquina do laboratório |
| **Gatilho** | Preparação do laboratório, antes da primeira avaliação |
| **Requisitos** | 3.2 g, 3.2 h, 3.3 e; item 11.1 d |

**Fluxo principal**

1. O administrador abre, no painel, o código de pareamento (Configurações → Conta → Laboratório).
2. Na máquina do laboratório, roda como administrador `atalaia-agente instalar --codigo "ATL1-..." --laboratorio LAB3 --pc 12`.
3. O agente confere o código e o lugar e guarda o segredo, a impressão digital do certificado, a porta e o lugar em `%ProgramData%\Atalaia\agente\config.json`, com acesso só para SYSTEM e Administradores.
4. O agente registra e inicia os serviços `AtalaiaNucleo` e `AtalaiaVigia` (conta SYSTEM, início automático, ações de recuperação do Windows, descritor de segurança que nega parar ou pausar a quem não é administrador).
5. O núcleo descobre o painel na rede (UC03): broadcast UDP na porta 48555 e resposta com `HMAC(segredo, nonce|porta)`.
6. O núcleo abre o WebSocket TLS e confere a impressão digital do certificado da central.
7. A central manda `desafio`; o agente responde `ola` assinado, com `local` e `recursos`.
8. A central confere a assinatura, cadastra a máquina com o lugar e responde `bemvindo` com a hora da central.
9. A máquina aparece no assento LAB3 / PC 12 da planta, como **normal**.

**Fluxos alternativos**

- **A1 (2) Rede sem broadcast.** O administrador acrescenta `--painel <IP>`, e o agente pula a descoberta.
- **A2 (2) Sem lugar.** Sem `--laboratorio` e `--pc`, o `ola` leva `local: null`. A máquina ocupa o primeiro assento livre da planta.
- **A3 (2) Reinstalação.** Sem `--laboratorio` e `--pc`, o agente mantém o lugar e o id da instalação que já estavam gravados.
- **A4 (9) Lugar mudado pelo professor.** Se o professor moveu a máquina (UC33), o lugar manual vale mais que o da instalação.
- **A5 (8) Avaliação em andamento.** O `bemvindo` já traz a sessão, e o agente liga os detectores na hora (UC05, passo 6).

**Exceções**

- **E1 (3) Código inválido, ou só um dos dois `--laboratorio` e `--pc`.** O agente recusa com mensagem clara e não instala os serviços.
- **E2 (6) Certificado diferente do pareado.** O agente recusa a conexão. Se houver avaliação em curso, registra `painel_falso`.
- **E3 (8) Assinatura errada ou versão de protocolo diferente.** A central fecha a conexão com o código 4401.

**Pós-condições**

- Os dois serviços estão rodando e a máquina está na tabela `maquinas`, com `laboratorio` e `pc`.
- Nenhuma configuração do sistema foi alterada: sem driver, sem regra de firewall, sem proxy.

**Regras de negócio**

- RN01. O código de pareamento é a chave da sala. Quem tem o código consegue se passar por uma máquina.
- RN02. `maquina_id` = primeiros 32 caracteres de `SHA-256(instalação|nome do computador)`.
- RN03. O laboratório tem de 1 a 32 letras, números, espaço, `-` ou `_`; o PC vai de 1 a 999.

---

## UC05 — Iniciar a avaliação

| | |
|---|---|
| **Ator principal** | Professor |
| **Atores secundários** | Agente «sistema»; estudante (recebe o aviso) |
| **Pré-condições** | Painel aberto com a central ligada, turma escolhida, nenhuma avaliação em andamento |
| **Gatilho** | O professor clica em "Abrir o painel" na preparação da avaliação |
| **Requisitos** | 3.2 a, 3.2 b, 3.3 c, 3.3 g; item 11.1 a |

**Fluxo principal**

1. Na preparação, o professor confere o nome e a duração da avaliação, o laboratório, os lugares e as regras.
2. O professor abre o painel da avaliação e inicia.
3. O painel monta a política a partir da sala (sites permitidos, programas bloqueados, detecções) e a lista da turma (matrícula → nome).
4. A central normaliza a política, cria a sessão e calcula o prazo máximo: início + duração + 30 min, até 12 h.
5. A central zera os contadores, anota o usuário do Windows de cada máquina conectada e registra `sessao_iniciada`.
6. A central manda a cada agente `{"t":"sessao","estado":"iniciada","sessao":{id,nome,inicio,limite,politica,pausada}}`. A lista da turma **não** vai para os agentes.
7. Cada agente grava a sessão em disco, liga a sessão ETW e os detectores e registra `monitoramento_iniciado`.
8. O agente abre o app do aluno na sessão do estudante (UC06).
9. O cronômetro começa no painel.

**Fluxos alternativos**

- **A1 (1) Importar a lista da turma** (UC22): turma do SUAP (simulado) ou lista em CSV ou JSON.
- **A2 (1) Ajustar as regras** (UC04). Durante a avaliação, mudar as listas reenvia a sessão; o agente troca a política sem reiniciar os detectores.
- **A3 (6) Máquina desconectada no início.** Recebe a sessão no `bemvindo` quando reconectar.

**Exceções**

- **E1 (4) Já existe uma avaliação em andamento.** A central recusa: "já existe uma avaliação em andamento".
- **E2 (7) Um detector não liga (ex.: ETW recusado).** O agente registra `detector_indisponivel` e os outros seguem.

**Pós-condições**

- Existe uma única sessão sem `fim`, e o registro dela começa com `sessao_iniciada`.

**Regras de negócio**

- RN04. Só existe uma avaliação por vez em cada painel.
- RN05. Fora da sessão o agente não tem sessão ETW, detectores nem app do aluno. Só a conexão com a central.
- RN06. O prazo máximo é o fusível de privacidade: o agente para sozinho ao atingi-lo, mesmo sem a central.

---

## UC23 — Pausar e retomar a avaliação

| | |
|---|---|
| **Ator principal** | Professor |
| **Atores secundários** | Agente «sistema»; estudante (vê a tela coberta) |
| **Pré-condições** | Avaliação em andamento |
| **Gatilho** | O professor clica em "Pausar" no cronômetro |
| **Requisitos** | 3.3 g |

**Fluxo principal**

1. O professor clica em "Pausar".
2. A central guarda a hora da pausa (`pausada_em`) e registra `sessao_pausada`.
3. A central reenvia a sessão aos agentes com `estado: "iniciada"` e `pausada: true`.
4. O agente cobre a tela do aluno com "Avaliação pausada", pelo app do aluno, inclusive durante identificação e aviso de monitoramento. A cobertura acompanha a área virtual atual no Windows. Os detectores **continuam ligados**.
5. O cronômetro do painel para.
6. O professor clica em "Retomar".
7. A central soma o tempo da pausa ao prazo máximo, registra `sessao_retomada` com a duração da pausa e reenvia a sessão com `pausada: false`.
8. O agente libera a tela, salvo bloqueio individual ainda ativo. Se a identificação ou o aviso estavam pendentes, o app volta ao mesmo passo; não presume ciência do aluno.

**Fluxos alternativos**

- **A1 (6) Mais tempo durante a pausa** (UC24): a central soma os minutos à duração e ao prazo e reenvia a sessão com o `limite` novo.

**Exceções**

- **E1 (1) Sem avaliação em andamento.** A central recusa.
- **E2 (4) Agente que ainda não conhece `pausada`.** Ele ignora o campo e segue normal: a tela do aluno não é coberta, mas a sessão continua valendo.

**Pós-condições**

- A pausa fica no registro com início e duração. O prazo máximo não conta o tempo pausado.

**Regras de negócio**

- RN07. A pausa **não** muda o `estado` da sessão: um agente que recebe qualquer `estado` diferente de `iniciada` encerra a avaliação.
- RN08. A ronda da central não encerra pelo prazo uma sessão pausada.

---

## UC06 — Ser avisado e identificar-se

| | |
|---|---|
| **Ator principal** | Estudante |
| **Atores secundários** | Painel «sistema» |
| **Pré-condições** | Avaliação iniciada (UC05) e estudante logado no Windows |
| **Gatilho** | O agente recebe a sessão |
| **Requisitos** | 3.3 f; item 11.3 |

**Fluxo principal**

1. O núcleo abre o app do aluno (`atalaia-aluno.exe`) na sessão do estudante e confere o executável do outro lado do canal nomeado. **(previsto; hoje abre o auxiliar Win32)**
2. O núcleo lê o usuário logado no Windows e manda `{"t":"identificacao","matricula":<usuário>,"nome":""}` à central.
3. A central confere a matrícula com a lista da turma, grava o participante, registra `identificacao` e responde `{"t":"aluno","matricula","nome"}`.
4. O núcleo repassa `aluno` ao app. **(previsto)**
5. O app mostra o aviso de monitoramento e "Você é Fulano?". O estudante confirma "Estou ciente".
6. O app manda `ciente` ao núcleo, que registra `aviso_aceito`. **(previsto)**
7. A pílula fica no topo da tela durante a avaliação.

**Fluxos alternativos**

- **A1 (5) "Não sou eu".** O app manda `nao_sou_eu`, que vira um evento `aviso` para o professor conferir. **(previsto)**
- **A2 (2) Troca de usuário durante a prova.** O núcleo manda outra identificação, e o detector de sessões registra `troca_usuario`.
- **A3 (3) Professor corrige a identificação** (UC13). **(falta a tela)**

**Exceções**

- **E1 (3) Matrícula fora da lista.** A central registra `matricula_desconhecida` e responde com `nome` vazio.
- **E2 (3) Matrícula em uso em outra máquina.** Se a outra máquina ainda está na avaliação (conectada, ou caída há menos de 2 min, e o aluno não terminou), a identificação é recusada: a central registra o alerta `matricula_em_uso` com as duas máquinas e o app mostra o motivo e pede a matrícula de novo. Se a outra máquina já saiu, vale, com o aviso `troca_de_computador`.
- **E3 (1) Estudante encerra o app.** O núcleo percebe, registra `auxiliar_ausente` e abre outro. Um programa que imita o app no canal vira `auxiliar_falso`.

**Pós-condições**

- A tabela `participantes` liga a máquina à matrícula nesta sessão.

---

## UC07 — Detectar ocorrência

| | |
|---|---|
| **Ator principal** | Estudante (o que ele faz na máquina gera a ocorrência) |
| **Atores secundários** | Painel «sistema» (recebe o evento), professor (vê o alerta) |
| **Pré-condições** | Avaliação em andamento nesta máquina |
| **Gatilho** | Processo criado, nome consultado, conexão aberta, dispositivo conectado, título de janela, ou uma ronda periódica |
| **Requisitos** | 3.2 a, 3.2 b, 3.3 a, 3.3 c, 3.3 d |

**Fluxo principal (programa da lista de bloqueio)**

1. O estudante abre um programa bloqueado.
2. O ETW `Kernel-Process` avisa o monitor com o PID.
3. O monitor lê nome, caminho, nome original do executável e linha de comando.
4. A `Politica` classifica o processo contra as listas da sessão e os complementos de fábrica.
5. O `Emissor` grava `processo_bloqueado` (alerta) na fila em disco, com a hora na régua da central.
6. O canal manda o lote; a central grava na cadeia de hash e confirma com `recebido`.
7. O agente apaga o evento da fila.
8. A central publica a novidade; o painel marca a máquina como **crítica** na planta e a ocorrência entra na atividade.

**Fluxos alternativos**

| Desvio | Gatilho | Evento |
|---|---|---|
| A1 (2) Site | ETW `DNS-Client` com o nome consultado e o PID | `site_bloqueado`, `internet` ou `site_nao_permitido` |
| A2 (5) Fechar a aba (UC32) | Site bloqueado com `fechar_abas` | `aba_fechada` (alerta) e, com `pagina_bloqueio`, a página "Este site é bloqueado pelo Atalaia" no lugar. **(previsto)** |
| A3 (2) Conexão direta a IP | ETW `Kernel-Network` com IP de um serviço bloqueado | `site_bloqueado` com `via: ip` |
| A4 (2) Extensão de IA | Varredura das pastas de extensões | `extensao_ia`: aviso se já estava, alerta se apareceu na prova |
| A5 (2) Janela | Título com palavra da lista | `janela_ia`; títulos que não casam não saem da sessão do estudante |
| A6 (2) IA local | Servidor de modelos numa porta local | `ia_local` |
| A7 (2) Dispositivo ou rede | Pendrive, celular roteando, VPN | `armazenamento`, `interface_rede` |
| A8 (4) Bloqueio ativo (UC08) | `encerrar_processos` ligado | Além do alerta, encerra o processo e registra `processo_encerrado` |

**Exceções**

- **E1 (6) Central fora do ar.** O evento fica na fila em disco até a entrega (UC16).
- **E2 (6) Evento fora da janela da sessão ou com gravidade inválida.** A central confirma o id (sai da fila) e descarta.

**Regras de negócio**

- RN09. O que não está nas listas é conferido na própria máquina e descartado ali.
- RN10. Gravidades: `info` → Info, `aviso` → Alerta e `alerta` → Crítico na tela do painel.

---

## UC11 — Capturar a tela

| | |
|---|---|
| **Ator principal** | Professor |
| **Atores secundários** | Agente «sistema» |
| **Pré-condições** | Avaliação em andamento, `permitir_captura` ligada, máquina conectada e com o recurso `captura` no `ola` |
| **Gatilho** | O professor pede a captura nos detalhes da máquina |
| **Requisitos** | 3.3 b; item 11.1 b |

**Fluxo principal**

1. O professor pede a captura. O painel roda o pedido fora da thread da tela.
2. A central cria um comando com id, guarda quem espera a resposta e manda `{"t":"comando","acao":"captura","largura_max":1600}`.
3. O agente captura a tela na sessão do estudante e responde `{ok, formato:"jpeg", largura, altura, imagem}`. **(previsto)**
4. A central grava a imagem na pasta da sessão e registra `captura_tela`.
5. O painel oferece "Abrir" com o arquivo. **(mostrar nos detalhes: previsto)**

**Exceções**

- **E1 (2) Fora da avaliação, captura desligada ou agente sem o recurso.** A central recusa sem falar com o agente.
- **E2 (3) Sem resposta em 15 s.** "o agente não respondeu a tempo".

**Pós-condições**

- Toda captura fica no registro. O uso do recurso é auditável.

---

## UC14 — Detectar interrupção do agente

| | |
|---|---|
| **Ator principal** | Relógio (ronda do núcleo e do vigia) |
| **Atores secundários** | Painel «sistema», gerenciador de serviços do Windows «sistema»; quem tenta a interrupção |
| **Pré-condições** | Avaliação em andamento |
| **Gatilho** | O núcleo ou o vigia para, congela ou perde tempo |
| **Requisitos** | 3.2 c |

**Fluxo principal (núcleo encerrado à força)**

1. Alguém com conta de administrador encerra o processo do núcleo.
2. A central perde a conexão e marca a máquina como **desconectada** (UC15).
3. O vigia lê o pulso do núcleo em disco e o estado do serviço; vê o serviço parado, pede ao Windows para iniciá-lo e registra `agente_caiu`.
4. Enquanto o núcleo está fora, o vigia conecta com o **mesmo** `maquina_id`, o mesmo `local` e `recursos: []`, e entrega a fila.
5. O núcleo volta, lê a sessão e o último pulso em disco e registra `agente_retomado` com o tempo fora e o motivo.
6. O núcleo conecta de novo e a central registra `reconectou`.

**Fluxos alternativos**

- **A1 (1) Estudante sem administrador tenta parar o serviço.** O Windows nega. Nada para.
- **A2 (1) Núcleo suspenso.** O vigia vê o pulso parado há mais de 4 s, retoma o processo e registra `agente_suspenso`; depois de 20 s, encerra o núcleo para o Windows subir outro.
- **A3 (1) Máquina suspensa, relógio alterado ou vigia encerrado.** `maquina_suspensa`, `relogio_alterado`, `vigia_caiu`.

**Pós-condições**

- A janela em que o agente ficou fora está no registro, com início e fim.

---

## UC15 — Detectar máquina desconectada e UC16 — Entregar ocorrências retidas

| | |
|---|---|
| **Ator principal** | Relógio (ronda da central, a cada 1 s) |
| **Atores secundários** | Agente «sistema», professor |
| **Pré-condições** | Máquina conectada |
| **Gatilho** | 7 s sem mensagem do agente, ou a conexão cai |
| **Requisitos** | 3.2 c, 3.2 e |

**Fluxo principal**

1. O estudante tira o cabo de rede.
2. A ronda da central vê o último sinal com mais de 7 s, marca a máquina como **desconectada** e registra `desconectada` (alerta).
3. Do lado do agente, 6 s sem resposta dão a conexão como morta; o agente registra `painel_inacessivel`.
4. O agente continua monitorando, e as ocorrências ficam na fila em disco.
5. O cabo volta. O agente reconecta e registra `painel_reencontrado`; a central registra `reconectou` com o tempo fora.
6. O agente manda a fila em lotes de até 100; a central grava com a **hora original** e confirma.
7. O agente apaga da fila só o que foi confirmado.

**Exceções**

- **E1 (4) Fila acima de 20 000 eventos.** Os mais antigos são descartados.
- **E2 (6) Evento com hora fora da janela da sessão.** A central descarta e confirma.

**Pós-condições**

- O registro mostra quanto tempo cada ocorrência ficou retida (`ts_recebido - ts`).

---

## UC17 — Encerrar a avaliação

| | |
|---|---|
| **Ator principal** | Professor |
| **Atores secundários** | Relógio (encerramento automático), agente «sistema» |
| **Pré-condições** | Avaliação em andamento |
| **Gatilho** | O professor confirma "Encerrar", ou o prazo máximo chega sem pausa |
| **Requisitos** | 3.2 e, 3.2 f, 3.3 g |

**Fluxo principal**

1. O professor clica em "Encerrar" e confirma.
2. A central registra `sessao_encerrada` e grava o fim da sessão.
3. A central manda `{"t":"sessao","estado":"encerrada"}` a todos os agentes e zera os contadores.
4. Cada agente registra `monitoramento_encerrado`, entrega o que falta, desliga os detectores e fecha o app do aluno.
5. O painel mostra o resumo: duração, presença, entregas e ocorrências.

**Fluxos alternativos**

- **A1 (1) Prazo máximo.** A ronda da central encerra sozinha. Mesmo sem a central, cada agente para no prazo.

**Pós-condições**

- A sessão tem `fim`, e os agentes não observam mais nada.

**Regras de negócio**

- RN11. O lacre (hash final e total de eventos gravados no encerramento, para o professor guardar fora do sistema) existe no painel Python e ainda não foi portado para a central. **(previsto)**

---

## UC19 — Conferir a integridade do registro

| | |
|---|---|
| **Ator principal** | Professor ou coordenação |
| **Pré-condições** | Sessão existente |
| **Gatilho** | Revisão de nota ou "Conferir" na lista de avaliações **(falta a tela)** |
| **Requisitos** | 3.2 e |

**Fluxo principal**

1. A central lê os eventos da sessão em ordem de chegada.
2. Refaz `SHA-256(hash_anterior + forma canônica)` de cada evento e compara com o gravado.
3. Devolve `Integridade { integro, total, falha_em, hash_final }`.
4. A coordenação compara o `hash_final` com o anotado na ata.

**Exceções**

- **E1 (2) Um hash não bate.** `integro: false` e `falha_em` com o `seq` do primeiro evento afetado.

**Pós-condições**

- Nenhuma. A conferência só lê.

**Regras de negócio**

- RN12. A tabela `eventos` recusa `UPDATE` e `DELETE` por gatilho; o "visto" do professor fica na tabela `vistos`, fora da cadeia.
