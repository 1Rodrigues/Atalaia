# Diagramas de sequência e de estados

Comportamento do Atalaia na integração: painel do professor (app Slint) com a central embutida,
agente e app do aluno. A estrutura está em [`diagrama-de-classes.md`](diagrama-de-classes.md), e os
casos de uso que estes fluxos realizam estão em [`casos-de-uso-expandidos.md`](casos-de-uso-expandidos.md).
O formato das mensagens está em [`protocolo.md`](protocolo.md).

Os diagramas seguem a notação de sequência da UML: participantes no topo com a linha de vida,
mensagem síncrona com seta cheia (`->>`), resposta tracejada (`-->>`), e fragmentos `alt`, `opt` e
`loop`. O que ainda não foi implementado está num fragmento `opt` com a guarda **[previsto]**.

## 1. Conexão e pareamento (UC02, UC03)

```mermaid
sequenceDiagram
    autonumber
    participant N as Núcleo (agente)
    participant F as farol (central, UDP 48555)
    participant X as conexao (thread da central)
    participant U as Nucleo da central
    participant B as Banco
    participant P as AoVivo (painel)

    N->>F: broadcast {"q":"onde","nonce":N}
    F-->>N: porta + HMAC(segredo, N|porta)
    N->>X: abre TLS em /agente
    Note over N: confere a impressão digital do certificado
    X->>N: {"t":"desafio","nonce":D,"v":1}
    N->>X: {"t":"ola", maquina_id, hostname, so, versao, usuario, local, recursos, assinatura}
    alt assinatura ou versão inválida
        X-->>N: fecha com 4401
    else pareamento certo
        X->>U: trava o Nucleo
        U->>B: registrar_maquina(id, hostname, so, versao, local)
        U->>U: guarda ip, recursos e a fila de saída desta conexão
        U-->>P: Novidade::Maquina
        X->>N: {"t":"bemvindo","hora":agora,"sessao":... ou null}
    end
    loop a cada 2 s
        N->>X: {"t":"sinal","resumo":{usuario, em_sessao, auxiliar, fila, agente}}
    end
```

Uma conexão nova com o mesmo `maquina_id` troca a fila de saída da máquina; a thread da conexão
antiga percebe que a fila mudou e se encerra.

## 2. Ciclo de uma avaliação (UC05, UC07, UC10, UC17)

```mermaid
sequenceDiagram
    autonumber
    actor Pr as Professor
    participant P as Painel (Estado + AoVivo)
    participant C as Central
    participant B as Banco
    participant N as Núcleo (agente)
    participant D as Detectores
    participant Q as Fila em disco
    actor E as Estudante

    Pr->>P: abre o painel da avaliação
    P->>C: iniciar_sessao(NovaSessao)
    C->>B: criar_sessao() com limite = início + duração + 30 min
    C->>B: gravar_evento(sessao_iniciada)
    C->>N: {"t":"sessao","estado":"iniciada","sessao":{id, limite, politica, pausada}}
    N->>D: iniciar(Contexto)
    N->>C: {"t":"identificacao","matricula":usuário do Windows}
    C-->>N: {"t":"aluno","matricula","nome"}

    E->>D: abre um programa bloqueado
    D->>Q: processo_bloqueado (alerta)
    N->>C: {"t":"eventos","lote":[...]}
    C->>B: gravar_evento() encadeia o hash
    C-->>N: {"t":"recebido","ids":[...]}
    N->>Q: confirmar(ids)
    C-->>P: Novidade::Evento e Novidade::Maquina
    P-->>Pr: máquina crítica na planta

    Pr->>P: marcar como visto
    P->>C: marcar_vistos(maquina)

    Pr->>P: Encerrar (confirmado)
    P->>C: encerrar_sessao()
    C->>B: gravar_evento(sessao_encerrada) e fim
    C->>N: {"t":"sessao","estado":"encerrada"}
    N->>D: parar()
    C-->>P: Novidade::Sessao(None)
    P-->>Pr: resumo da avaliação
```

## 3. Pausa, retomada e mais tempo (UC23, UC24)

```mermaid
sequenceDiagram
    autonumber
    actor Pr as Professor
    participant P as Painel
    participant C as Central
    participant N as Núcleo (agente)
    participant A as App do aluno

    Pr->>P: Pausar
    P->>C: pausar()
    C->>C: pausada_em = agora, evento sessao_pausada
    C->>N: sessao com estado "iniciada" e pausada true
    opt [previsto]
        N->>A: bloquear_tela com "Avaliação pausada"
    end
    Note over N: os detectores continuam ligados

    Pr->>P: +10 min
    P->>C: mais_tempo(10)
    C->>C: duracao_min += 10, limite += 600 s, evento tempo_adicionado
    C->>N: sessao com o limite novo
    N->>N: troca o limite sem reiniciar os detectores

    Pr->>P: Retomar
    P->>C: retomar()
    C->>C: limite += tempo pausado, evento sessao_retomada
    C->>N: sessao com pausada false
    opt [previsto]
        N->>A: libera a tela
    end
```

## 4. Comando do professor (UC11, UC12, UC27, UC28)

```mermaid
sequenceDiagram
    autonumber
    actor Pr as Professor
    participant P as Painel (thread da tela)
    participant T as Thread de fundo (AoVivo)
    participant C as Central
    participant N as Núcleo (agente)

    Pr->>P: Processos (ou captura, abas, encerrar)
    P->>T: em_segundo_plano(tarefa)
    T->>C: listar_processos(maquina)
    C->>C: comando(): sessão ativa, máquina conectada, recurso em ola.recursos
    alt fora da avaliação, desconectada ou sem o recurso
        C-->>T: ok false com o motivo
    else
        C->>C: pendentes[id] = quem espera
        C->>N: {"t":"comando","id":X,"acao":"processos"}
        N-->>C: {"t":"resposta","id":X,"ok":true,"processos":[...]}
        C-->>T: resposta (até 15 s, senão "não respondeu a tempo")
    end
    T-->>P: Resposta::Processos
    P-->>Pr: lista nos detalhes da máquina
```

A thread da tela nunca espera o agente: a resposta entra numa fila e é recolhida no temporizador do
painel.

## 5. Canal entre o núcleo e o app do aluno (UC06, UC29, UC31) [previsto]

```mermaid
sequenceDiagram
    autonumber
    actor E as Estudante
    participant A as App do aluno
    participant S as atalaia-sessao (biblioteca)
    participant N as Núcleo (agente)
    participant C as Central

    N->>S: abre o app na sessão do estudante e confere o executável
    S->>N: conecta ao canal nomeado
    N->>S: {"t":"sessao", estado, disciplina, turma, professor, inicio, limite}
    N->>S: {"t":"aluno","matricula","nome"}
    A->>S: proxima()
    S-->>A: ParaTela::Aluno
    A-->>E: "Você é Fulano?" e o aviso de monitoramento
    E->>A: Estou ciente
    A->>S: enviar(DoAluno::Ciente)
    S->>N: {"t":"ciente"}
    N->>C: evento aviso_aceito
    E->>A: Chamar professor
    A->>S: enviar(DoAluno::Chamar)
    S->>N: {"t":"chamar"}
    N->>C: evento chamado
    C->>N: comando chamado_atendido
    N->>S: {"t":"chamado_atendido"}
    S-->>A: ParaTela::ChamadoAtendido
    E->>A: Terminei
    A->>S: enviar(DoAluno::Terminei)
    S->>N: {"t":"terminei"}
    N->>C: evento entrega
```

## 6. Queda de rede e entrega atrasada (UC15, UC16)

```mermaid
sequenceDiagram
    autonumber
    actor E as Estudante
    participant N as Núcleo
    participant Q as Fila em disco
    participant C as Central
    participant V as vigia da central (1 s)

    E->>N: tira o cabo de rede
    V->>C: último sinal há mais de 7 s
    C->>C: marcar_desconectada(): evento desconectada (alerta)
    Note over N: 6 s sem resposta: conexão dada como morta
    N->>Q: painel_inacessivel (aviso)
    E->>N: abre um site bloqueado
    N->>Q: site_bloqueado (hora original)
    E->>N: recoloca o cabo
    N->>C: desafio, ola, bemvindo
    C->>C: evento reconectou (tempo fora do ar)
    N->>Q: painel_reencontrado
    loop até esvaziar a fila
        N->>C: eventos (lote de até 100)
        C->>C: grava com ts original e ts_recebido = agora
        C-->>N: recebido (ids)
        N->>Q: confirmar(ids)
    end
```

## 7. Núcleo encerrado à força (UC14)

```mermaid
sequenceDiagram
    autonumber
    actor A as Administrador mal-intencionado
    participant N as Núcleo
    participant V as Vigia
    participant W as Gerenciador de serviços
    participant Q as Fila em disco
    participant C as Central

    A->>N: taskkill /F
    C->>C: conexão caiu: desconectada (alerta)
    loop a cada volta
        V->>V: lê o pulso do núcleo e o estado do serviço
    end
    V->>W: serviço parado: iniciar AtalaiaNucleo
    V->>Q: agente_caiu (alerta)
    V->>C: conecta com o mesmo maquina_id e local, recursos vazio
    W->>N: inicia o núcleo
    N->>Q: agente_retomado (segundos, motivo)
    N->>C: conecta, e a conexão do vigia se encerra
    C->>C: reconectou (tempo fora do ar)
```

## Estados da máquina na central

```mermaid
stateDiagram-v2
    [*] --> Desconectada : máquina cadastrada
    Desconectada --> Normal : ola aceito
    Desconectada --> Alerta : ola aceito com alerta não visto
    Normal --> Alerta : evento com gravidade alerta
    Alerta --> Normal : professor marca como visto
    Normal --> Desconectada : 7 s sem sinal ou conexão caiu
    Alerta --> Desconectada : 7 s sem sinal ou conexão caiu
    Desconectada --> [*] : professor remove da sala
```

São as três situações do requisito 3.2 d (`Situacao` em `crates/central`). No painel, `alerta`
aparece como **Crítico**; avisos e infos não mudam a situação.

## Estados da sessão

```mermaid
stateDiagram-v2
    [*] --> EmAndamento : iniciar_sessao
    state EmAndamento {
        [*] --> Rodando
        Rodando --> Pausada : pausar
        Pausada --> Rodando : retomar (limite += pausa)
        Rodando --> Rodando : mais_tempo, regras alteradas
        Pausada --> Pausada : mais_tempo, regras alteradas
    }
    EmAndamento --> Encerrada : professor encerra
    Rodando --> Encerrada : prazo máximo (só rodando)
    Encerrada --> [*]
```

A pausa fica em `sessoes.pausada_em`; o `estado` que vai ao agente continua `iniciada`.

## Estados do agente

```mermaid
stateDiagram-v2
    [*] --> Ocioso : serviço iniciado sem sessão em disco
    [*] --> Retomando : sessão em disco ainda no prazo
    Ocioso --> Monitorando : sessão iniciada
    Retomando --> Monitorando : agente_retomado
    Monitorando --> Monitorando : regras ou limite novos
    Monitorando --> Ocioso : sessão encerrada
    Monitorando --> Ocioso : prazo máximo atingido
    Monitorando --> Parando : parada pedida pelo administrador
    Ocioso --> Parando : parada pedida pelo administrador
    Parando --> [*] : agente_parando e despedida

    state Monitorando {
        [*] --> ComPainel
        ComPainel --> SemPainel : 6 s sem resposta
        SemPainel --> ComPainel : bemvindo
        --
        [*] --> Liberado
        Liberado --> TelaCoberta : pausada true (previsto)
        TelaCoberta --> Liberado : pausada false (previsto)
    }
```

Os dois estados paralelos de **Monitorando** são independentes: a conexão com a central e a tela do
aluno. Em **Ocioso** há só a conexão: sem sessão ETW, sem detectores, sem app do aluno.

## Ciclo de vida de um evento

```mermaid
stateDiagram-v2
    [*] --> NaFila : Emissor grava o arquivo
    NaFila --> Enviado : canal manda o lote
    Enviado --> NaFila : conexão caiu antes do recebido
    Enviado --> Gravado : dentro da janela da sessão
    Enviado --> Descartado : fora da janela, gravidade inválida ou sessão desconhecida
    Gravado --> Confirmado : recebido
    Descartado --> Confirmado : recebido (sai da fila mesmo assim)
    Confirmado --> [*] : agente apaga o arquivo
    NaFila --> [*] : fila acima de 20 000 (os mais antigos saem)
```

Um evento reenviado depois de gravado não duplica: o `id` é único no banco.
