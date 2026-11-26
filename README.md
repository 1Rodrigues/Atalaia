# Atalaia

Painel do professor e aplicativo do aluno para acompanhar os computadores do laboratório durante avaliações práticas. Proposta para o **I Desafio NADIC** (IFRN – Campus Pau dos Ferros, Edital 01/2026).

## Instalar no laboratório (versão 0.3.0)

Baixe **`atalaia-windows-x64.zip`** na [release v0.3.0](https://github.com/1Rodrigues/Atalaia/releases/tag/v0.3.0) e descompacte num pendrive. Windows 10 ou 11, 64 bits; não precisa instalar mais nada. O passo a passo completo, com os problemas comuns, está em [`docs/instalacao.md`](docs/instalacao.md).

### 1. Computador do professor

1. **Copie o `atalaia.exe` para o computador** (a área de trabalho serve) e abra de lá. Não rode do pendrive: quando o pendrive sai, o Windows fecha o painel.
2. Na primeira vez, o Windows mostra o **Alerta de Segurança do Windows** (firewall): clique em **Permitir acesso** (se o professor não for administrador, o técnico digita a senha). **Não clique em Cancelar**: isso bloqueia o painel e nenhuma máquina aparece.
3. Entre com a matrícula e a senha do SUAP. Sem internet, use **Entrar sem o SUAP** e digite o nome.
4. Escolha a turma (ou **Criar turma**, colando "matrícula nome" por linha), confira o laboratório em **Preparar avaliação** e clique em **Abrir o painel**.
5. Gere o código: **Configurações** (engrenagem) → **Conta e SUAP** → **Código de pareamento** → **Salvar**. Grave o `atalaia-pareamento.txt` **no pendrive, na mesma pasta do `atalaia-instalador.exe`**.

Deixe o painel aberto enquanto instala os PCs: é nele que as máquinas aparecem.

### 2. Cada computador do laboratório

Com uma conta de **administrador** (técnico):

1. Abra o `atalaia-instalador.exe` no pendrive (na pasta precisam estar `atalaia-agente.exe`, `atalaia-aluno.exe` e o `atalaia-pareamento.txt`). Ele mostra **Código conferido** sozinho; se não, use **Abrir arquivo…**.
2. Escolha o **laboratório** e clique no **PC** na planta (embaixo aparece "Instalar em LAB03-PC07").
3. Clique em **Instalar**. O Windows pergunta se o `atalaia-agente.exe` ("fornecedor desconhecido") pode fazer alterações: **Sim**.
4. Aparece "Agente instalado em …" e, em segundos, a máquina surge no painel do professor, no lugar escolhido.

Repita em cada PC trocando só o PC na planta. Antes da prova, **tire o pendrive** (pendrive conectado gera alerta).

### 3. O aluno

Entra no Windows com a própria conta. Nada aparece até o professor clicar em **Iniciar avaliação**; então a janela do Atalaia abre: **Sou eu** → **Estou ciente**, e fica só a pílula "Monitorado" no canto da tela.

> Se o Windows mostrar "O Windows protegeu o computador" ao abrir um `.exe` baixado: **Mais informações → Executar assim mesmo** (os executáveis ainda não são assinados). O Atalaia não usa firewall nem proxy para bloquear sites; a única pergunta de firewall é a do passo 1.2.

## O que tem

### Painel do professor (`atalaia`)

- **Entrar com o SUAP** (simulado): o professor confirma no navegador; há os estados de espera e de erro.
- **Boas-vindas** com as turmas do dia vindas do SUAP (simulado); escolher uma turma abre o painel. Sem turmas no dia, a tela explica e oferece sincronizar de novo.
- **Grade do laboratório**: 7 fileiras × (3 assentos + corredor + 3 assentos) = 42 PCs, com a mesa do professor no topo. Cada assento mostra avatar, nome, status (livre, normal, alerta, crítico, desconectada, desligada, terminou) e, no máximo, o título da janela em primeiro plano. A tela do aluno nunca aparece na grade.
- **Chamados e entregas**: o aluno chama o professor ou avisa que terminou pela pílula. O chamado aparece no cartão ("Chamando"), na atividade e num aviso com "Atender"; quem terminou sai do monitoramento.
- **Ciclo da avaliação**: antes de iniciar, uma checagem (máquinas, listas, detecções, captura e tempo); ao encerrar, um resumo com presença, entregas, ocorrências, quem ainda está sem revisão e quem faltou.
- **Avaliações anteriores**: as avaliações guardadas neste computador, com filtro por turma, exportação e "Apagar" com desfazer; somem depois do prazo de guarda escolhido nas configurações.
- **Queda de conexão** com o laboratório (no painel de demonstração): o painel avisa, guarda os eventos e sincroniza quando a conexão volta.
- **Menus na barra de título** (Avaliação, Alunos, Ajuda): transmitir tela, bloquear telas, mensagem, sites permitidos, programas bloqueados, relatório e demais ações.
- **Barra lateral** com turma, sessão e cronômetro (iniciar, pausar, mais tempo, encerrar), presença, máquinas e a **atividade** ao vivo: o registro de tudo o que acontece.
- **Configurações** (`Ctrl+,` ou a engrenagem na barra de título): seções na lateral, busca, tema claro, escuro ou igual ao sistema (o padrão é o claro), avisos, detecções, privacidade e atalhos. Tudo vale na hora.
- **Modais**:
  - Detalhes do aluno: linha do tempo, processos com "Encerrar", captura de tela, marcar como visto
  - Sites permitidos
  - Programas bloqueados (IA, extensões de IDE, mensagens, acesso remoto, máquinas virtuais)
  - Transmitir tela (tela cheia com bloqueio ou janela; para todos ou selecionados)
  - Mensagem
  - Bloquear telas
  - Relatório (prévia por aluno ou por máquina)
  - Demonstração (`Ctrl+Shift+D`): dispara eventos sob demanda

### App do aluno (`atalaia-aluno`)

- **Matrícula** com validação durante a digitação e confirmação de identidade.
- **Consentimento**: o que é monitorado, e somente durante a avaliação.
- **Pílula sempre no topo** da tela, com disciplina e tempo; expande ao passar o mouse e não pode ser fechada.
- **Chamar o professor** e **Terminei** na pílula. Terminar pede confirmação no próprio cartão e desliga o monitoramento daquela máquina.
- **Estados acionados pelo professor**, disponíveis no painel de demonstração (`Ctrl+Shift+D`): site bloqueado, mensagem do professor, chamado atendido, tela bloqueada, transmissão (tela cheia ou janela) e avaliação encerrada.

## Requisitos do edital na interface

Como os requisitos dos itens 3.2 e 3.3 do edital aparecem no protótipo. Tudo é simulado.

| Item | Requisito | Onde aparece na interface |
| --- | --- | --- |
| 3.2 a | Monitoramento de processos com lista de bloqueio configurável | Modal "Programas bloqueados"; processos nos detalhes do aluno |
| 3.2 b | Monitoramento de rede (domínios de IA, lista configurável) | Modal "Sites permitidos"; evento "site bloqueado" no feed e aviso na pílula do aluno |
| 3.2 c | Detecção de interrupção do agente | Evento crítico "Agente parou de responder" e assento desconectado |
| 3.2 d | Painel em tempo real (normal, alerta, desconectada) | Grade de 42 PCs com status por assento, feed ao vivo e notificações |
| 3.2 e | Registro de eventos com data, hora, máquina e descrição | Feed e linha do tempo nos detalhes do aluno |
| 3.2 f | Relatório por estudante ou por máquina | Modal "Relatório" (exportar CSV/PDF apenas notifica) |
| 3.2 g | Funcionamento em rede local | Fora do protótipo (sem rede) |
| 3.2 h | Instalação documentada | Este README (seção "Como executar") |
| 3.3 a | Extensões de IA em IDEs | Evento "extensão de IA na IDE"; categoria no modal de programas |
| 3.3 b | Captura de tela sob demanda | "Capturar tela" nos detalhes do aluno, só durante a avaliação; nada da tela aparece antes do pedido |
| 3.3 c | Bloqueio ativo (encerrar processo) | Opção "Bloqueio ativo" e botão "Encerrar" nos processos |
| 3.3 d | USB, máquina virtual, troca de usuário | Eventos de USB e máquina virtual no feed |
| 3.3 e | Windows e Linux | Slint compila para ambos |
| 3.3 f | Associação máquina ↔ matrícula | Tela de matrícula do app do aluno |
| 3.3 g | Modo de sessão de avaliação | Checagem antes de iniciar; pausar, +10 min e encerrar na barra lateral; resumo ao encerrar; consentimento do aluno |

Além do edital: transmissão da tela do professor, mensagens e bloqueio de telas (inspirados no Veyon).

## Arquitetura

Workspace Cargo com quatro crates, o agente à parte e uma pasta de interface compartilhada:

```
Atalaia/
├── crates/
│   ├── core/        atalaia-core: modelos, estado da sala, SUAP simulado e simulador da demonstração (sem UI)
│   ├── central/     atalaia-central: recebe os agentes (TLS, WebSocket), sessões e registro com cadeia de hash
│   ├── professor/   binário `atalaia` (painel do professor, com a central dentro)
│   ├── aluno/       binário `atalaia-aluno` (app do aluno)
│   └── instalador/  binário `atalaia-instalador` (instala o agente num PC, com o lugar escolhido na planta)
├── agente/          agente do estudante em Rust, para Windows 10/11 (serviços núcleo e vigia)
├── ui/              Slint compartilhado: theme.slint, marca.slint, components.slint, icons.slint, fonts/
├── atalaia/         protótipo em Python: o painel antigo, só como referência
├── tests/           testes do protótipo em Python e do agente contra ele
├── instalacao/      scripts de instalação para Windows e Linux
├── bench/           experimentos e a banca simulada (bench/banca), que roda no Windows do GitHub Actions
├── docs/            casos de uso, diagramas, arquitetura, protocolo, integração, privacidade e design
├── ferramentas/, empacotamento/, planejamento/, apresentacao/, referencias/
```

O estado da tela fica em `atalaia_core::Sala`. Ao vivo, a camada `crates/professor/src/ao_vivo.rs` põe nela o que a central recebe dos agentes e repassa à central as ações do professor; na demonstração (`ATALAIA_SIMULADO=1`), `Sala::passo()` gera eventos fictícios a cada segundo.

```mermaid
flowchart LR
    AG["Agente (Windows)<br/>processos, sites, dispositivos"]
    CEN["atalaia-central<br/>TLS, sessões, registro"]
    VIVO["ao_vivo.rs"]
    SALA["atalaia_core::Sala<br/>estado da tela"]
    PROF["Painel do professor<br/>(Slint)"]
    ALUNO["App do aluno<br/>(Slint)"]
    SIM["Sala::passo()<br/>demonstração"]
    SUAP["suap.rs<br/>turmas simuladas"]

    AG <-- "rede local" --> CEN
    CEN <--> VIVO
    VIVO --> SALA
    SIM -.-> SALA
    SUAP -.-> SALA
    SALA --> PROF
    PROF -- "ações" --> VIVO
    AG -. "canal nomeado (em andamento)" .- ALUNO
```

Linhas cheias: o que já funciona. Tracejadas: demonstração, simulado ou em andamento.

## Documentação

| Para quem | Documento |
|---|---|
| Quem instala | [`docs/instalacao.md`](docs/instalacao.md) |
| Quem quer entender o sistema | [`docs/casos-de-uso.md`](docs/casos-de-uso.md), [`docs/casos-de-uso-expandidos.md`](docs/casos-de-uso-expandidos.md) |
| Quem mexe no código | [`docs/INTEGRACAO.md`](docs/INTEGRACAO.md), [`docs/arquitetura.md`](docs/arquitetura.md), [`docs/diagrama-de-classes.md`](docs/diagrama-de-classes.md), [`docs/diagramas-de-sequencia.md`](docs/diagramas-de-sequencia.md), [`docs/protocolo.md`](docs/protocolo.md), [`docs/decisoes.md`](docs/decisoes.md) |
| Quem avalia privacidade e segurança | [`docs/privacidade.md`](docs/privacidade.md), [`docs/burlas.md`](docs/burlas.md), [`docs/relatorio-brechas.md`](docs/relatorio-brechas.md) |
| Estudantes | [`docs/aviso-aos-estudantes.md`](docs/aviso-aos-estudantes.md) |
| Resultados dos testes | [`docs/relatorio-agente.md`](docs/relatorio-agente.md), [`docs/relatorio-sites-permitidos.md`](docs/relatorio-sites-permitidos.md), [`bench/banca/RESULTADOS.md`](bench/banca/RESULTADOS.md) |

Os diagramas de classes, sequência e estados estão em Mermaid; os de casos de uso, em SVG gerado por `docs/diagramas/casos_de_uso.py`.

## Tecnologias

- **Rust** (edição 2024)
- **Slint 1.19**: interface nativa, sem webview e sem JavaScript
- **Solar** (estilo Bold, de 480 Design): ícones (licença CC BY 4.0)
- **Open Sans**: a família do logotipo do IFRN, embutida no app (licença SIL OFL 1.1, em `ui/fonts/`)
- Identidade visual baseada no *Manual de Aplicação da Identidade Visual para os Setores do IFRN* (ASCE): verde `#2f9e41`, vermelho `#cd191e`, preto e a assinatura de setor (sigla, linha verde com círculo vermelho e nome)
- **chrono**: datas e horários
- **rand**: simulador de eventos

## Como executar

### Requisitos

- Rust stable ≥ 1.95 ([rustup.rs](https://rustup.rs))
- Windows 10/11 (plataforma-alvo)
- No Linux, para desenvolvimento: compilador C e as bibliotecas de desenvolvimento usadas pelo Slint (fontconfig, xkbcommon e Wayland ou X11)

### Rodar

```sh
cargo run -p atalaia          # painel do professor
cargo run -p atalaia-aluno    # app do aluno
```

### Build de release

```sh
cargo build --release
```

Os executáveis ficam em `target/release/`: `atalaia.exe` e `atalaia-aluno.exe` no Windows (sem a extensão no Linux).

### Variáveis de ambiente para demonstração

| Variável | Efeito |
| --- | --- |
| `ATALAIA_CENA` | Abre o app direto em uma tela específica. As cenas estão listadas em `crates/professor/src/cenas.rs` e `crates/aluno/src/cena.rs`. |
| `ATALAIA_TEMA` | Força o tema: `claro` ou `escuro`. Sem ela, segue o sistema. |
| `ATALAIA_SIMULADO` | Com `1`, o painel não liga a central e mostra a sala simulada (demonstração). |
| `ATALAIA_SESSAO_SIMULADA` | Com `1`, o app do aluno se liga a uma sessão de exemplo (mensagem, site bloqueado, pausa) como se o agente o tivesse aberto. |
| `ATALAIA_DADOS` | Pasta da central (banco, certificado, capturas). Sem ela: `%LOCALAPPDATA%\Atalaia\painel` ou `~/.local/share/atalaia-painel`. |

```sh
ATALAIA_TEMA=claro cargo run -p atalaia
```

No PowerShell: `$env:ATALAIA_TEMA="claro"; cargo run -p atalaia`.

## Design

- Segue o tema claro ou escuro do sistema.
- Verde do IFRN como cor de destaque.
- Sem bordas sólidas: painéis separados por espaço e sombras suaves; barra de título própria.
- Materiais translúcidos com desfoque de fundo na barra lateral, na barra de ferramentas e na pílula.
- Animações com molas no estilo Apple, curtas e sem ricochete, exceto em interações com momento.
- Nenhuma animação em loop: um alerta novo pulsa uma única vez.

## Créditos e licenças

- Construído com [Slint](https://slint.dev).
- Ícones [Solar](https://icon-sets.iconify.design/solar/) (estilo Bold), de [480 Design](https://www.figma.com/community/file/1166831539721848736), licença [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Convertidos em arquivos SVG separados (`ui/icons/`).
