# Arquitetura do Atalaia

> **Integração (v0.3.0).** O painel do professor é o app Slint (`crates/professor`), com a
> central em Rust embutida (`crates/central`), porte do painel Python. O agente definitivo está em
> `agente/` (Rust) e é descrito na seção [Agente nativo para Windows](#agente-nativo-para-windows),
> no fim deste documento. As seções do meio descrevem o protótipo em Python (`atalaia/`), que fica
> como referência do protocolo e das regras que a central herdou.

Este documento explica as decisões de projeto, o protocolo entre agente e painel e o modelo de
ameaças. Para uma visão rápida, veja o [README](../README.md).

Documentos ligados a este:

| Documento | Conteúdo |
|---|---|
| [`casos-de-uso.md`](casos-de-uso.md) | Atores, diagrama de casos de uso e rastreabilidade com o edital |
| [`casos-de-uso-expandidos.md`](casos-de-uso-expandidos.md) | Fluxos principal, alternativos e de exceção dos casos centrais |
| [`diagrama-de-classes.md`](diagrama-de-classes.md) | Componentes, classes do painel, tipos do agente e modelo de dados |
| [`diagramas-de-sequencia.md`](diagramas-de-sequencia.md) | Pareamento, ciclo da avaliação, queda de rede, comandos, vigia e estados |
| [`protocolo.md`](protocolo.md) | Detalhes do protocolo falado pelo agente para Windows e tipos de evento |
| [`decisoes.md`](decisoes.md) | Registro das decisões, com motivo e alternativa descartada |

Modelos UML do sistema atual:

| Documento | Conteúdo |
|---|---|
| [`casos-de-uso.md`](casos-de-uso.md) | Atores, seis diagramas de casos de uso (UML 2), situação de cada caso e rastreabilidade com o edital |
| [`casos-de-uso-expandidos.md`](casos-de-uso-expandidos.md) | Fluxos principal, alternativos e de exceção dos casos centrais |
| [`diagrama-de-classes.md`](diagrama-de-classes.md) | Componentes, classes da central, ligação do painel, tipos do agente e modelo de dados |
| [`diagramas-de-sequencia.md`](diagramas-de-sequencia.md) | Pareamento, ciclo da avaliação, pausa, comandos, canal com o app do aluno, queda de rede, vigia e estados |

## Decisões e seus motivos

| Decisão | Motivo |
|---|---|
| Painel em Python; agente em Rust para Windows e Ubuntu, com o agente Python como referência | Um executável por módulo, sem dependências nos laboratórios. O agente Rust foi o mais leve nos experimentos (ver [`decisoes.md`](decisoes.md), decisão 1); no Ubuntu ele usa os avisos do kernel (decisões 28 a 31) |
| O agente abre a conexão, o painel só escuta | As máquinas dos estudantes não precisam de porta aberta nem de regra de firewall |
| WebSocket sobre TLS, certificado conferido por impressão digital | Canal cifrado sem depender de autoridade certificadora nem de internet |
| SQLite no painel | Um arquivo, sem servidor; suporta com folga uma sala de 40 máquinas |
| Dois processos no agente (núcleo e vigia) + gerenciador de serviços | Três camadas contra interrupção: parceiro, serviço do sistema e ausência de sinal no painel |
| Auxiliar separado, na sessão do usuário | Serviços do sistema não enxergam a tela nem abrem janelas (sessão 0 no Windows) |
| ETW no Windows e filtro BPF no kernel do Ubuntu, em vez de proxy ou troca de DNS | Não altera DNS, proxy nem firewall (item 11.1 d). A única alteração durante a avaliação é a política dos navegadores, temporária e desfeita no fim (decisão 26) |
| Nada do que vem do agente é confiável, mesmo depois do pareamento | O estudante tem a máquina na mão e pode extrair o segredo. Toda mensagem passa por `painel/validacao.py` e por limites de taxa e de conexões |
| Listas por categoria, editáveis no painel | Serviços de IA mudam rápido; o professor ajusta sem reinstalar nada |
| Interface em HTML servida só em 127.0.0.1 | Sem instalar nada além do painel; inacessível a partir das máquinas dos estudantes |

## Protocolo agente ↔ painel

Mensagens JSON em um WebSocket (`wss://painel:8443/agente`). Versão do protocolo: 1.

```
agente                                   painel
  │ ── conexão TLS (confere a impressão digital do certificado) ──►
  │ ◄── {"t":"desafio","nonce":N,"v":1}
  │ ──► {"t":"ola","maquina_id","hostname","so","versao","usuario",
  │      "assinatura": HMAC-SHA256(segredo, N|maquina_id)}
  │ ◄── {"t":"bemvindo","hora":<relógio do painel>,"sessao":{...}|null}
  │
  │ ──► {"t":"sinal","resumo":{...}}                  a cada 2 s
  │ ──► {"t":"eventos","lote":[evento,...]}
  │ ◄── {"t":"recebido","ids":[...]}                  só então saem da fila do agente
  │ ◄── {"t":"sessao","estado":"iniciada"|"encerrada","sessao":{id,nome,inicio,limite,politica}}
  │ ◄── {"t":"comando","id","acao":"captura"|"processos"}
  │ ──► {"t":"resposta","id","ok",...}
  │ ──► {"t":"identificacao","matricula","nome"}
  │ ──► {"t":"despedida","motivo"}                    quando o agente consegue avisar que vai sair
```

Um **evento**: `{id, sessao_id, ts, tipo, gravidade, descricao, detalhes}`.
`gravidade` é `info`, `aviso` ou `alerta`. `ts` é a hora em que aconteceu, já acertada pelo relógio
do painel (o agente mede a diferença no `bemvindo`), para que todas as máquinas fiquem na mesma régua.

Regras do painel ao receber eventos:

- `id` repetido é ignorado (reentrega após queda não duplica);
- só é gravado o que aconteceu **dentro** da janela da sessão — o que chegar com hora anterior ao
  início ou posterior ao fim é descartado (e confirmado, para sair da fila);
- o painel grava também a hora de chegada (`ts_recebido`), o que deixa visível quanto tempo uma
  ocorrência ficou retida numa máquina sem rede.

**Limites do painel.** Como o agente pode estar adulterado, o painel impõe:

| Limite | Valor | O que acontece acima dele |
|---|---|---|
| Conexões esperando o `ola` | 64 no total, 8 por IP | Resposta 503 |
| Prazo para o `ola` | 5 s | Conexão fechada |
| Tamanho de uma mensagem | 4 MB | Só a conexão de quem mandou cai |
| Eventos por máquina | 50/s, rajada de 500 | O excedente não é confirmado e volta depois; um `excesso_eventos` por minuto |
| Identificações por máquina | 1 a cada 5 s | As repetidas são ignoradas |
| `detalhes` de um evento | 4000 caracteres | Trocado por `{"truncado": true, ...}` antes de serializar |
| Entrega depois do fim da sessão | 30 min, só de quem participou | Descartada |

Códigos de fechamento da conexão: 4400 (mensagem inválida), 4401 (pareamento inválido), 4409
(substituída por outra conexão com o mesmo `maquina_id`) e 4410 (máquina removida da sala).

**Descoberta**: o agente envia por broadcast UDP (porta 48555) `{"q":"onde","nonce":N}`; o painel
responde só a ele com a porta e `HMAC(segredo, N|porta)`. Uma resposta sem assinatura válida é
ignorada, e mesmo uma resposta forjada não passaria da conferência do certificado TLS.

## Situação das máquinas

O diagrama de estados completo, com o agente e o ciclo de vida de um evento, está em
[`diagramas-de-sequencia.md`](diagramas-de-sequencia.md#estados-da-máquina-no-painel).

```
                 sinal a cada 2 s
   ┌────────┐ ◄────────────────────── ┌──────────────┐
   │ normal │                         │ desconectada │  (7 s sem sinal, ou conexão caiu)
   └───┬────┘ ──────────────────────► └──────────────┘
       │ evento "alerta"      ▲
       ▼                      │ professor marca como visto
   ┌────────┐ ────────────────┘
   │ alerta │
   └────────┘
```

Durante uma avaliação, toda passagem para *desconectada* gera um evento de alerta, e a volta gera
um evento com o tempo fora do ar.

## Registro inalterável

1. O registro fica no computador do professor; a máquina do estudante guarda só a fila do que
   ainda não foi entregue, em pasta restrita ao administrador.
2. A tabela `eventos` tem gatilhos que recusam `UPDATE` e `DELETE`. O "visto" do professor fica em
   outra tabela, para não tocar no evento.
3. Cada evento guarda `hash = SHA-256(hash_anterior + conteúdo canônico)`. Remover os gatilhos e
   editar uma linha quebra a cadeia dali em diante; "Conferir" aponta o primeiro evento afetado.
4. O relatório PDF imprime o hash final. Anotado fora do sistema (na ata, por exemplo), ele permite
   provar depois que o registro é o mesmo.
5. Apagar só existe para uma avaliação encerrada inteira (`Banco::apagar_sessao`): passado o prazo
   de guarda das configurações, ou quando o professor apaga em "Avaliações anteriores". Numa
   transação, o gatilho de `DELETE` sai, os eventos, vistos, participantes, participações,
   autorizações e capturas daquela
   sessão saem, e o gatilho volta. Um evento solto nunca é apagado, e a avaliação em andamento
   recusa.

## Modelo de ameaças

Quem é o adversário: um estudante com **conta comum** na máquina do laboratório, acesso físico a
ela e conhecimento técnico de um aluno de Informática/ADS.

| Ameaça | Defesa | Resíduo |
|---|---|---|
| Usar IA pelo navegador | Processo do navegador + domínio (DNS, SNI, Host) + título da janela | — |
| Usar IA por app, terminal ou modelo local | Lista de processos, incluindo scripts sob `node`/`python` e servidores locais (`ollama`, `lm studio`) | Programa renomeado fora da lista: pego pela rede se falar com a internet; modelo local renomeado não é reconhecido |
| Plugin de IA no editor | Pasta de extensões + processo do plugin + domínio do serviço | Plugin offline desconhecido |
| Esconder o destino (DNS cifrado, VPN, proxy) | SNI/CONNECT; conexão a IP público; interface de rede nova; processos de VPN na lista | ECH + IP de CDN compartilhado: vê-se a conexão, não o nome |
| Internet pelo celular | Interface de rede nova; dispositivo USB | Celular usado fora do computador |
| Encerrar/pausar o agente | Serviço do sistema; núcleo e vigia; sinal de vida | Conta de administrador: derruba, mas não em silêncio |
| Desconectar a rede | Painel acusa em 7 s; agente registra em disco e entrega depois | — |
| Reiniciar em outro sistema (pendrive de boot) | Máquina fica *desconectada* durante a avaliação | Não há como observar o outro sistema; a ausência é o indício |
| Máquina virtual | Hipervisores na lista de processos; detecção de VM | — |
| Painel falso / escuta na rede | TLS com certificado conferido | — |
| Forjar eventos ou matrícula | Segredo de pareamento em pasta restrita; conferência do executável do auxiliar; lista da turma; participação única por matrícula (ver [`protocolo.md`](protocolo.md#participação-única)) | Matrícula de um colega digitada de propósito: recusada enquanto o colega está na avaliação (alerta `matricula_em_uso`); com a máquina dele fora do ar, vira pedido que só o professor autoriza (alerta `volta_pedida`); depois que ele entregou, recusada (alerta `identificacao_apos_entrega`). Antes de ele chegar, vale, e o colega é que precisa pedir a volta |
| Entrar de novo depois de entregar, ou contar duas vezes | Entrega final por participação; entregas repetidas devolvem a registrada | Reabrir uma participação entregue não existe |
| Adulterar o registro | Registro fora do alcance do estudante; cadeia de hash; lacre (hash final + total) gravado no encerramento e mostrado ao professor | Quem tem o arquivo do banco refaz a cadeia: o lacre só prova algo se for guardado fora do sistema |
| Agente adulterado mandando mensagens malformadas (NaN, tipos trocados, ids com `../`) | Validação única em `validacao.py`; formato de `maquina_id` conferido no `ola`; nome de arquivo da captura gerado pelo painel | — |
| Inundar o painel (eventos, conexões, identificações) | Limites da tabela acima | Uma máquina pode encher o próprio registro até o teto de 50 eventos/s |
| Escrever numa sessão já encerrada | Entrega após o fim só de participante, até 30 min, marcada `chegou_apos_fim` | — |
| Usar o segredo de outra máquina | Conexão substituída e IP diferente viram aviso | Sem pareamento por máquina (TOFU), não há como recusar; ver [`relatorio-brechas.md`](relatorio-brechas.md), item 20 |

## Desempenho

- Agente: uma ronda de processos a cada 1,5 s e de rede a cada 1,5 s; as demais a cada 3–6 s.
  A leitura de pacotes custa alguns microssegundos por pacote (há teste que limita esse custo).
- Painel: cada evento é uma inclusão no SQLite e uma mensagem para o navegador. O simulador
  (`ferramentas/simulador.py --maquinas 40`) permite conferir a sala cheia no computador do professor.
  `--sem-quedas` mantém a carga conectada durante medições; sem a opção, o roteiro continua
  simulando desconexões. Máquinas `SIM-*`, nomes com `(simulado)` e capturas identificadas
  distinguem os dados fictícios. A lista de uma turma também registra explicitamente se é
  simulada. Turma manual sem lista mantém apenas a estimativa de alunos esperados; nomes e
  matrículas são acrescentados somente quando identificados, sem gerar pessoas fictícias.
  Presença e relatórios distinguem a estimativa da lista nominal; sem lista não se inventam faltantes.

[PREENCHER após os testes em laboratório: consumo de CPU e memória medido do agente e do painel
nos computadores do IFRN.]

## Agente nativo para Windows

Um executável (`atalaia-agente.exe`, cerca de 2 MB, sem dependências) em quatro papéis:

```
                    ┌──────────────── serviços do Windows (conta SYSTEM) ────────────────┐
                    │                                                                    │
  painel  ◄── TLS ──┤  AtalaiaNucleo  ◄──── pulso em disco + estado do serviço ────►  AtalaiaVigia
                    │   │  sessão ETW (processos, DNS, conexões)                         │
                    │   │  detectores (só durante a avaliação)                           │
                    └───┼────────────────────────────────────────────────────────────────┘
                        │ canal nomeado (o núcleo confere o executável do outro lado)
                    ┌───▼──────────── sessão do estudante (conta dele) ──────────────────┐
                    │  auxiliar: aviso, faixa permanente, títulos de janela que casam    │
                    └────────────────────────────────────────────────────────────────────┘
```

| Arquivo | Responsabilidade |
|---|---|
| `main.rs` | Linha de comando: `instalar`, `desinstalar`, `estado`, `configurar`, `nucleo --console`. `instalar` e `configurar` aceitam `--laboratorio LAB3 --pc 12`: o lugar fica no `config.json`, vai no `ola` (`local`) e é mantido numa reinstalação sem essas opções |
| `protocolo.rs`, `pareamento.rs`, `canal.rs` | Conversa com o painel: HMAC, TLS com certificado fixado, WebSocket, descoberta. `protocolo::recursos()` é a lista anunciada no `ola` (`recursos`); cada recurso entra nela no commit que o implementa. O vigia, quando conecta no lugar do núcleo, manda o mesmo `local` e `recursos: []` |
| `politica.rs` | Regras da avaliação e classificação de processos, domínios, extensões e títulos. Lê as chaves novas da interface (`fechar_abas`, `pagina_bloqueio`, `detectar_usb`, `detectar_vm`, `detectar_extensoes`; ausentes valem `true`). `Politica::permite` diz que eventos os interruptores de "Detecções" desligam: o `Emissor` da sessão confere antes de registrar, e o detector continua rodando para não acusar como novo o que já estava lá se o professor religar |
| `fila.rs`, `estado.rs` | Fila em disco (um arquivo por evento), configuração, sessão em curso (com o início da pausa, para ela sobreviver a um reinício), aluno identificado nela (`aluno.json`, com o login e a ligação do computador em que vale: na reconexão o núcleo manda `retomada: true` só no mesmo momento), pulsos, registro de diagnóstico |
| `nucleo.rs` | Modo de sessão, prazo máximo, retomada, detecção de congelamento, suspensão e relógio alterado. Pausa pelo campo `sessao.pausada` (o `estado` continua `iniciada`): os detectores seguem ligados e o prazo não corre, até 2 h de pausa (`estado::TETO_PAUSA`), para a coleta não ficar ligada se a central sumir com a prova pausada. O `limite` novo ("mais tempo", retomada) vale na hora. Comandos `processos` (com `usuario` e `memoria_mb`) e `encerrar`: só programa da conta logada, nunca do sistema nem o próprio agente (inclusive o auxiliar); gera `processo_encerrado` com `motivo: "professor"` |
| `detectores/` | Parte comum: avaliação de processos e varredura de extensões e plugins |
| `win/servico.rs` | Os dois serviços, descritor de segurança, ações de recuperação, vigia, instalação e remoção |
| `win/etw.rs`, `win/monitor.rs` | Eventos do Windows (processos, DNS, conexões) e as decisões sobre eles |
| `win/dispositivos.rs`, `win/ia_local.rs` | Dispositivos, rede e sessões; sondagem de IA local |
| `win/auxiliar.rs` | Lado do núcleo do canal nomeado com a sessão do aluno: abre o `atalaia-aluno.exe` instalado ao lado do agente (ou, sem ele, o próprio agente no papel `auxiliar`), confere o executável de quem conecta, repassa à tela sessão, aluno, mensagem, bloqueio, pausa e site bloqueado, encaminha os pedidos `captura`, `abas` e `fechar_aba` e transforma em evento o que o aluno faz (`DoAluno::evento`). O auxiliar do próprio agente usa a mesma biblioteca, com faixa no topo, caixas de mensagem e uma janela que cobre a tela |
| `sessao/` (crate `atalaia-sessao`) | O que roda na sessão do aluno, usado pelo app do aluno e pelo auxiliar: canal com o núcleo (confere que do outro lado está um serviço, na sessão 0), títulos com palavras da lista, janela em foco, captura em JPEG, abas por UI Automation (Chrome, Edge, Firefox; domínio só da aba ativa), fechar aba pelo "x" da aba (ou Ctrl+W) e abrir `bloqueado.html` no lugar. Os pedidos rodam numa thread própria, para a conversa com o núcleo não calar. Fora do Windows, só o modo simulado |
| `plataforma/linux.rs` | Camada mínima para desenvolver e testar o núcleo em Linux. Dono e memória pelo `/proc`; `encerrar` e "bloqueio ativo" (`encerrar_processos`) pelo `kill` |

O que muda em relação ao protótipo:

- **Sem captura de pacotes.** O Windows avisa o agente por ETW: uma mensagem por processo criado,
  por consulta de nome e por conexão aberta. O custo não cresce com o volume de tráfego.
- **Fora da avaliação não há sessão ETW, detectores nem auxiliar.** Só a conexão com o painel.
- **Nada é alterado no sistema**: sem driver, sem regra de firewall, sem política de navegador. A
  desinstalação remove os dois serviços, `%ProgramFiles%\Atalaia` e `%ProgramData%\Atalaia`.

Como compilar: `cargo build --release --manifest-path agente/Cargo.toml` (no Windows), ou
`cargo zigbuild --release --target x86_64-pc-windows-gnu` a partir do Linux.
