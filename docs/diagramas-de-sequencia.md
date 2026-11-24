# Diagramas de sequência e de estados

Comportamento do Atalaia nos fluxos principais. A estrutura (classes e tabelas) está em
[`diagrama-de-classes.md`](diagrama-de-classes.md), e os casos de uso que estes fluxos realizam
estão em [`casos-de-uso-expandidos.md`](casos-de-uso-expandidos.md). O formato exato das
mensagens está em [`arquitetura.md`](arquitetura.md#protocolo-agente--painel) e
[`protocolo.md`](protocolo.md).

## 1. Conexão e pareamento (UC02, UC03)

```mermaid
sequenceDiagram
    autonumber
    participant N as Núcleo (agente)
    participant F as Farol (painel, UDP 48555)
    participant C as Central (painel, WSS 8443)
    participant B as Banco
    participant T as Tela do professor

    N->>F: broadcast {"q":"onde","nonce":N}
    F-->>N: porta + HMAC(segredo, N|porta)
    Note over N: resposta sem assinatura válida é ignorada
    N->>C: abre TLS
    Note over N: confere a impressão digital do certificado
    C->>N: {"t":"desafio","nonce":D,"v":1}
    N->>C: {"t":"ola", maquina_id, hostname, so, versao, usuario, assinatura}
    Note over C: validar_ola() e HMAC(segredo, D|maquina_id)<br/>prazo de 5 s para o ola
    C->>B: registrar_maquina()
    C->>N: {"t":"bemvindo","hora":agora,"sessao":... ou null}
    Note over N: mede o desvio entre o relógio local e o do painel
    C->>T: {"t":"maquina", ...} (cartão aparece como normal)
    loop a cada 2 s
        N->>C: {"t":"sinal","resumo":{usuario, em_sessao, auxiliar, fila, agente}}
    end
```

Caminhos de recusa: certificado diferente (o agente registra `painel_falso`), `ola` inválido
(fecha com 4400), assinatura errada (4401), mais de 64 conexões esperando o `ola` (503).

## 2. Ciclo de uma avaliação (UC05, UC07, UC10, UC17)

```mermaid
sequenceDiagram
    autonumber
    actor P as Professor
    participant T as Tela (app.js)
    participant C as Central
    participant B as Banco
    participant N as Núcleo
    participant D as Detectores
    participant Q as Fila em disco
    actor E as Estudante

    P->>T: Iniciar avaliação (nome, duração, regras)
    T->>C: POST /api/sessao/iniciar
    C->>B: criar_sessao() com limite = início + duração + 30 min
    C->>B: gravar_evento(sessao_iniciada)
    C->>N: {"t":"sessao","estado":"iniciada","sessao":{id, limite, politica}}
    N->>D: iniciar(Contexto) para cada detector
    N-->>E: auxiliar mostra o aviso e a faixa
    N->>C: {"t":"identificacao","matricula":usuário do Windows}

    E->>D: abre o navegador
    D->>Q: processo_bloqueado (alerta)
    Q->>N: novidade
    N->>C: {"t":"eventos","lote":[...]}
    C->>C: balde, validar_evento(), janela da sessão
    C->>B: gravar_evento() encadeia o hash
    C->>N: {"t":"recebido","ids":[...]}
    N->>Q: confirmar(ids) apaga os arquivos
    C->>T: evento + máquina em alerta
    T-->>P: balão, som, cartão vermelho

    P->>T: abre a máquina, marca como visto
    T->>C: POST /api/maquinas/{id}/visto
    C->>B: marcar_vistos() em tabela separada

    P->>T: Encerrar avaliação
    T->>C: POST /api/sessao/encerrar
    C->>B: gravar_evento(sessao_encerrada)
    C->>B: encerrar_sessao() e lacre()
    C->>N: {"t":"sessao","estado":"encerrada"}
    N->>D: parar()
    N->>Q: monitoramento_encerrado
    C-->>T: hash_final + total_eventos
    T-->>P: janela do lacre e relatórios
```

## 3. Queda de rede e entrega atrasada (UC15, UC16)

```mermaid
sequenceDiagram
    autonumber
    actor E as Estudante
    participant N as Núcleo
    participant Q as Fila em disco
    participant C as Central
    participant R as Ronda do painel (1 s)

    E->>N: tira o cabo de rede
    R->>C: último sinal há mais de 7 s
    C->>C: desconectada (alerta), guarda caiu_em
    Note over N: 6 s sem resposta: conexão dada como morta
    N->>Q: painel_inacessivel (aviso)
    E->>N: abre chatgpt.com no celular roteado
    N->>Q: interface_rede, site_bloqueado (hora original)
    E->>N: recoloca o cabo
    N->>C: desafio, ola, bemvindo
    N->>Q: painel_reencontrado (segundos sem contato)
    C->>C: reconectou (tempo fora do ar)
    loop até esvaziar a fila
        N->>C: eventos (lote de até 100)
        C->>C: grava com ts original e ts_recebido = agora
        C->>N: recebido (ids)
        N->>Q: confirmar(ids)
    end
```

Se a sessão já tiver acabado quando a máquina voltar, o painel aceita a entrega por mais 30 min,
só de quem participou, com a marca `chegou_apos_fim`.

## 4. Comando do professor (UC11, UC12)

```mermaid
sequenceDiagram
    autonumber
    actor P as Professor
    participant T as Tela
    participant C as Central
    participant N as Núcleo
    participant A as Auxiliar (sessão do estudante)

    P->>T: Capturar tela
    T->>T: botão em "Aguarde..."
    T->>C: POST /api/maquinas/{id}/captura
    alt fora da avaliação ou captura desligada
        C-->>T: ok false (sem falar com o agente)
    else
        C->>C: pendentes[id do comando] = (máquina, futuro)
        C->>N: {"t":"comando","id":X,"acao":"captura"}
        alt agente Python
            N->>A: pede a imagem
            A-->>N: JPEG reduzido
            N->>C: {"t":"resposta","id":X,"ok":true,"imagem":base64}
            C->>C: confere base64, FF D8 FF e 8 MB
            C->>C: grava capturas/sessão/uuid.jpg e o evento captura_tela
        else agente Rust
            N->>C: {"t":"resposta","id":X,"ok":false,"erro":"captura de tela não é feita por este agente"}
            C->>C: registra a tentativa que falhou
        end
        C-->>T: resultado
    end
    T-->>P: miniatura no histórico, ou erro no rodapé
```

A resposta só vale se vier da máquina que recebeu o comando. Sem resposta em 15 s, o painel
desiste e registra a falha.

## 5. Núcleo encerrado à força (UC14)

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
    V->>C: conecta com o mesmo maquina_id (vigia_no_lugar_do_nucleo)
    V->>C: entrega a fila
    W->>N: inicia o núcleo
    N->>N: lê sessão e pulso em disco
    N->>Q: agente_retomado (segundos, motivo)
    N->>C: conecta e substitui a linha do vigia (conexao_substituida)
    C->>C: reconectou (tempo fora do ar)
```

Se o núcleo estiver "rodando" mas com o pulso parado há mais de 4 s, o vigia o retoma e registra
`agente_suspenso`. Depois de 20 s sem pulso, encerra o núcleo para o Windows subir outro.

## Estados da máquina no painel

```mermaid
stateDiagram-v2
    [*] --> Desconectada : máquina cadastrada
    Desconectada --> Normal : ola aceito
    Desconectada --> EmAlerta : ola aceito com alerta não visto
    Normal --> EmAlerta : evento com gravidade alerta
    EmAlerta --> EmAlerta : novo alerta
    EmAlerta --> Normal : professor marca como visto
    Normal --> Desconectada : 7 s sem sinal ou conexão caiu
    EmAlerta --> Desconectada : 7 s sem sinal ou conexão caiu
    Desconectada --> [*] : professor remove da sala

    note right of EmAlerta
        avisos e infos não mudam a situação
    end note
    note left of Desconectada
        durante a avaliação a queda
        gera o alerta desconectada
    end note
```

As três situações são as do requisito 3.2 d. `Maquina.situacao()` devolve `desconectada` se não
há conexão, `alerta` se há alertas não vistos e `normal` no resto. Ao iniciar ou encerrar a
avaliação os contadores são zerados.

## Estados do agente

```mermaid
stateDiagram-v2
    [*] --> Ocioso : serviço iniciado sem sessão em disco
    [*] --> Retomando : sessão em disco ainda no prazo
    Ocioso --> Monitorando : sessão iniciada pelo painel
    Retomando --> Monitorando : agente_retomado
    Monitorando --> Monitorando : regras alteradas
    Monitorando --> Ocioso : sessão encerrada pelo painel
    Monitorando --> Ocioso : prazo máximo atingido
    Monitorando --> Parando : parada pedida pelo administrador
    Ocioso --> Parando : parada pedida pelo administrador
    Parando --> [*] : agente_parando e despedida

    state Monitorando {
        [*] --> ComPainel
        ComPainel --> SemPainel : 6 s sem resposta
        SemPainel --> ComPainel : bemvindo
    }
```

Em **Ocioso** há só a conexão com o painel: sem sessão ETW, sem detectores, sem auxiliar. Em
**SemPainel** os detectores continuam e os eventos esperam na fila.

## Ciclo de vida de um evento

```mermaid
stateDiagram-v2
    [*] --> NaFila : Emissor grava o arquivo
    NaFila --> Enviado : canal manda o lote
    Enviado --> NaFila : conexão caiu antes do recebido
    Enviado --> NaFila : acima do limite de taxa (não confirmado)
    Enviado --> Gravado : validado e dentro da janela
    Enviado --> Descartado : inválido, fora da janela ou sessão desconhecida
    Gravado --> Confirmado : recebido
    Descartado --> Confirmado : recebido (sai da fila mesmo assim)
    Confirmado --> [*] : agente apaga o arquivo
    NaFila --> [*] : fila acima de 20 000 (os mais antigos saem)
```

Um evento reenviado depois de gravado não duplica: o painel ignora `id` repetido e confirma de
novo.
