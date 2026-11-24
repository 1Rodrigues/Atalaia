# Casos de uso expandidos

Detalhamento dos casos de uso que concentram as regras do sistema. A lista completa, o
diagrama e a rastreabilidade com o edital estão em [`casos-de-uso.md`](casos-de-uso.md).

Cada caso segue o mesmo modelo: atores, pré-condições, fluxo principal, fluxos alternativos
(caminhos válidos que fogem do principal), exceções (o que dá errado e como o sistema reage),
pós-condições e regras de negócio. Os números entre parênteses nos fluxos alternativos dizem em
qual passo do fluxo principal o desvio começa.

Sumário:

- [UC02 Parear e instalar o agente](#uc02--parear-e-instalar-o-agente)
- [UC05 Iniciar a avaliação](#uc05--iniciar-a-avaliação)
- [UC06 Ser avisado e identificar-se](#uc06--ser-avisado-e-identificar-se)
- [UC07 Detectar ocorrência](#uc07--detectar-ocorrência)
- [UC11 Capturar a tela](#uc11--capturar-a-tela)
- [UC14 Detectar interrupção do agente](#uc14--detectar-interrupção-do-agente)
- [UC15 Detectar máquina desconectada e UC16 Entregar ocorrências retidas](#uc15--detectar-máquina-desconectada-e-uc16--entregar-ocorrências-retidas)
- [UC17 Encerrar a avaliação e lacrar o registro](#uc17--encerrar-a-avaliação-e-lacrar-o-registro)
- [UC19 Conferir a integridade do registro](#uc19--conferir-a-integridade-do-registro)

---

## UC02 — Parear e instalar o agente

| | |
|---|---|
| **Ator principal** | Administrador de TI |
| **Atores secundários** | — (o agente e o painel são partes do próprio sistema) |
| **Interessados** | Professor (quer todas as máquinas na sala); estudante (quer que nada além do agente seja alterado na máquina) |
| **Pré-condições** | Painel instalado (UC01) e aberto. Conta de administrador na máquina do laboratório |
| **Gatilho** | Preparação do laboratório, antes da primeira avaliação |
| **Requisitos** | 3.2 g, 3.2 h, 3.3 e; item 11.1 d |

**Fluxo principal**

1. O administrador clica em **Instalar agentes** no painel.
2. O painel mostra o código de pareamento `ATL1-...`, os endereços do computador e o passo a passo.
3. O administrador copia o código e executa, como administrador, `instalar-agente.ps1 -Codigo "ATL1-..."`.
4. O agente decodifica o código e guarda o segredo, a impressão digital do certificado do painel e a porta em `%ProgramData%\Atalaia\config.json`, com acesso restrito ao administrador.
5. O agente registra os serviços `AtalaiaNucleo` e `AtalaiaVigia` (conta SYSTEM, início automático, ações de recuperação do Windows, descritor de segurança que nega parar ou pausar a quem não é administrador) e os inicia.
6. O núcleo descobre o painel na rede (UC03): manda `{"q":"onde","nonce":N}` por broadcast UDP na porta 48555 e aceita só a resposta com `HMAC(segredo, N|porta)` válido.
7. O núcleo abre o WebSocket TLS e confere a impressão digital do certificado.
8. O painel manda `desafio`; o agente responde `ola` assinado com `HMAC(segredo, nonce|maquina_id)`.
9. O painel confere a assinatura, cadastra a máquina e responde `bemvindo` com a hora do painel.
10. A máquina aparece na sala como **normal**.

**Fluxos alternativos**

- **A1 (6) Rede sem broadcast.** O administrador instala com `-Painel <IP>`. O agente pula a descoberta e conecta direto no endereço informado.
- **A2 (3) Máquina Linux.** O administrador usa `sudo ./instalar-agente.sh --codigo "ATL1-..."`. O agente Python roda como serviço do systemd.
- **A3 (10) Avaliação em andamento.** O `bemvindo` já traz a sessão. O agente liga os detectores na hora (continua em UC05, passo 6).

**Exceções**

- **E1 (4) Código inválido ou cortado.** O agente recusa a configuração e não instala os serviços.
- **E2 (7) Certificado diferente do pareado.** O agente recusa a conexão. Se houver avaliação em curso, registra `painel_falso` (no máximo um por minuto) e segue procurando o painel verdadeiro.
- **E3 (9) Assinatura errada, versão de protocolo diferente ou `maquina_id` fora de `^[A-Za-z0-9_-]{8,64}$`.** O painel fecha a conexão com o código 4401 (pareamento) ou 4400 (mensagem inválida).
- **E4 (8) Agente não manda o `ola` em 5 s.** O painel fecha a conexão. No máximo 64 conexões podem esperar o `ola` ao mesmo tempo, e 8 por endereço IP. Acima disso o painel responde 503.

**Pós-condições**

- Os dois serviços estão rodando e a máquina está cadastrada na tabela `maquinas`.
- Nenhuma configuração do sistema foi alterada: sem driver, sem regra de firewall, sem proxy, sem política de navegador.

**Regras de negócio**

- RN01. O código de pareamento é a chave da sala. Quem tem o código consegue se passar por uma máquina, por isso o painel o mostra só na interface local.
- RN02. `maquina_id` = primeiros 32 caracteres de `SHA-256(instalação|nome do computador)`. Reinstalar gera outro id.

---

## UC05 — Iniciar a avaliação

| | |
|---|---|
| **Ator principal** | Professor |
| **Atores secundários** | Agente «sistema»; estudante (recebe o aviso) |
| **Pré-condições** | Painel aberto, nenhuma avaliação em andamento |
| **Gatilho** | O professor clica em **Iniciar avaliação** |
| **Requisitos** | 3.2 a, 3.2 b, 3.3 c, 3.3 g; item 11.1 a |

**Fluxo principal**

1. O professor clica em **Iniciar avaliação**.
2. O painel abre a janela com nome, turma, professor (lembrado do último uso), duração prevista (120 min por padrão) e as regras: modo de internet, sites permitidos, bloqueio ativo, captura de tela e pedido de matrícula.
3. O professor preenche e clica em **Iniciar** (ou tecla Enter).
4. O painel normaliza a política, cria a sessão com id aleatório e calcula o prazo máximo: `início + min(duração + 30 min, 12 h)`.
5. O painel zera os contadores das máquinas, anota o usuário do sistema de cada máquina conectada e registra `sessao_iniciada`.
6. O painel manda `{"t":"sessao","estado":"iniciada","sessao":{id,nome,inicio,limite,politica}}` a cada agente. A lista da turma **não** vai para os agentes.
7. Cada agente grava a sessão em disco, liga a sessão ETW e os detectores e registra `monitoramento_iniciado`.
8. O agente abre o auxiliar na sessão do estudante (inclui UC06).
9. A barra do painel passa a mostrar o nome da avaliação e o relógio da sessão.

**Fluxos alternativos**

- **A1 (2) Ajustar as listas de bloqueio.** O professor clica em **Listas de bloqueio...** (UC04), salva e volta.
- **A2 (2) Importar a lista da turma.** O professor cola ou importa o CSV do SUAP no formato `matrícula;nome` (UC22). A lista fica só no computador do professor.
- **A3 (2) Modo "Somente sites permitidos".** `dominios_liberados` vira a lista de sites permitidos. Qualquer outro site gera ocorrência, inclusive buscadores e portais.
- **A4 (6) Máquina desconectada no momento do início.** Ela recebe a sessão no `bemvindo` quando reconectar.
- **A5 (9) Regras alteradas durante a avaliação.** O professor muda as regras (UC04). O painel registra `politica_alterada` e reenvia a sessão. O agente reconhece o mesmo id e troca só a política, sem reiniciar os detectores.

**Exceções**

- **E1 (4) Já existe uma avaliação em andamento.** O painel recusa com "já existe uma sessão em andamento".
- **E2 (4) Duração ou corpo inválido.** A API responde 400 com mensagem própria. O botão sai do "Aguarde..." e o erro aparece no rodapé da janela.
- **E3 (5) Resumo malformado de uma máquina.** A falha fica só naquela máquina: a sessão inicia e as outras são avisadas.
- **E4 (7) Um detector não consegue ligar (ex.: ETW recusado).** O agente registra `detector_indisponivel` (aviso) e os outros detectores seguem.

**Pós-condições**

- Existe exatamente uma sessão com `fim` nulo.
- Os agentes conectados estão monitorando e o registro da sessão começa com `sessao_iniciada`.

**Regras de negócio**

- RN03. Só existe uma avaliação por vez em cada painel.
- RN04. Fora da sessão o agente não tem sessão ETW, detectores nem auxiliar. Só a conexão com o painel.
- RN05. O prazo máximo é o fusível de privacidade: o agente para sozinho ao atingi-lo, mesmo sem painel.
- RN06. Clique duplo em **Iniciar** cria uma sessão só: o botão fica desabilitado até a resposta.

---

## UC06 — Ser avisado e identificar-se

| | |
|---|---|
| **Ator principal** | Estudante |
| **Atores secundários** | Professor (vê a identificação) |
| **Pré-condições** | Avaliação iniciada (UC05) e estudante logado |
| **Gatilho** | O agente recebe a sessão |
| **Requisitos** | 3.3 f; item 11.3 |

**Fluxo principal (agente Rust, Windows)**

1. O núcleo abre o auxiliar na sessão do estudante, com a conta dele.
2. O auxiliar mostra o aviso: o que é observado, o que não é coletado e onde ficam os registros.
3. O auxiliar mantém a faixa "AVALIAÇÃO EM ANDAMENTO · este computador está sendo monitorado (Atalaia)" no topo da tela.
4. O núcleo lê o usuário logado no Windows e envia `{"t":"identificacao","matricula":<usuário>,"nome":""}`.
5. O painel confere a matrícula com a lista da turma. Se ela está na lista, usa o nome da lista.
6. O painel grava o participante, registra `identificacao` e mostra o nome no cartão da máquina.

**Fluxos alternativos**

- **A1 (4) Agente Python com `pedir_matricula`.** O auxiliar pede matrícula e nome numa janela, que só fecha depois da confirmação.
- **A2 (4) Troca de usuário durante a prova.** O núcleo percebe o novo login e manda outra identificação. O detector de sessões registra `troca_usuario`.
- **A3 (6) Professor corrige a identificação.** O professor usa **Identificar estudante...** (UC13), e o evento diz que a associação foi feita pelo professor.

**Exceções**

- **E1 (5) Matrícula fora da lista da turma.** O painel registra `matricula_desconhecida` (aviso).
- **E2 (5) Matrícula já usada em outra máquina.** O painel registra `matricula_repetida` (aviso), com o nome da outra máquina.
- **E3 (4) Identificações em rajada.** O painel aceita no máximo uma a cada 5 s por máquina e ignora o resto.
- **E4 (1) Estudante encerra o auxiliar.** O núcleo percebe em segundos, registra `auxiliar_ausente` e abre outro. Um programa que imita o auxiliar no canal nomeado é recusado e vira `auxiliar_falso`.

**Pós-condições**

- A tabela `participantes` liga a máquina à matrícula nesta sessão.

---

## UC07 — Detectar ocorrência

| | |
|---|---|
| **Ator principal** | Estudante (o que ele faz na máquina gera a ocorrência) |
| **Atores secundários** | Painel «sistema» (recebe o evento), professor (vê o alerta) |
| **Pré-condições** | Avaliação em andamento nesta máquina |
| **Gatilho** | Um processo é criado, um nome é consultado, uma conexão é aberta, um dispositivo aparece, uma janela muda de título, ou chega a hora de uma ronda periódica |
| **Requisitos** | 3.2 a, 3.2 b, 3.3 a, 3.3 c, 3.3 d |

**Fluxo principal (programa da lista de bloqueio)**

1. O estudante abre um programa (ex.: navegador).
2. O ETW `Kernel-Process` avisa o monitor com o PID.
3. O monitor busca nome, caminho, nome original do executável e linha de comando.
4. A `Politica` classifica o processo contra a lista do professor e os complementos de fábrica.
5. O programa casa com uma categoria: o `Emissor` grava o evento `processo_bloqueado` (alerta) na fila em disco, com a hora acertada pelo relógio do painel.
6. O canal manda o lote ao painel, que valida, grava na cadeia e confirma com `recebido`.
7. O agente apaga o evento da fila.
8. O painel difunde o evento às abas abertas: a máquina fica **em alerta**, aparece o balão e toca o som.

**Fluxos alternativos (outras ocorrências)**

| Desvio | Gatilho | Evento |
|---|---|---|
| A1 (2) Site | ETW `DNS-Client` com o nome consultado e o PID | `site_bloqueado`, `internet` ou `site_nao_permitido`, conforme o veredito |
| A2 (2) Conexão direta a IP | ETW `Kernel-Network` com IP público. O agente resolveu os domínios bloqueados no início da sessão | `site_bloqueado` com `via: ip`, ou aviso com `via: ip-compartilhado` quando o IP é de CDN compartilhada |
| A3 (2) DNS cifrado | Conexão a resolvedor DoH/DoT conhecido | `dns_cifrado` (aviso) |
| A4 (2) Extensão de IA | Varredura das pastas de extensões dos editores e navegadores | `extensao_ia`: aviso se já estava instalada, alerta se apareceu ou foi ativada na prova |
| A5 (2) Plugin em uso | Motor do plugin (ex.: `copilot-language-server`) rodando sob uma IDE | `plugin_ia_ativo` |
| A6 (2) Janela | O auxiliar acha uma palavra da lista no título | `janela_ia`. Títulos que não casam não saem da sessão do estudante |
| A7 (2) IA local | Sondagem de portas locais (`/api/tags`, `/v1/models`) ou modelo `.gguf` aberto | `ia_local` |
| A8 (2) Programa portátil | Navegador ou editor fora do lugar de instalação, ou rodando do pendrive | `programa_portatil` |
| A9 (2) Dispositivo | Pendrive, disco USB, CD, unidade de rede | `armazenamento`, `usb` |
| A10 (2) Rede nova | Celular roteando, Bluetooth, VPN, Wi-Fi | `interface_rede` |
| A11 (2) Sessão do Windows | Troca de usuário ou acesso remoto | `troca_usuario`, `sessao_remota` |
| A12 (4) Bloqueio ativo | `encerrar_processos` ligado e programa da lista | Além do alerta, o agente encerra o processo e registra `processo_encerrado` (UC08) |
| A13 (4) Já estava aberto no início | Programa aberto antes de "Iniciar" | Alerta, mas o bloqueio ativo não encerra o que já estava aberto |

**Exceções**

- **E1 (6) Painel fora do ar.** O evento fica na fila em disco até a entrega (UC16).
- **E2 (6) Evento malformado ou fora da janela da sessão.** O painel descarta, mas confirma o id para ele sair da fila.
- **E3 (6) Mais de 50 eventos/s (rajada de 500).** O excedente não é confirmado. O agente honesto reenvia depois, e o painel registra um único `excesso_eventos` por minuto.
- **E4 (4) Site liberado pelo professor.** `dominios_liberados` vence os complementos de fábrica e nada é registrado.

**Pós-condições**

- O evento está gravado uma única vez (o `id` repetido é ignorado) e encadeado ao anterior pelo hash.

**Regras de negócio**

- RN07. Tudo que não está nas listas é conferido na própria máquina e descartado ali.
- RN08. `gravidade` é `info`, `aviso` ou `alerta`. Só `alerta` muda a situação da máquina para "em alerta".
- RN09. A hora do evento é a hora em que aconteceu, na régua do painel. A hora de chegada fica em `ts_recebido`.

---

## UC11 — Capturar a tela

| | |
|---|---|
| **Ator principal** | Professor |
| **Atores secundários** | Agente «sistema» |
| **Pré-condições** | Avaliação em andamento, regra `permitir_captura` ligada, máquina conectada |
| **Gatilho** | O professor clica em **Capturar tela** na janela da máquina |
| **Requisitos** | 3.3 b; item 11.1 b |

**Fluxo principal**

1. O professor clica em **Capturar tela**. O botão muda para "Aguarde...".
2. O painel cria um comando com id único, guarda qual máquina deve responder e manda `{"t":"comando","acao":"captura"}`.
3. O agente confere que está em sessão, captura a tela na sessão do estudante e responde com a imagem JPEG reduzida (largura máxima de 1600 px).
4. O painel confere o base64, exige o início de JPEG (`FF D8 FF`) e o teto de 8 MB.
5. O painel grava a imagem com nome uuid em `capturas/<sessão>/` e registra `captura_tela`.
6. A miniatura aparece no histórico da máquina.

**Fluxos alternativos**

- **A1 (3) Agente Rust.** Responde `{ok: false, erro: "captura de tela não é feita por este agente"}`. O painel registra a tentativa e mostra o erro. Ver decisão 14 em [`decisoes.md`](decisoes.md).

**Exceções**

- **E1 (2) Fora da avaliação ou captura desligada.** O painel recusa sem falar com o agente.
- **E2 (3) Sem resposta em 15 s.** O painel desiste e registra a falha.
- **E3 (4) Imagem inválida.** O painel responde "o agente mandou uma imagem inválida" e registra a falha.
- **E4 (3) Resposta vinda de outra máquina.** É ignorada: só a máquina que recebeu o comando pode respondê-lo.

**Pós-condições**

- Toda captura, inclusive as que falharam, fica no registro. O uso do recurso é auditável.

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
2. O painel perde a conexão e marca a máquina como **desconectada** com alerta (UC15).
3. O vigia confere a cada volta o pulso que o núcleo grava em disco e o estado do serviço. Vê o serviço parado sem ordem de desligamento, pede ao Windows para iniciá-lo de novo e registra `agente_caiu` na fila.
4. Enquanto o núcleo está fora, o vigia conecta ao painel com o **mesmo** `maquina_id`, com `vigia_no_lugar_do_nucleo: true` no resumo, e entrega a fila.
5. O núcleo volta a rodar, pelo vigia ou pelas ações de recuperação do próprio Windows.
6. O núcleo lê a sessão gravada em disco e o último pulso, calcula quanto tempo ficou fora e registra `agente_retomado` com `segundos` e `motivo`.
7. O núcleo religa os detectores e volta a conectar. O painel registra `reconectou` com o tempo fora do ar.

**Fluxos alternativos**

- **A1 (1) Estudante sem administrador tenta parar o serviço.** O descritor de segurança nega. Nada para.
- **A2 (1) Processo congelado (suspenso por outro programa).** Com o serviço "rodando" e o pulso parado há mais de 4 s, o vigia retoma o processo e registra `agente_suspenso`. Se depois de 20 s o pulso não voltar, o vigia encerra o núcleo para o Windows subir um novo. Do lado do núcleo, a ronda roda a cada 0,5 s, e um intervalo de vários segundos com a máquina acordada também vira `agente_suspenso`.
- **A3 (1) Máquina suspensa ou hibernada.** O núcleo compara o tempo total com o tempo acordado e registra `maquina_suspensa`.
- **A4 (1) Relógio do sistema alterado.** O núcleo registra `relogio_alterado`, corrige o desvio e as horas dos eventos continuam na régua do painel.
- **A5 (1) Vigia encerrado.** O núcleo percebe e registra `vigia_caiu` (no máximo um a cada 30 s).
- **A6 (1) Parada ordenada (desligamento, desinstalação).** O núcleo registra `agente_parando` e manda `despedida` com o motivo, que aparece no alerta de desconexão.
- **A7 (6) Máquina reiniciada.** `agente_retomado` vem com `motivo: reinicio`.

**Exceções**

- **E1 (3) Os dois serviços derrubados ao mesmo tempo por um administrador.** Não há quem registre na máquina. O painel ainda acusa a desconexão em até 7 s. A interrupção nunca é silenciosa, mas o motivo fica desconhecido.

**Pós-condições**

- A janela em que o agente ficou fora está no registro, com início (desconexão) e fim (retomada).

---

## UC15 — Detectar máquina desconectada e UC16 — Entregar ocorrências retidas

| | |
|---|---|
| **Ator principal** | Relógio (ronda do painel) |
| **Atores secundários** | Agente «sistema», professor |
| **Pré-condições** | Máquina conectada |
| **Gatilho** | 7 s sem nenhuma mensagem do agente, ou a conexão cai |
| **Requisitos** | 3.2 c, 3.2 e |

**Fluxo principal**

1. O estudante tira o cabo de rede.
2. A ronda do painel roda a cada 1 s e percebe que o último sinal tem mais de 7 s.
3. O painel marca a máquina como **desconectada**, guarda a hora da queda e registra `desconectada` (alerta).
4. Do lado do agente, sem resposta do painel por 6 s, o canal dá a conexão como morta e registra `painel_inacessivel`, informando se a máquina tem rede.
5. O agente continua monitorando. As ocorrências ficam na fila em disco, um arquivo por evento.
6. O cabo volta. O agente reconecta, recebe `bemvindo` e registra `painel_reencontrado` com os segundos sem contato.
7. O painel registra `reconectou` com o tempo fora do ar.
8. O agente manda a fila em lotes de até 100. O painel grava cada evento com a **hora original** e confirma os ids.
9. O agente apaga da fila só o que foi confirmado.

**Fluxos alternativos**

- **A1 (6) A avaliação acabou enquanto a máquina estava fora.** O painel aceita a entrega atrasada até 30 min após o fim, só de máquina que participou da sessão, e marca o evento com `chegou_apos_fim`.
- **A2 (6) A máquina volta de outro endereço IP.** O painel registra `ip_mudou` (aviso).
- **A3 (6) Uma segunda conexão chega com o mesmo `maquina_id`.** A conexão antiga cai com o código 4409 e o painel registra `conexao_substituida` (aviso).

**Exceções**

- **E1 (5) Fila acima de 20 000 eventos.** Os mais antigos são descartados.
- **E2 (8) Evento com hora fora da janela da sessão.** É descartado (privacidade) e confirmado.
- **E3 (8) Entrega depois do prazo de 30 min, ou de máquina que não participou.** É descartada, para que ninguém escreva numa sessão já encerrada.

**Pós-condições**

- O registro mostra quanto tempo cada ocorrência ficou retida (`ts_recebido - ts`).

---

## UC17 — Encerrar a avaliação e lacrar o registro

| | |
|---|---|
| **Ator principal** | Professor |
| **Atores secundários** | Relógio (encerramento automático), agente «sistema» |
| **Pré-condições** | Avaliação em andamento |
| **Gatilho** | O professor clica em **Encerrar avaliação**, ou o prazo máximo é atingido |
| **Requisitos** | 3.2 e, 3.2 f, 3.3 g |

**Fluxo principal**

1. O professor clica em **Encerrar avaliação**.
2. O painel pede confirmação e avisa quantas máquinas ainda têm alerta não visto.
3. O professor confirma.
4. O painel registra `sessao_encerrada` e grava o fim da sessão.
5. O painel calcula o **lacre**: o hash do último evento e o total de eventos, e grava os dois na sessão.
6. O painel manda `{"t":"sessao","estado":"encerrada"}` a todos os agentes e zera os contadores.
7. Cada agente registra `monitoramento_encerrado`, entrega o que falta, para os detectores, fecha a sessão ETW e o auxiliar e apaga a sessão gravada em disco.
8. O painel mostra o lacre com o botão **Copiar lacre** e a recomendação de guardá-lo fora do sistema (na ata, por exemplo).
9. O professor segue para os relatórios (UC18).

**Fluxos alternativos**

- **A1 (1) Prazo máximo atingido.** A ronda do painel encerra sozinha e o evento diz "encerrada automaticamente". Mesmo sem painel, cada agente para os detectores no prazo.
- **A2 (7) Agente desconectado no encerramento.** Ele para no prazo máximo. O que estava na fila pode ser entregue até 30 min após o fim (UC16, A1).

**Exceções**

- **E1 (4) Falha ao encerrar.** O erro aparece no rodapé da janela e a avaliação continua aberta.

**Pós-condições**

- A sessão tem `fim`, `hash_final` e `total_eventos`. Os agentes não observam mais nada.

**Regras de negócio**

- RN10. O lacre só prova algo se for guardado fora do banco: quem tem o `atalaia.db` consegue refazer a cadeia inteira.
- RN11. O lacre é gravado uma única vez (`WHERE hash_final IS NULL`).

---

## UC19 — Conferir a integridade do registro

| | |
|---|---|
| **Ator principal** | Professor ou coordenação |
| **Pré-condições** | Sessão existente |
| **Gatilho** | Clique em **Conferir** na janela de relatórios, ou revisão de nota |
| **Requisitos** | 3.2 e |

**Fluxo principal**

1. O ator abre **Relatórios** e clica em **Conferir** na avaliação.
2. O painel lê todos os eventos da sessão em ordem de chegada.
3. Para cada evento, refaz `SHA-256(hash_anterior + conteúdo canônico)` e compara com o hash gravado.
4. O painel compara o hash na posição `total_eventos` com o `hash_final` do lacre.
5. A tela mostra "Íntegro", o total de eventos e o hash final.
6. A coordenação compara o hash final com o lacre anotado na ata.

**Fluxos alternativos**

- **A1 (4) Eventos depois do lacre.** Entregas atrasadas (UC16, A1) aparecem como `apos_lacre`, sem invalidar o lacre.
- **A2 (5) PDF.** O relatório imprime o hash final, e a conferência pode ser feita só com o papel.

**Exceções**

- **E1 (3) Um hash não bate.** A tela mostra "Violado" e o `seq` do primeiro evento afetado.
- **E2 (4) Lacre não confere.** O registro foi refeito depois do encerramento.
- **E3 (1) Sessão inexistente.** A API responde 404.

**Pós-condições**

- Nenhuma. A conferência só lê.
