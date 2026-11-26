# Plano: agente nativo para Windows

Alvo: os laboratórios do campus (Windows 10/11, aluno com conta comum, login pela matrícula).
A triagem (item 8.2.2 do edital) instala o projeto e tenta, ao vivo: IA pelo navegador, plugin de IA
na IDE, encerrar o agente e desconectar a máquina. Detecção vale 30 pontos, Robustez 20.

## Ponto de partida

- `atalaia/` (Python) é protótipo. Fica como referência do protocolo e continua sendo o **painel**.
- `bench/burlas/agente-rust` (v2) foi o mais leve (0,27 % de CPU, 6 MB), mas só existe para Linux.
- Nada foi medido em Windows até aqui.

## O que será entregue

| Parte | Onde | O que é |
|---|---|---|
| Agente | `agente/` | Um executável Rust (`atalaia-agente.exe`) com os papéis `nucleo`, `vigia`, `auxiliar` e os comandos `instalar`, `desinstalar`, `estado` |
| Banca | `bench/banca/` | Bateria que instala o agente como serviço, age como aluno sem administrador e cronometra cada alerta até o painel |
| Burlas | `docs/burlas.md` | Tabela da equipe vermelha: tentativa, viabilidade sem administrador, como é detectada, situação |
| Protocolo | `docs/protocolo.md` | O que o agente novo fala com o painel atual (versão 1, sem quebra) |
| Decisões | `docs/decisoes.md` | Registro das escolhas feitas no caminho |

## Desenho do agente

- **Dois serviços do Windows** (`AtalaiaNucleo`, `AtalaiaVigia`), conta SYSTEM, início automático,
  descritor de segurança que nega parar/pausar a quem não é administrador, ações de recuperação do
  próprio Windows. Cada um segura o identificador de processo do outro e o reergue.
- **Sem captura de pacotes.** Sessão ETW em tempo real com `Microsoft-Windows-DNS-Client`
  (consulta + PID), `Microsoft-Windows-Kernel-Process` (início/fim de processo) e
  `Microsoft-Windows-Kernel-Network` (conexões por processo). Sem ETW: `GetExtendedTcpTable` e
  cache DNS.
- **Auxiliar** na sessão do aluno (lançado pelo serviço): aviso, faixa permanente e título da
  janela em foco. Só relata o título quando ele casa com a lista.
- **Fila em disco**: um arquivo por evento, apagado só depois da confirmação do painel. O painel já
  ignora `id` repetido, então não há perda nem duplicação.
- **Modo de sessão**: fora da avaliação o agente só mantém a conexão. Prazo máximo conferido pelo
  próprio agente.
- **Protocolo**: o mesmo do painel atual (WebSocket sobre TLS, impressão digital, HMAC).

## Ordem de trabalho

1. Banca mínima (`bench/banca/`) com os quatro testes da triagem e controles negativos.
2. Núcleo portátil (protocolo, fila, política, sessão) testado em Linux contra o painel real.
3. Camada Windows: serviço, vigia, ETW, detectores, auxiliar.
4. Ciclos: furos de detecção → equipe vermelha → banca, até fechar.

## Como saber que está pronto

`bench/banca/RESULTADOS.md`, gerado pela bateria num Windows de verdade, é o critério. O que a
banca não comprovar em Windows é listado como **não comprovado**, nunca como pronto.

## Onde a banca roda

- `windows-latest` do GitHub Actions: serviço, ETW, processos, extensões, matar/pausar o agente,
  conta comum criada na hora.
- VM Windows local: fluxo com interface gráfica real, pendrive, cabo de rede e reinício. Depende de
  uma máquina com Windows disponível para a equipe.
