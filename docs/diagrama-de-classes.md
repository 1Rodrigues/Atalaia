# Diagrama de classes e modelo de dados

Este documento mostra a estrutura estática do Atalaia: os componentes, as classes do painel
(Python), os tipos do agente (Rust) e as tabelas do banco do painel. Os diagramas estão em
Mermaid, que o GitHub desenha direto na página.

Duas observações antes dos diagramas:

- **O código não é orientado a objetos em tudo.** No painel, `validacao`, `relatorio`,
  `certificado` e `cadeia` são módulos de funções. Eles aparecem como classes com o
  estereótipo `«módulo»`, porque é assim que as outras classes os usam.
- **Rust não tem herança.** No agente, as relações de "é um" são implementações de *traits*
  (`Ouvinte`, `Detector`), desenhadas como realização (seta tracejada com triângulo).
- **Tipos genéricos foram encurtados.** `Mutex~Ativa~` é `Mutex<Option<Ativa>>` no código e
  `Vec~Detector~` é `Vec<Box<dyn Detector>>`. O nome completo está no texto abaixo de cada
  diagrama quando importa.

O comportamento (quem chama quem e em que ordem) está em
[`diagramas-de-sequencia.md`](diagramas-de-sequencia.md).

## Visão de componentes

```mermaid
flowchart LR
    subgraph prof["Computador do professor"]
        nav["Navegador<br/>index.html · app.js"]
        subgraph painel["atalaia-painel (Python, aiohttp)"]
            api["Interface<br/>127.0.0.1:8080<br/>HTTP + WebSocket /ws"]
            ag["Agentes<br/>0.0.0.0:8443<br/>WSS /agente"]
            farol["Farol<br/>UDP 48555"]
            central["Central"]
            banco[("atalaia.db<br/>SQLite")]
        end
    end
    subgraph lab["Cada computador do laboratório"]
        subgraph svc["Serviços do Windows (SYSTEM)"]
            nucleo["AtalaiaNucleo"]
            vigia["AtalaiaVigia"]
            fila[("fila/<br/>um arquivo por evento")]
        end
        aux["Auxiliar<br/>(sessão do estudante)"]
        etw["ETW do Windows"]
    end

    nav <--> api
    api --> central
    ag --> central
    central --> banco
    nucleo -- "broadcast {q: onde}" --> farol
    nucleo <== "TLS + HMAC" ==> ag
    vigia -. "só com o núcleo fora" .-> ag
    nucleo <--> fila
    vigia <--> fila
    nucleo <-- "canal nomeado" --> aux
    etw --> nucleo
    vigia -. "pulso + estado do serviço" .- nucleo
```

## Painel (`atalaia/painel`)

```mermaid
classDiagram
    direction LR

    class Painel {
        +Path pasta
        +int porta_interface
        +int porta_agentes
        +int porta_farol
        +Central central
        -list~AppRunner~ _executores
        -Task _ronda
        +iniciar()
        +parar()
        -_ligar_ronda()
    }

    class Central {
        +Banco banco
        +str token
        +str impressao
        +dict~str,Maquina~ maquinas
        +dict sessao
        +set telas
        +dict pendentes
        +codigo_pareamento() str
        +estado() dict
        +tratar_agente(request)
        +tratar_mensagem(maquina, ws, texto)
        +iniciar_sessao(nome, turma, professor, duracao_min, politica, lista) dict
        +atualizar_politica(politica) dict
        +encerrar_sessao(automatico) dict
        +capturar_tela(maquina_id) dict
        +listar_processos(maquina_id) dict
        +identificar(maquina_id, matricula, nome)
        +marcar_vistos(maquina_id)
        +esquecer(maquina_id)
        +comando(maquina_id, acao, espera) dict
        +registrar(maquina_id, tipo, gravidade, descricao, detalhes)
        +difundir(mensagem)
        +vigiar_sinais()
        -_receber_eventos(maquina, lote) list
        -_conferir_matricula(maquina, matricula, nome) str
        -_marcar_desconectada(maquina, descricao)
        -_janela(sessao_id) tuple
    }

    class Maquina {
        +str id
        +str hostname
        +str so
        +str versao
        +str apelido
        +str ip
        +WebSocketResponse ws
        +bool conectada
        +float ultimo_sinal
        +float caiu_em
        +str despedida
        +dict resumo
        +int alertas_pendentes
        +Balde balde
        +situacao() str
        +zerar_contagem()
        +publico(participante) dict
    }

    class Balde {
        +float taxa
        +float capacidade
        +float fichas
        +tirar(quantidade) bool
    }

    class Banco {
        +str arquivo
        +Connection db
        -dict _ultimo_hash
        +lote()
        +token() str
        +politica() dict
        +registrar_maquina(id, hostname, so, versao)
        +criar_sessao(...) dict
        +encerrar_sessao(sessao_id) float
        +lacre(sessao_id) dict
        +identificar(sessao_id, maquina_id, matricula, nome, usuario_so)
        +gravar_evento(evento, maquina_id) dict
        +eventos(sessao_id, maquina_id, apos_seq, limite) list
        +contagem(sessao_id) dict
        +participou(sessao_id, maquina_id) bool
        +marcar_vistos(sessao_id, maquina_id) int
        +verificar_integridade(sessao_id) dict
        +gravar_captura(sessao_id, maquina_id, arquivo) str
    }

    class Farol {
        +str token
        +int porta_agentes
        +datagram_received(dados, origem)
    }

    class validacao {
        <<módulo>>
        +ler_json(texto) dict
        +validar_ola(ola) dict
        +validar_resumo(resumo) dict
        +validar_evento(evento) dict
        +id_do_evento(evento) str
    }

    class MensagemInvalida {
        <<exceção>>
    }

    class relatorio {
        <<módulo>>
        +gerar_pdf(banco, sessao_id, maquina_id) bytes
        +gerar_csv(banco, sessao_id, maquina_id) bytes
    }

    class cadeia {
        <<módulo comum>>
        +HASH_INICIAL
        +calcular_hash(anterior, registro) str
        +verificar(linhas) tuple
    }

    class certificado {
        <<módulo>>
        +garantir(pasta) tuple
        +impressao_digital(cert) str
        +contexto_servidor(cert, chave) SSLContext
    }

    class servidor {
        <<módulo>>
        +app_interface(central) Application
        +app_agentes(central) Application
        +porteiro(request, handler)
        +ler_lista_turma(texto) dict
    }

    Painel *-- Central
    Painel ..> Farol : liga
    Painel ..> servidor : monta as rotas
    Painel ..> certificado
    Central *-- Banco
    Central "1" *-- "0..*" Maquina : maquinas
    Maquina *-- Balde
    Central ..> validacao
    Central ..> certificado
    validacao ..> MensagemInvalida : lança
    Banco ..> cadeia
    servidor ..> Central
    servidor ..> relatorio : em outra thread
    relatorio ..> Banco : cópia só de leitura
```

Responsabilidades:

| Classe | Responsabilidade | Não faz |
|---|---|---|
| `Painel` | Liga as duas aplicações web (interface e agentes), o farol e a ronda. É o ponto de entrada do executável e dos testes | Regra de negócio |
| `Central` | Estado vivo da sala: máquinas, sessão, abas abertas e comandos pendentes. Aplica as regras de aceitação de eventos | Acesso direto ao SQLite (usa o `Banco`) |
| `Maquina` | Ficha viva de um computador: conexão, último sinal, contadores e o balde de eventos | Persistência (o que precisa durar vai para `maquinas` no banco) |
| `Balde` | Limite de taxa por máquina: 50 eventos/s, rajada de 500 | — |
| `Banco` | Persistência, cadeia de hash, lacre e conferência | Validação de mensagens do agente |
| `validacao` | Único ponto que confere as mensagens do agente (NaN, tipos, tamanhos, formato dos ids) | — |
| `relatorio` | PDF e CSV, com conexão SQLite só de leitura, fora do laço principal | — |

## Agente (`agente/src`)

```mermaid
classDiagram
    direction TB

    class Nucleo {
        +Config cfg
        +Arc~Fila~ fila
        +Arc~AtomicBool~ parar
        -Mutex~Ativa~ sessao
        -AtomicU64 desvio
        -Mutex~Vec~ pendentes
        -AtomicBool conectado
        +novo(cfg) Arc~Nucleo~
        +rodar() Result
        +emitir(tipo, gravidade, descricao, detalhes)
        +em_sessao() bool
        +pedir_parada(motivo)
        -aplicar_sessao(sessao)
        -iniciar(sessao, retomada) Ativa
        -encerrar(ativa)
        -conferir_retomada()
        -ronda()
        -conferir_prazo_e_usuario()
    }

    class Ativa {
        id: String
        limite: f64
        bruta: Value
        politica: PoliticaCompartilhada
        emissor: Emissor
        detectores: Vec~Detector~
        parar: Arc~AtomicBool~
        usuario_informado: Option~String~
    }

    class Ouvinte {
        <<trait>>
        +bemvindo(hora_painel, sessao)
        +sessao(sessao)
        +comando(pedido) Value
        +caiu(tentou_conectar)
        +painel_falso(endereco)
        +resumo() Value
        +pendentes() Vec~Value~
        +apresentacao() Value
        +despedida() String
    }

    class Socorro {
        <<vigia>>
    }

    class Canal {
        -Config cfg
        -String maquina_id
        -Arc~Fila~ fila
        +AtomicBool conectado
        -Arc~ClientConfig~ tls
        +novo(cfg, fila, parar) Result~Canal~
        +rodar(ouvinte)
    }

    class CertificadoFixado {
        impressao: Vec~u8~
    }

    class Config {
        +String token
        +String impressao_digital
        +u16 porta
        +Option~String~ painel
        +String instalacao
        +carregar() Result~Config~
        +maquina_id() String
    }

    class Codigo {
        +String token
        +String impressao_digital
        +u16 porta
    }

    class Fila {
        -PathBuf pasta
        -AtomicU64 contador
        +AtomicBool novidade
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
        +Vec extensoes
        +Vec~String~ palavras_janela
        +bool encerrar_processos
        +do_painel(valor) Politica
        +classificar_processo(nome, exe, nome_original, cmdline) Option
        +classificar_dominio(dominio) Veredito
        +suspeita_de_acesso(veredito, de_sistema, navegador) Option~bool~
        +classificar_extensao(id) Option~String~
        +palavra_no_titulo(titulo) Option~String~
        +dominios_bloqueados() Vec
    }

    class Internet {
        <<enum>>
        Alertar
        Avisar
        Ignorar
        Permitidos
    }

    class Veredito {
        <<enum>>
        Bloqueado
        Liberado
        Portal
        Internet
    }

    class Detector {
        <<trait>>
        +nome() str
        +iniciar(contexto) Result
        +parar()
    }

    class EmThread {
        nome: str
        corpo: Box~FnOnce~
        thread: JoinHandle
    }

    class Contexto {
        +Emissor emissor
        +PoliticaCompartilhada politica
        +Arc~AtomicBool~ parar
        +bool retomada
        +politica() Arc~Politica~
        +dormir(tempo) bool
    }

    class Emissor {
        -Arc~Fila~ fila
        -Arc~str~ sessao_id
        -Arc~AtomicU64~ desvio
        +agora() f64
        +emitir(tipo, gravidade, descricao, detalhes)
        +emitir_espacado(chave, intervalo, ...)
    }

    class Monitor {
        <<win/monitor.rs>>
        contexto: Contexto
        avaliador: Avaliador
        conhecidos: HashMap~u32, Conhecido~
        nome_do_ip: HashMap~IpAddr, String~
        bloqueados: Enderecos
    }

    class SessaoEtw {
        <<win/etw.rs · Sessao>>
        +iniciar(saida) Result
        +parar()
    }

    class Avaliador {
        +Emissor emissor
        +avaliar(processo, politica, contexto, no_inicio) bool
    }

    class InfoProcesso {
        +u32 pid
        +u32 pai
        +String nome
        +Option~String~ caminho
        +Vec~String~ cmdline
        +Option~String~ nome_original
        +bool de_sistema
        +bool removivel
        +Option~String~ usuario
    }

    class Varredor {
        -HashMap manifestos
        +varrer(casas, politica) Vec~Achado~
    }

    Nucleo ..|> Ouvinte
    Socorro ..|> Ouvinte
    EmThread ..|> Detector
    Nucleo *-- Config
    Nucleo o-- Fila
    Nucleo "1" *-- "0..1" Ativa : sessao
    Ativa *-- Emissor
    Ativa "1" *-- "0..*" Detector
    Ativa --> Politica
    Nucleo ..> Canal : cria e roda
    Canal --> Ouvinte : avisa
    Canal o-- Fila : envia e confirma
    Canal *-- CertificadoFixado
    Config ..> Codigo : configurar()
    Politica *-- Internet
    Politica ..> Veredito : devolve
    Contexto *-- Emissor
    Contexto --> Politica
    Emissor o-- Fila : grava
    Detector ..> Contexto : recebe ao iniciar
    Monitor *-- Avaliador
    Monitor ..> SessaoEtw : consome eventos
    Monitor ..> InfoProcesso
    Avaliador ..> InfoProcesso
    Avaliador ..> Politica
    Varredor ..> Politica
```

Pontos do desenho que valem destacar:

- **`Ouvinte` separa o canal da regra de negócio.** O `Canal` sabe falar com o painel (TLS,
  WebSocket, HMAC, reconexão, fila). Quem decide o que fazer com a sessão e os comandos é o
  `Nucleo`. O vigia usa o mesmo `Canal` com o `Socorro`, um ouvinte mínimo que só entrega a fila
  e responde "o núcleo está fora".
- **Os detectores não se conhecem.** Cada um recebe um `Contexto` (emissor, política
  compartilhada, sinal de parada) e roda numa thread. Um detector que falha ao ligar vira o
  evento `detector_indisponivel` e não derruba os outros.
- **A política é trocada inteira.** `PoliticaCompartilhada` é `Arc<RwLock<Arc<Politica>>>` e deixa o professor mudar as
  regras no meio da prova: o núcleo troca o `Arc` interno e os detectores pegam a nova cópia na
  próxima volta, sem trava longa.
- **`Emissor` é o único caminho até a fila.** Ele carimba a sessão e a hora acertada pelo
  relógio do painel (`desvio`) e evita repetição com `emitir_espacado`.
- **Plataforma por compilação condicional.** `plataforma/linux.rs` e `win/plataforma.rs`
  oferecem as mesmas funções livres (`listar_processos`, `usuario_logado`, `detectores`...).
  Não há trait de plataforma, então elas não aparecem no diagrama.

## Modelo de dados do painel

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
        REAL primeiro_contato
        REAL ultimo_contato
    }
    sessoes {
        TEXT id PK "uuid hex"
        TEXT nome
        TEXT turma
        TEXT professor
        REAL inicio
        REAL fim "NULL = em andamento"
        REAL limite "prazo máximo"
        TEXT politica "JSON"
        TEXT lista "JSON matrícula → nome"
        TEXT hash_final "lacre"
        INTEGER total_eventos "lacre"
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
        TEXT maquina_id FK "ou 'painel'"
        REAL ts "quando aconteceu"
        REAL ts_recebido "quando chegou"
        TEXT tipo
        TEXT gravidade "info | aviso | alerta"
        TEXT descricao
        TEXT detalhes "JSON, até 4000 caracteres"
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
        TEXT arquivo "capturas/<sessão>/<uuid>.jpg"
    }

    sessoes ||--o{ participantes : "tem"
    maquinas ||--o{ participantes : "participa"
    sessoes ||--o{ eventos : "registra"
    maquinas ||--o{ eventos : "origina"
    eventos ||--o| vistos : "pode ter"
    sessoes ||--o{ capturas : "guarda"
    maquinas ||--o{ capturas : "de"
```

Regras que o esquema garante, e por quê:

| Regra | Como | Motivo |
|---|---|---|
| Evento não é alterado nem apagado | Gatilhos `eventos_sem_alterar` e `eventos_sem_apagar` | Registro de "só acrescentar" (requisito 3.2 e) |
| O "visto" do professor não toca no evento | Tabela `vistos` separada | Marcar como visto não pode quebrar a cadeia |
| Evento não duplica | `id` único, gerado no agente | A reentrega depois de uma queda é ignorada |
| Cadeia por sessão | `hash = SHA-256(hash_anterior + conteúdo canônico)` | Editar uma linha quebra a cadeia dali em diante |
| Lacre gravado uma vez | `UPDATE ... WHERE hash_final IS NULL` | O encerramento repetido não troca o lacre |
| Eventos do próprio painel | `maquina_id = 'painel'` | Início, fim, regras alteradas também entram na cadeia |

As chaves estrangeiras são lógicas: o SQLite não as declara, porque `maquina_id = 'painel'` não
existe em `maquinas` e uma máquina removida da sala (UC20) continua nos eventos antigos.
