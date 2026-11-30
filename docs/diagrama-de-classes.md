# Diagrama de classes e modelo de dados

Estrutura estática do Atalaia na integração: componentes, a central (`crates/central`), a ligação
do painel do professor com ela (`crates/professor/src/ao_vivo.rs`), o agente (`agente/`) e as tabelas
do banco da central. Os diagramas de classes, de componentes e o modelo de dados estão em Mermaid, que
o GitHub desenha na página. O comportamento (quem chama quem, em que ordem) está em
[`diagramas-de-sequencia.md`](diagramas-de-sequencia.md).

Convenções usadas nos diagramas:

- **Rust não tem herança.** As relações de "é um" são implementações de *traits* (`Ouvinte`,
  `Detector`), desenhadas como realização (tracejado com triângulo).
- **Módulos de funções** (`cadeia`, `pareamento`, `politica`, `farol`, `conexao`) aparecem como
  classes com o estereótipo `«módulo»`, porque é assim que os outros tipos os usam.
- **Tipos genéricos foram encurtados.** `Mutex~Nucleo~` é `Mutex<Nucleo>`; `Arc~Interno~` é
  `Arc<Interno>`. Quando importa, o tipo completo está no texto.
- Visibilidade: `+` público, `-` privado ao módulo; sem sinal, visível só dentro do crate (`pub(crate)`).

## Componentes

```mermaid
flowchart LR
    subgraph prof["Computador do professor"]
        subgraph app["atalaia (app Slint do professor)"]
            tela["Telas Slint<br/>ui/ e crates/professor/ui"]
            estado["Estado + Sala<br/>(atalaia-core)"]
            aovivo["AoVivo"]
            subgraph central["atalaia-central"]
                api["Central"]
                escuta["escuta TLS<br/>0.0.0.0:8443 /agente"]
                farol["farol UDP 48555"]
                vigia_c["vigia (ronda 1 s)"]
                banco[("atalaia.db<br/>SQLite")]
            end
        end
    end
    subgraph lab["Cada computador do laboratório"]
        subgraph svc["Serviços do Windows (SYSTEM)"]
            nucleo["AtalaiaNucleo"]
            vigia_a["AtalaiaVigia"]
            fila[("fila/<br/>um arquivo por evento")]
        end
        aluno["atalaia-aluno<br/>(app Slint, sessão do estudante)"]
        sessao["atalaia-sessao<br/>(biblioteca, prevista)"]
        etw["ETW do Windows"]
    end

    tela <--> estado
    estado <--> aovivo
    aovivo -- "métodos e novidades" --> api
    api --> banco
    escuta --> api
    vigia_c --> api
    nucleo -- "broadcast {q: onde}" --> farol
    nucleo <== "TLS + HMAC" ==> escuta
    vigia_a -. "só com o núcleo fora" .-> escuta
    nucleo <--> fila
    vigia_a <--> fila
    nucleo <-- "canal nomeado (JSON por linha)" --> sessao
    sessao --- aluno
    etw --> nucleo
    vigia_a -. "pulso + estado do serviço" .- nucleo
```

O app do professor liga a central ao abrir. Na versão de demonstração (`--features demonstracao`),
com `ATALAIA_SIMULADO=1` a central não é ligada e a sala vem do simulador (`Sala::passo()`). O auxiliar Win32 (`agente/src/win/auxiliar.rs`)
ainda faz o papel do app do aluno até a biblioteca `atalaia-sessao` ficar pronta.

## Central (`crates/central`)

```mermaid
classDiagram
    direction LR

    class Central {
        -Arc~Interno~ interno
        -Mutex~Receiver~ novidades
        -PathBuf pasta
        -String impressao
        -u16 porta
        +iniciar(cfg) Result~Central~
        +codigo_pareamento() String
        +novidades() Vec~Novidade~
        +maquinas() Vec~MaquinaPublica~
        +sessao() Option~Sessao~
        +iniciar_sessao(nova) Result~Sessao~
        +pausar() Result
        +retomar() Result
        +mais_tempo(minutos) Result
        +encerrar_sessao() Result
        +atualizar_politica(nova) Result~Value~
        +comando(maquina, acao, extra, espera) Value
        +capturar_tela(maquina) Result~PathBuf~
        +listar_processos(maquina) Value
        +encerrar_processo(maquina, pid) Value
        +abas(maquina) Value
        +fechar_aba(maquina, pid, titulo) Value
        +enviar_mensagem(alvos, texto, de) usize
        +bloquear_telas(alvos, bloquear, texto) usize
        +chamado_atendido(maquina)
        +marcar_vistos(maquina) Result
        +identificar(maquina, matricula, nome) Result
        +mover(maquina, local) Result
        +apelidar(maquina, apelido) Result
        +esquecer(maquina) Result
        +verificar_integridade(sessao) Result~Integridade~
        +parar()
    }

    class Configuracao {
        +PathBuf pasta
        +u16 porta_agentes
        +Option~u16~ porta_descoberta
    }

    class Interno {
        Mutex~Nucleo~ nucleo
        String token
        Arc~AtomicBool~ parar
        Arc~ServerConfig~ tls
    }

    class Nucleo {
        Banco banco
        HashMap maquinas
        Option~Sessao~ sessao
        HashMap pendentes
        -Sender~Novidade~ avisar
        registrar(maquina, tipo, gravidade, descricao, detalhes)
        receber_eventos(maquina, lote) Vec~String~
        conferir_matricula(maquina, matricula, nome) String
        marcar_desconectada(maquina, descricao)
        enviar(maquina, mensagem) bool
        emitir_maquina(maquina)
    }

    class Maquina {
        MaquinaSalva salva
        Option~String~ ip
        Option~Sender~ saida
        u64 conexao
        bool conectada
        Instant ultimo_sinal
        Value resumo
        Vec~String~ recursos
        u32 alertas_pendentes
    }

    class MaquinaPublica {
        +String id
        +String hostname
        +Option local
        +bool conectada
        +Situacao situacao
        +Option janela
        +Vec~String~ recursos
        +u32 alertas_pendentes
        +Option~Participante~ participante
    }

    class Situacao {
        <<enum>>
        Normal
        Alerta
        Desconectada
    }

    class Novidade {
        <<enum>>
        Maquina
        Evento
        Sessao
        Esquecida
    }

    class NovaSessao {
        +String nome
        +String turma
        +String professor
        +u32 duracao_min
        +Value politica
        +BTreeMap lista
    }

    class Banco {
        -Connection db
        -HashMap ultimo_hash
        +abrir(arquivo) Result~Banco~
        +token() Result~String~
        +registrar_maquina(id, hostname, so, versao, local)
        +mover(id, local)
        +criar_sessao(...) Result~Sessao~
        +atualizar_sessao(sessao)
        +encerrar_sessao(id) Result~f64~
        +identificar(sessao, maquina, matricula, nome, usuario)
        +gravar_evento(evento, maquina) Result
        +eventos(sessao, maquina) Result
        +marcar_vistos(sessao, maquina) Result
        +verificar_integridade(sessao) Result~Integridade~
        +gravar_captura(sessao, maquina, arquivo) Result
    }

    class Sessao {
        +String id
        +String nome
        +f64 inicio
        +Option~f64~ fim
        +f64 limite
        +u32 duracao_min
        +Value politica
        +BTreeMap lista
        +Option~f64~ pausada_em
        +para_agente() Value
    }

    class Evento {
        +i64 seq
        +String id
        +String sessao_id
        +String maquina_id
        +f64 ts
        +f64 ts_recebido
        +String tipo
        +String gravidade
        +String descricao
        +Value detalhes
        +String hash
        +Option~f64~ visto
    }

    class Integridade {
        +bool integro
        +usize total
        +Option~i64~ falha_em
        +String hash_final
    }

    class Certificado {
        +garantir(pasta) Result~Certificado~
        +impressao_digital() String
        +configuracao_tls() Result
    }

    class conexao {
        <<módulo>>
        +atender(interno, tcp, origem)
        -apertar_maos(interno, ws, origem)
        -tratar(nucleo, maquina, dados)
    }

    class cadeia {
        <<módulo>>
        +forma_canonica(registro) String
        +calcular_hash(anterior, registro) String
        +verificar(registros) Result
    }

    class farol {
        <<módulo>>
        +ligar(token, porta_agentes, porta, parar)
    }

    Central *-- Interno
    Central ..> Configuracao : iniciar()
    Central ..> NovaSessao : iniciar_sessao()
    Central ..> Novidade : novidades()
    Central ..> MaquinaPublica : maquinas()
    Central ..> Certificado
    Central ..> farol : liga
    Interno *-- Nucleo
    Nucleo *-- Banco
    Nucleo "1" *-- "0..*" Maquina : maquinas
    Nucleo "1" o-- "0..1" Sessao : sessao
    Nucleo ..> Novidade : avisar
    MaquinaPublica *-- Situacao
    conexao ..> Interno : uma thread por agente
    Banco ..> cadeia
    Banco ..> Sessao
    Banco ..> Evento
    Banco ..> Integridade
```

| Tipo | Responsabilidade | Não faz |
|---|---|---|
| `Central` | Fachada que o painel usa: sessões, regras, comandos, consultas. Liga a escuta, o farol e a vigia em threads | Desenhar a tela |
| `Interno` | O que as threads compartilham: o `Nucleo` sob um `Mutex`, o token, a configuração TLS e o sinal de parada | — |
| `Nucleo` | Estado vivo: máquinas, sessão, comandos pendentes. Aplica as regras de aceitação de eventos e publica as `Novidade`s | Acesso direto ao SQLite (usa o `Banco`) |
| `Maquina` / `MaquinaPublica` | Ficha viva de uma máquina (fila de saída, último sinal, recursos) e o retrato dela para o painel | — |
| `conexao` | Uma thread por agente: aperto de mão, mensagens recebidas e fila de saída | — |
| `Banco` | SQLite, cadeia de hash e conferência; completa um banco do painel Python com as colunas novas | Validar o protocolo |

Pontos do desenho:

- **A tela nunca espera o agente.** `Central::comando` bloqueia até a resposta (até 15 s na
  captura), então o painel o chama em outra thread (`AoVivo::em_segundo_plano`) e recolhe a
  resposta no temporizador.
- **Novidades por canal.** O `Nucleo` publica cada mudança num `mpsc`; o painel recolhe tudo com
  `Central::novidades()` a cada tique e traduz para a `Sala`.
- **Comando só para quem sabe.** A central confere `ola.recursos` antes de mandar um comando; sem o
  recurso, responde "o agente desta máquina ainda não faz isso" sem falar com a máquina.

## Painel do professor ligado à central (`crates/professor`)

```mermaid
classDiagram
    direction LR

    class Estado {
        -Option~Sala~ sala
        -Option~AoVivo~ ao_vivo
        -ao_vivo_tique()
    }

    class AoVivo {
        +Arc~Central~ central
        -HashMap assento_de
        -HashSet no_lugar
        -Sender~Resposta~ entrada
        -Receiver~Resposta~ respostas
        -Option~Value~ politica_enviada
        +ligar() Result~AoVivo~
        +abrir(sala)
        +recolher(sala) Vec~u64~
        +iniciar(sala, professor) Result
        +sincronizar_regras(sala)
        +pedir_processos(assento)
        +pedir_abas(assento)
        +pedir_captura(assento)
        +pedir_encerrar(assento, pid, nome)
        +sabe(maquina, recurso) bool
        +respostas() Vec~Resposta~
    }

    class Resposta {
        <<enum>>
        Processos
        Abas
        Captura
        Encerrar
    }

    class Sala {
        <<atalaia-core>>
        +Turma turma
        +Laboratorio lab
        +Vec~Maquina~ maquinas
        +Vec~Evento~ eventos
        +FaseSessao fase
        +Vec~String~ sites_permitidos
        +Vec~RegraPrograma~ programas
        +Detectar detectar
        +passo() Vec~u64~
    }

    class Central {
        <<atalaia-central>>
    }

    Estado *-- Sala
    Estado *-- AoVivo
    AoVivo o-- Central
    AoVivo ..> Resposta
    AoVivo ..> Sala : traduz novidades
```

A `Sala` continua sendo o modelo da tela. `AoVivo` traduz o que a central manda (máquinas, eventos,
sessão) para a sala e repassa à central as ações do professor. `Sala::passo()` só é usado no modo
simulado.

## Agente (`agente/src`)

```mermaid
classDiagram
    direction TB

    class Nucleo {
        +Config cfg
        +Arc~Fila~ fila
        -Mutex~Ativa~ sessao
        -AtomicU64 desvio
        +novo(cfg) Arc~Nucleo~
        +rodar() Result
        +emitir(tipo, gravidade, descricao, detalhes)
        -aplicar_sessao(sessao)
        -ronda()
        -conferir_retomada()
        -conferir_prazo_e_usuario()
    }

    class Ativa {
        id: String
        limite: f64
        politica: PoliticaCompartilhada
        emissor: Emissor
        detectores: Vec~Detector~
    }

    class Ouvinte {
        <<trait>>
        +bemvindo(hora, sessao)
        +sessao(sessao)
        +comando(pedido) Value
        +caiu(tentou)
        +painel_falso(endereco)
        +resumo() Value
        +pendentes() Vec~Value~
        +apresentacao() Value
        +despedida() String
    }

    class Socorro {
        <<vigia>>
        local: Value
    }

    class Canal {
        -Config cfg
        -String maquina_id
        -Arc~Fila~ fila
        +novo(cfg, fila, parar) Result
        +rodar(ouvinte)
    }

    class Config {
        +String token
        +String impressao_digital
        +u16 porta
        +Option~String~ painel
        +String instalacao
        +Option~Local~ local
        +carregar() Result~Config~
        +maquina_id() String
        +local_valor() Value
    }

    class Local {
        +String laboratorio
        +u32 pc
        +das_opcoes(laboratorio, pc) Result
        +valor() Value
    }

    class Fila {
        +abrir(pasta) Fila
        +adicionar(evento) bool
        +lote(quantidade) Vec~Value~
        +confirmar(ids)
        +tamanho() usize
    }

    class Politica {
        +Vec processos
        +Vec dominios
        +Vec~String~ liberados
        +Internet internet
        +bool encerrar_processos
        +do_painel(valor) Politica
        +classificar_processo(...) Option
        +classificar_dominio(dominio) Veredito
    }

    class Detector {
        <<trait>>
        +nome() str
        +iniciar(contexto) Result
        +parar()
    }

    class EmThread
    class Emissor {
        +agora() f64
        +emitir(tipo, gravidade, descricao, detalhes)
        +emitir_espacado(chave, intervalo, ...)
    }

    class protocolo {
        <<módulo>>
        +recursos() Vec~str~
        +novo_evento(...) Value
    }

    Nucleo ..|> Ouvinte
    Socorro ..|> Ouvinte
    EmThread ..|> Detector
    Nucleo *-- Config
    Config o-- Local
    Nucleo o-- Fila
    Nucleo "1" *-- "0..1" Ativa
    Ativa *-- Emissor
    Ativa "1" *-- "0..*" Detector
    Ativa --> Politica
    Nucleo ..> Canal : cria e roda
    Nucleo ..> protocolo : recursos no ola
    Canal --> Ouvinte : avisa
    Canal o-- Fila : envia e confirma
    Emissor o-- Fila : grava
```

- **`Ouvinte` separa o canal da regra de negócio.** O `Canal` fala com a central (TLS, WebSocket,
  HMAC, reconexão, fila); o `Nucleo` decide o que fazer com a sessão e os comandos. O vigia usa o
  mesmo `Canal` com o `Socorro`, que manda o mesmo `local` e `recursos: []`.
- **`recursos` cresce com a implementação.** `protocolo::recursos()` só anuncia o que este agente já
  faz; a central e o painel escondem o resto.
- `PoliticaCompartilhada` é `Arc<RwLock<Arc<Politica>>>`: o professor muda as regras no meio da prova
  e os detectores pegam a cópia nova na próxima volta.

## Modelo de dados da central

O esquema é o do painel Python com colunas a mais, e um banco antigo é completado ao abrir
(`COLUNAS_NOVAS` em `crates/central/src/banco.rs`).

```mermaid
erDiagram
    config {
        TEXT chave PK
        TEXT valor "token, política padrão"
    }
    maquinas {
        TEXT id PK "maquina_id do agente"
        TEXT hostname
        TEXT so
        TEXT versao
        TEXT apelido
        TEXT laboratorio "novo"
        INTEGER pc "novo"
        INTEGER local_manual "novo: 1 = posto pelo professor"
        REAL primeiro_contato
        REAL ultimo_contato
    }
    sessoes {
        TEXT id PK
        TEXT nome
        TEXT turma
        TEXT professor
        REAL inicio
        REAL fim "NULL = em andamento"
        REAL limite "prazo máximo"
        INTEGER duracao_min "novo"
        REAL pausada_em "novo: NULL = rodando"
        TEXT politica "JSON"
        TEXT lista "JSON matrícula → nome"
    }
    participantes {
        TEXT sessao_id PK, FK
        TEXT maquina_id PK, FK
        TEXT matricula
        TEXT nome
        TEXT usuario_so
    }
    eventos {
        INTEGER seq PK "ordem de chegada"
        TEXT id UK "gerado no agente"
        TEXT sessao_id FK
        TEXT maquina_id FK "ou painel"
        REAL ts "quando aconteceu"
        REAL ts_recebido "quando chegou"
        TEXT tipo
        TEXT gravidade "info, aviso, alerta"
        TEXT descricao
        TEXT detalhes "JSON"
        TEXT hash_anterior
        TEXT hash
    }
    vistos {
        TEXT evento_id PK, FK
        REAL quando
    }
    capturas {
        TEXT id PK
        TEXT sessao_id FK
        TEXT maquina_id FK
        REAL ts
        TEXT arquivo
    }

    sessoes ||--o{ participantes : "tem"
    maquinas ||--o{ participantes : "participa"
    sessoes ||--o{ eventos : "registra"
    maquinas ||--o{ eventos : "origina"
    eventos ||--o| vistos : "pode ter"
    sessoes ||--o{ capturas : "guarda"
    maquinas ||--o{ capturas : "de"
```

| Regra | Como | Motivo |
|---|---|---|
| Evento não é alterado nem apagado | Gatilhos `eventos_sem_alterar` e `eventos_sem_apagar` | Registro de "só acrescentar" (requisito 3.2 e) |
| O "visto" não toca no evento | Tabela `vistos` separada | Marcar como visto não quebra a cadeia |
| Evento não duplica | `id` único, gerado no agente | A reentrega depois de uma queda é ignorada |
| Cadeia por sessão | `hash = SHA-256(hash_anterior + forma canônica)` | Editar uma linha quebra a cadeia dali em diante |
| Lugar manual vence o da instalação | `local_manual = 1` | O professor pode mover a máquina na planta (UC33) |
| Eventos da própria central | `maquina_id = 'painel'` | Início, pausa, retomada, mais tempo e fim também entram na cadeia |

As chaves estrangeiras são lógicas: o SQLite não as declara, porque `'painel'` não existe em
`maquinas` e uma máquina removida da sala continua nos eventos antigos. As colunas do lacre
(`hash_final`, `total_eventos`) do painel Python ainda não foram portadas para a central.
