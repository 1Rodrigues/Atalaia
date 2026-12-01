# Diagramas de sequência e estados

Fluxos da mesa, central, agente e app do aluno. Os diagramas resumem o comportamento e omitem campos de mensagens e detalhes de threads. Os [casos de uso](casos-de-uso.md) descrevem os atores; o [README](../README.md#requisitos-e-limites-da-versão) registra plataformas, evidências e limitações.

## Conexão do agente · UC02, UC03

```mermaid
sequenceDiagram
    autonumber
    participant A as Agente
    participant F as Descoberta UDP
    participant C as Central
    participant P as Painel
    A->>F: Consulta com nonce na porta 48555
    F-->>A: Porta da central e resposta autenticada
    A->>C: Conexão TLS e WebSocket
    Note over A,C: Agente confere o certificado da mesa
    C->>A: Desafio de autenticação
    A->>C: Identificação, recursos e assinatura
    alt Autenticação aceita
        C-->>A: Boas-vindas e sessão atual
        C-->>P: Máquina conectada
        loop Enquanto conectado
            A->>C: Sinal de vida
        end
    else Autenticação recusada
        C-->>A: Encerra conexão
    end
```

Fontes: [canal do agente](../agente/src/canal.rs), [farol](../crates/central/src/farol.rs) e [conexão da central](../crates/central/src/conexao.rs). A instalação fornece a chave do laboratório antes desse fluxo.

## Início e identificação · UC05, UC06

```mermaid
sequenceDiagram
    autonumber
    actor P as Professor
    participant C as Painel e central
    participant N as Núcleo do agente
    participant A as App do aluno
    actor E as Estudante
    P->>C: Iniciar avaliação com turma e regras
    C->>C: Registrar sessão
    C->>N: Sessão e política
    N->>N: Aplicar política e iniciar detectores
    N->>A: Abrir app e transmitir sessão pelo canal local
    A-->>E: Identificação e aviso de monitoramento
    E->>A: Informar ou confirmar matrícula
    A->>N: Identificação
    N->>C: Solicitar participação
    alt Participação aceita
        C-->>N: Identificação aceita
        N-->>A: Dados do aluno
        E->>A: Estou ciente
        A->>N: Ciência do aviso
        N->>C: Registrar ciência
    else Matrícula em uso ou retorno sujeito a autorização
        C-->>N: Recusa ou espera com motivo
        N-->>A: Mostrar motivo
        C-->>P: Participação ou pedido de retorno
    end
```

Ciência e identificação são registradas separadamente do início dos detectores. O nome informado pelo aluno não autentica, por si só, sua identidade. Fontes: [núcleo](../agente/src/nucleo.rs), [participação](../crates/central/src/central/participacao.rs) e [mensagens do app](../agente/sessao/src/mensagens.rs).

## Ocorrência, desconexão e reenvio · UC07, UC09, UC15, UC16

```mermaid
sequenceDiagram
    autonumber
    participant D as Detector
    participant A as Agente e fila local
    participant C as Central
    participant B as SQLite
    participant P as Painel
    D->>A: Ocorrência com horário original
    alt Conexão disponível
        A->>C: Lote de eventos
    else Sem conexão
        A->>A: Conservar eventos na fila limitada
        C-->>P: Máquina desconectada após perda de sinal
        A->>C: Reconectar e reenviar lote
    end
    C->>C: Validar evento e limites da sessão
    alt Evento aceito
        C->>B: Gravar com identificação e hash encadeado
        C-->>P: Atualizar ocorrências e situação
    else Evento fora dos critérios de aceitação
        C->>C: Descartar evento
    end
    C-->>A: Confirmar IDs processados
    A->>A: Remover IDs confirmados da fila
```

A confirmação pode incluir eventos descartados. A fila é limitada e não garante retenção indefinida. Fontes: [fila](../agente/src/fila.rs), [conexão](../crates/central/src/conexao.rs) e [banco](../crates/central/src/banco.rs).

## Captura sob demanda · UC11

```mermaid
sequenceDiagram
    autonumber
    actor P as Professor
    participant I as Painel
    participant C as Central
    participant A as Agente Windows
    participant S as Sessão do estudante
    actor E as Estudante
    P->>I: Solicitar captura da máquina
    I->>C: Executar pedido em segundo plano
    C->>C: Conferir sessão, conexão e recurso anunciado
    alt Comando permitido
        C->>A: Comando de captura com identificador
        A->>S: Capturar tela
        S->>S: Guardar imagem apenas em memória
        S-->>E: Mostrar prévia da imagem inicial
        alt Aluno autoriza em até 45 segundos e avaliação continua
            E->>S: Enviar esta imagem
            S-->>A: Mesma imagem autorizada
        else Recusa, expiração ou fim da avaliação
            S->>S: Descartar imagem
            S-->>A: Resposta sem imagem
        end
        A-->>C: Resposta do comando
        C-->>I: Resultado
        I-->>P: Exibir captura ou erro
    else Comando indisponível
        C-->>I: Motivo da recusa
        I-->>P: Informar motivo
    end
```

É uma captura pontual da tela do aluno, não transmissão da tela do professor. A imagem pode incluir conteúdo pessoal visível. Fontes: [AoVivo](../crates/professor/src/ao_vivo.rs) e [captura Windows](../agente/sessao/src/windows/tela.rs).

## Estados da máquina

```mermaid
stateDiagram-v2
    [*] --> Desconectada
    Desconectada --> Normal: Conexão aceita sem alertas não vistos
    Desconectada --> Alerta: Conexão aceita com alerta não visto
    Normal --> Alerta: Nova ocorrência de alerta
    Alerta --> Normal: Alertas marcados como vistos
    Normal --> Desconectada: Conexão caiu ou mais de 7 s sem sinal
    Alerta --> Desconectada: Conexão caiu ou mais de 7 s sem sinal
```

Marcar como visto muda a apresentação, sem apagar o registro. A perda de sinal não distingue imediatamente rede interrompida, travamento e desligamento abrupto.

## Estados da avaliação

```mermaid
stateDiagram-v2
    [*] --> EmAndamento: Professor inicia
    EmAndamento --> Pausada: Professor pausa
    Pausada --> EmAndamento: Professor retoma
    EmAndamento --> Encerrada: Encerramento ou prazo máximo
    Pausada --> Encerrada: Professor encerra
    Encerrada --> [*]
```

Durante a pausa, os detectores continuam ativos. Ao retomar, o prazo é ajustado pelo tempo pausado. Encerrar a avaliação interrompe os detectores associados à sessão, mas o agente mantém a conexão e o sinal de vida técnico, sem a identificação do usuário fora da avaliação. Fontes: [central](../crates/central/src/central.rs) e [núcleo](../agente/src/nucleo.rs).
