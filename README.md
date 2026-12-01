<p align="center">
  <img src="docs/imagens/banner.png" alt="Atalaia: monitoramento de avaliações práticas no laboratório. Planta da sala com os computadores e um aviso crítico no PC17." width="100%">
</p>

<p align="center">
  <a href="https://github.com/1Rodrigues/Atalaia/releases/tag/v0.5.0"><img src="https://img.shields.io/badge/vers%C3%A3o-0.5.0-2f9e41?style=flat-square" alt="Versão 0.5.0"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?style=flat-square&logo=data:image/svg%2bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI+PGcgZmlsbD0iI2ZmZiI+PHJlY3QgeD0iMSIgeT0iMSIgd2lkdGg9IjEwLjQiIGhlaWdodD0iMTAuNCIvPjxyZWN0IHg9IjEyLjYiIHk9IjEiIHdpZHRoPSIxMC40IiBoZWlnaHQ9IjEwLjQiLz48cmVjdCB4PSIxIiB5PSIxMi42IiB3aWR0aD0iMTAuNCIgaGVpZ2h0PSIxMC40Ii8+PHJlY3QgeD0iMTIuNiIgeT0iMTIuNiIgd2lkdGg9IjEwLjQiIGhlaWdodD0iMTAuNCIvPjwvZz48L3N2Zz4%3D" alt="Windows 10 e 11">
  <img src="https://img.shields.io/badge/Ubuntu-22.04%2B-E95420?style=flat-square&logo=ubuntu&logoColor=white" alt="Ubuntu 22.04 ou mais novo">
  <img src="https://img.shields.io/badge/Rust-2024-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust, edição 2024">
  <img src="https://img.shields.io/badge/Slint-1.19-2379F4?style=flat-square" alt="Slint 1.19">
  <img src="https://img.shields.io/badge/SUAP-integrado-2f9e41?style=flat-square" alt="Integrado ao SUAP">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licen%C3%A7a-MIT-555555?style=flat-square" alt="Licença MIT"></a>
</p>

<p align="center">
  <b>Painel do professor e app do aluno para acompanhar os computadores do laboratório durante avaliações práticas.</b><br>
  IFRN – Campus Pau dos Ferros · I Desafio NADIC (Edital 01/2026)
</p>

<p align="center">
  <a href="#vídeos">Vídeos</a> ·
  <a href="#instalar">Instalar</a> ·
  <a href="#o-que-faz">O que faz</a> ·
  <a href="#requisitos-do-edital">Edital</a> ·
  <a href="#arquitetura">Arquitetura</a> ·
  <a href="#desenvolvimento">Desenvolvimento</a> ·
  <a href="#documentação">Documentação</a>
</p>

## Vídeos

<table>
  <tr>
    <td width="50%" align="center">
      <a href="https://youtu.be/HMa31ErPoYI"><img src="https://img.youtube.com/vi/HMa31ErPoYI/maxresdefault.jpg" alt="Vídeo: instalação do Atalaia no Windows"></a>
      <br><b>Windows</b> · instalação no laboratório
    </td>
    <td width="50%" align="center">
      <a href="https://youtu.be/rTs-I3l-eBc"><img src="https://img.youtube.com/vi/rTs-I3l-eBc/maxresdefault.jpg" alt="Vídeo: instalação e prova do Atalaia no Ubuntu"></a>
      <br><b>Ubuntu</b> · instalação e uma prova do começo ao fim
    </td>
  </tr>
</table>

## Em números

| | Windows | Ubuntu |
|---|---|---|
| CPU do agente no PC do aluno, em avaliação | **≈ 0,6 %** | **≈ 0,4 a 0,5 %** |
| Memória do agente | **≈ 13 MiB** (privada) | **6 MiB** (residente) |
| Programa proibido aberto → percebido | — | **0 a 1 ms** (aviso do kernel) |

**124** programas, sites e extensões no catálogo de proibidos, cada um com a sua marca. Nenhuma configuração por professor: entra com o SUAP e inicia.
Medições em [`docs/relatorio-testes-0.4.2.md`](docs/relatorio-testes-0.4.2.md) e [`docs/relatorio-ubuntu.md`](docs/relatorio-ubuntu.md).

## Instalar

Versão **0.5.0**, na [página da release](https://github.com/1Rodrigues/Atalaia/releases/tag/v0.5.0):

| Sistema | Arquivo | Serve para |
|---|---|---|
| Windows 10 ou 11, 64 bits | `Atalaia-Setup-0.5.0.exe` | Mesa do professor e computadores de aluno (um Setup só) |
| Ubuntu 22.04 ou mais novo | `atalaia-painel_0.5.0_amd64.deb` | Mesa do professor |
| Ubuntu 22.04 ou mais novo | `atalaia-agente_0.5.0_amd64.deb` | Computadores de aluno |

**Um laboratório = uma mesa = uma chave.** O PC da mesa é instalado para um laboratório e guarda a identidade dele; qualquer professor que sentar nele só entra com o SUAP. Cada computador de aluno é instalado numa sala e numa cadeira e só fala com a mesa daquela sala. Mesa e alunos podem ser de sistemas diferentes: o protocolo é o mesmo.

<details open>
<summary><b>Windows</b></summary>

**1. PC da mesa do professor** (uma vez por laboratório)

1. Rode o Setup **do pendrive** → UAC: **Sim** → **Avançar**.
2. Escolha **PC da mesa do professor do laboratório** → **Avançar**.
3. Escolha o **laboratório** desta mesa (LAB03, por exemplo) → **Avançar** → **Instalar**.
4. O Setup libera o firewall, cria o atalho **Atalaia** e grava a **chave do laboratório** (`atalaia-chave-LAB03.atalaia`) no pendrive, ao lado dele. **Concluir.**

**2. Cada computador de aluno**

1. Com o mesmo pendrive (Setup e chaves na mesma pasta), rode o Setup → UAC: **Sim** → **Avançar**.
2. **Computador de aluno** já vem marcado → **Avançar** → **Instalar**.
3. Escolha a **sala** e clique na **cadeira** → **Instalar** → **Concluir**.

Pronto: o computador aparece no painel da mesa daquela sala, no lugar escolhido. Antes da prova, **tire o pendrive** (pendrive conectado gera alerta).

> Os executáveis ainda não são assinados. Baixado da internet, o Windows pode mostrar "O Windows protegeu o computador": **Mais informações → Executar assim mesmo**. Copiado para um pendrive, em geral não há aviso. Como resolver de vez: [`docs/instalacao.md`](docs/instalacao.md#como-tirar-o-aviso).

</details>

<details>
<summary><b>Ubuntu</b></summary>

**1. Mesa do professor**

```sh
sudo apt install ./atalaia-painel_0.5.0_amd64.deb
pkexec atalaia-painel --preparar-mesa --laboratorio LAB01 --professor professor --chave-em /media/$USER/PENDRIVE
```

A preparação cria a central do laboratório e grava a chave `atalaia-chave-LAB01.atalaia` no pendrive. Depois, abra "Atalaia - Painel do Professor" no menu.

**2. Cada computador de aluno**

1. `sudo apt install ./atalaia-agente_0.5.0_amd64.deb` (ou dois cliques no arquivo).
2. Com a chave no pendrive, abra **Instalador do Atalaia** no menu, escolha a cadeira na planta e confirme a senha de administrador.

A sessão gráfica passa a ser **X11**, para o agente ver as janelas e capturar a tela sem perguntar ao aluno. Os alunos entram com a própria conta e **não** podem ter `sudo`.

</details>

**No dia da prova:** o professor abre o **Atalaia** na mesa, entra com o SUAP, escolhe a turma e inicia. O aluno entra com a própria conta; nada aparece até o professor clicar em **Iniciar avaliação**. Então a janela do Atalaia abre (**Sou eu** → **Estou ciente**) e fica só a pílula "Monitorado" no canto da tela.

Guia completo, com suporte, modo de depuração e problemas comuns: [`docs/instalacao.md`](docs/instalacao.md).

## O que faz

### Painel do professor

- **Entrada pelo SUAP** com matrícula e senha. As turmas do dia vêm dos diários do professor (horário, sala e alunos); turmas criadas à mão ficam guardadas para as próximas provas.
- **Preparação numa tela só:** internet só com a lista ou liberada; ao achar algo proibido, bloquear ou só registrar; grupos do catálogo (IA, editores com IA, agentes de terminal, extensões de IDE, mensagens, acesso remoto, máquinas virtuais, repositórios de código). À direita, a planta do laboratório com os lugares.
- **Ao vivo:** a planta com o estado de cada computador (normal, alerta, crítico, desconectado, terminou), a atividade da sala e avisos que abrem o detalhe da ocorrência.
- **Ações:** capturar a tela de um aluno (só durante a avaliação e só quando o professor pede), encerrar um processo, mandar mensagem, bloquear as telas, transmitir a tela do professor, cancelar a prova de um aluno.
- **Relatório:** alunos à esquerda e as ocorrências de quem foi escolhido à direita, em PDF (no padrão visual do IFRN) ou planilha. As avaliações anteriores abrem no próprio painel.

### Computador do aluno

- **Agente** em Rust, com dois serviços que se vigiam (núcleo e vigia): programas, sites (inclusive pelo nome no TLS), extensões de IDE, pendrive, celular como modem, máquina virtual e troca de usuário.
- **Política dos navegadores** durante a avaliação (Chrome, Edge, Firefox, Brave, Chromium), desfeita no fim sem tocar na política da TI. Buscadores, captcha, login e CDNs continuam liberados.
- **App do aluno:** confirmação de identidade e ciência, pílula sempre no topo com disciplina e tempo, **Chamar o professor** e **Terminei**.

### Privacidade

O monitoramento só existe durante a avaliação. A tela do aluno nunca aparece na planta: a captura é pontual, pedida pelo professor e registrada. O registro de eventos tem cadeia de hash. Detalhes em [`docs/privacidade.md`](docs/privacidade.md) e [`docs/aviso-aos-estudantes.md`](docs/aviso-aos-estudantes.md).

## Requisitos do edital

| Item | Requisito | Como o Atalaia atende |
| --- | --- | --- |
| 3.2 a | Processos com lista de bloqueio configurável | Catálogo de proibidos na preparação; processos nos detalhes do aluno, com "Encerrar" |
| 3.2 b | Rede (domínios de IA, lista configurável) | Internet "só a lista" ou "liberada"; consulta de nome e SNI do TLS; política dos navegadores |
| 3.2 c | Interrupção do agente | Núcleo e vigia se reerguem; o painel mostra o computador desconectado e registra a parada |
| 3.2 d | Painel em tempo real | Planta do laboratório com o estado de cada computador, atividade e avisos |
| 3.2 e | Registro com data, hora, máquina e descrição | Atividade, linha do tempo do aluno e registro da central com cadeia de hash |
| 3.2 f | Relatório por estudante ou por máquina | Relatório no painel, em PDF e planilha |
| 3.2 g | Rede local | Central na mesa do professor; agentes por TLS e WebSocket, descoberta por UDP |
| 3.2 h | Instalação documentada | Este README, [`docs/instalacao.md`](docs/instalacao.md) e os vídeos |
| 3.3 a | Extensões de IA em IDEs | Grupo "Extensões de IDE" do catálogo (Copilot, Codeium, Tabnine, Continue, Cline…) |
| 3.3 b | Captura de tela sob demanda | "Capturar tela" nos detalhes do aluno, só durante a avaliação |
| 3.3 c | Bloqueio ativo | "Bloquear" ou "Só registrar" na preparação; encerrar processo pelo painel |
| 3.3 d | USB, máquina virtual, troca de usuário | Detectados pelo agente e mostrados como ocorrência |
| 3.3 e | Windows e Linux | Windows 10 e 11; Ubuntu 22.04 e 24.04 ([relatório](docs/relatorio-ubuntu.md)) |
| 3.3 f | Associação máquina ↔ matrícula | Cadeira escolhida na instalação; aluno confirma a identidade ao iniciar |
| 3.3 g | Modo de sessão de avaliação | Preparar, iniciar, pausar, mais tempo e encerrar; nada é monitorado fora da sessão |

## Arquitetura

Workspace Cargo com o painel, o app do aluno, a central e o instalador, mais o agente à parte:

```
Atalaia/
├── crates/
│   ├── core/        atalaia-core: modelos, estado da sala, catálogo de proibidos, SUAP e relatório (sem UI)
│   ├── central/     atalaia-central: recebe os agentes (TLS, WebSocket), sessões e registro com cadeia de hash
│   ├── professor/   binário `atalaia` (painel do professor, com a central dentro)
│   ├── aluno/       binário `atalaia-aluno` (app do aluno)
│   └── instalador/  binário `atalaia-instalador` (liga um PC a uma sala e a uma cadeira)
├── agente/          agente do estudante, para Windows e Ubuntu (serviços núcleo e vigia)
├── ui/              Slint compartilhado: tema, marca, componentes, ícones e fontes
├── instalacao/      Setup do Windows e pacotes .deb do Ubuntu
├── bench/           medições e a banca simulada, que roda no GitHub Actions
├── docs/            casos de uso, diagramas, arquitetura, protocolo, privacidade, design e relatórios
└── atalaia/, tests/ protótipo em Python, só como referência
```

```mermaid
flowchart LR
    AG["Agente<br/>(Windows ou Ubuntu)<br/>processos, sites, dispositivos"]
    APP["App do aluno<br/>(Slint)"]
    CEN["atalaia-central<br/>TLS, sessões, registro"]
    VIVO["ao_vivo.rs"]
    SALA["atalaia_core::Sala<br/>estado da tela"]
    PROF["Painel do professor<br/>(Slint)"]
    SUAP["SUAP<br/>turmas e diários"]

    AG <-- "rede local" --> CEN
    AG <-- "canal local" --> APP
    CEN <--> VIVO
    VIVO --> SALA
    SUAP --> SALA
    SALA --> PROF
    PROF -- "ações" --> VIVO
```

## Desenvolvimento

Requisitos: Rust stable ≥ 1.95 ([rustup.rs](https://rustup.rs)). No Linux, compilador C e as bibliotecas de desenvolvimento do Slint (fontconfig, xkbcommon e Wayland ou X11).

```sh
cargo run -p atalaia          # painel do professor
cargo run -p atalaia-aluno    # app do aluno
cargo test                    # testes
cargo build --release         # executáveis em target/release/
```

A versão de demonstração ("Atalaia Demo") tem turmas, avaliações e ocorrências simuladas:

```sh
cargo run -p atalaia --features demonstracao
cargo run -p atalaia-aluno --features demonstracao
```

<details>
<summary>Variáveis de ambiente</summary>

`ATALAIA_CENA`, `ATALAIA_SIMULADO` e `ATALAIA_SESSAO_SIMULADA` só valem na versão de demonstração.

| Variável | Efeito |
| --- | --- |
| `ATALAIA_CENA` | Abre o app direto em uma tela específica. As cenas estão em `crates/professor/src/cenas.rs` e `crates/aluno/src/cena.rs`. |
| `ATALAIA_TEMA` | Força o tema: `claro` ou `escuro`. Sem ela, segue o sistema. |
| `ATALAIA_SIMULADO` | Com `1`, o painel não liga a central e mostra a sala simulada. |
| `ATALAIA_SESSAO_SIMULADA` | Com `1`, o app do aluno se liga a uma sessão de exemplo como se o agente o tivesse aberto. |
| `ATALAIA_DADOS` | Pasta da central (banco, certificado, capturas). Sem ela: `%LOCALAPPDATA%\Atalaia\painel` ou `~/.local/share/atalaia-painel`. |

No PowerShell: `$env:ATALAIA_TEMA="claro"; cargo run -p atalaia`.

</details>

## Documentação

| Para quem | Documento |
|---|---|
| Quem instala | [`docs/instalacao.md`](docs/instalacao.md) |
| Quem quer entender o sistema | [`docs/casos-de-uso.md`](docs/casos-de-uso.md), [`docs/casos-de-uso-expandidos.md`](docs/casos-de-uso-expandidos.md) |
| Quem mexe no código | [`docs/INTEGRACAO.md`](docs/INTEGRACAO.md), [`docs/arquitetura.md`](docs/arquitetura.md), [`docs/diagrama-de-classes.md`](docs/diagrama-de-classes.md), [`docs/diagramas-de-sequencia.md`](docs/diagramas-de-sequencia.md), [`docs/protocolo.md`](docs/protocolo.md), [`docs/decisoes.md`](docs/decisoes.md) |
| Design e identidade visual | [`docs/DESIGN.md`](docs/DESIGN.md) |
| Privacidade e segurança | [`docs/privacidade.md`](docs/privacidade.md), [`docs/burlas.md`](docs/burlas.md), [`docs/relatorio-brechas.md`](docs/relatorio-brechas.md) |
| Estudantes | [`docs/aviso-aos-estudantes.md`](docs/aviso-aos-estudantes.md) |
| Resultados dos testes | [`docs/relatorio-testes-0.4.2.md`](docs/relatorio-testes-0.4.2.md), [`docs/relatorio-ubuntu.md`](docs/relatorio-ubuntu.md), [`docs/relatorio-agente.md`](docs/relatorio-agente.md), [`docs/relatorio-sites-permitidos.md`](docs/relatorio-sites-permitidos.md), [`bench/banca/RESULTADOS.md`](bench/banca/RESULTADOS.md) |

## Créditos e licenças

- Código sob a [licença MIT](LICENSE).
- Interface com [Slint](https://slint.dev), nativa, sem webview.
- Identidade visual do *Manual de Aplicação da Identidade Visual para os Setores do IFRN*: verde `#2f9e41`, vermelho `#cd191e` e a assinatura de setor.
- Fonte [Open Sans](https://fonts.google.com/specimen/Open+Sans), embutida no app (SIL OFL 1.1, em `ui/fonts/`).
- Ícones [Solar](https://icon-sets.iconify.design/solar/) (estilo Bold), de [480 Design](https://www.figma.com/community/file/1166831539721848736), licença [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
- Marcas do catálogo de proibidos e do banner da biblioteca [Simple Icons](https://simpleicons.org) ([CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/)); as que faltam viram monogramas.
