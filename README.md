<p align="center">
  <img src="docs/imagens/banner.png" alt="Atalaia: monitoramento de avaliações práticas no laboratório. Planta da sala com os computadores e um aviso crítico no PC17." width="100%">
</p>

<p align="center">
  <a href="https://github.com/1Rodrigues/Atalaia/releases/tag/v0.5.1"><img src="https://img.shields.io/badge/vers%C3%A3o-0.5.1-2f9e41?style=flat-square" alt="Versão 0.5.1"></a>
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
  <a href="#telas">Telas</a> ·
  <a href="#instalação-e-uso">Instalar</a> ·
  <a href="#instalação-e-uso">O que faz</a> ·
  <a href="#requisitos-e-limites-da-versão">Edital</a> ·
  <a href="#arquitetura-e-tecnologias">Arquitetura</a> ·
  <a href="#compilar-e-testar">Desenvolvimento</a> ·
  <a href="#documentação-complementar">Documentação</a>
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

## Telas

<p align="center">
  <img src="docs/imagens/tela-painel.png" alt="Painel ao vivo: planta do Laboratório 03 com o estado de cada aluno, cronômetro, presença e atividade da sala" width="100%">
  <br><sub>Avaliação ao vivo: a planta do laboratório, o cronômetro e a atividade da sala.</sub>
</p>

<table>
  <tr>
    <td width="33%" align="center"><img src="docs/imagens/tela-regras.png" alt="Preparação: sites permitidos, regras e grupos de proibidos"><br><sub>Sites permitidos e regras</sub></td>
    <td width="33%" align="center"><img src="docs/imagens/tela-aluno.png" alt="Detalhes de um aluno com a linha do tempo das ocorrências e as ações do professor"><br><sub>Detalhes do aluno</sub></td>
    <td width="33%" align="center"><img src="docs/imagens/tela-fim.png" alt="Fim da avaliação com o relatório em PDF, presença e ocorrências"><br><sub>Fim da avaliação e relatório</sub></td>
  </tr>
</table>

<sub>Capturas da versão de demonstração, com dados simulados.</sub>

## Em números

| | Windows | Ubuntu |
|---|---|---|
| CPU do agente no PC do aluno, em avaliação | **≈ 0,6 %** | **≈ 0,4 a 0,5 %** |
| Memória do agente | **≈ 13 MiB** (privada) | **6 MiB** (residente) |
| Programa proibido aberto → percebido | — | **0 a 1 ms** (aviso do kernel) |

**125** sites, programas e extensões no catálogo de proibidos, cada um com a sua marca. Nenhuma configuração por professor: entra com o SUAP e inicia.
Medições em [relatório Windows de 28/11](https://github.com/1Rodrigues/Atalaia/blob/fc3a680/docs/relatorio-testes-0.4.2.md) e [`docs/relatorio-ubuntu.md`](docs/relatorio-ubuntu.md).


Painel do professor e agente do estudante para acompanhar computadores do laboratório durante avaliações práticas. Projeto para o **I Desafio NADIC**, IFRN – Campus Pau dos Ferros, Edital nº 01/2026.

**Plataformas: Windows 10/11 e Ubuntu 22.04 ou mais novo, de 64 bits.** No Ubuntu, captura e leitura das janelas usam X11; Wayland tem limitações descritas no guia. O código está organizado na branch `main`.

## Código e versões

- [Código-fonte e histórico](https://github.com/1Rodrigues/Atalaia).
- [Versão 0.5.1](https://github.com/1Rodrigues/Atalaia/releases/tag/v0.5.1): `Atalaia-Setup-0.5.1.exe`, `atalaia-painel_0.5.1_amd64.deb` e `atalaia-agente_0.5.1_amd64.deb`.
- [Todas as versões publicadas](https://github.com/1Rodrigues/Atalaia/releases).
- [Compilação a partir do código-fonte](#compilar-e-testar).

## Arquitetura e tecnologias

A central roda dentro do painel da mesa. Cada PC de aluno inicia a conexão com ela pela rede local; o professor acompanha as ocorrências e envia comandos. SUAP é opcional: a entrada manual permite usar a solução sem internet.

```mermaid
flowchart LR
    subgraph mesa["Mesa do professor"]
        painel["Painel Slint"]
        central["Central Rust"]
        dados[("SQLite e capturas")]
        painel <--> central
        central --> dados
    end
    subgraph pc["PC do aluno · Windows ou Ubuntu"]
        agente["Agente: núcleo e vigia"]
        app["App do aluno"]
        agente <-->|"Canal local: pipe ou socket Unix"| app
    end
    agente <-->|"LAN · TLS e WebSocket"| central
    suap["SUAP opcional"] <-->|"HTTPS · login e turmas"| painel
```

O [Cargo.toml](Cargo.toml) lista **seis crates**; agente e biblioteca de sessão complementam a solução:

| Componente | Responsabilidade |
|---|---|
| `crates/core` · `atalaia-core` | Estado da sala, modelos e relatórios PDF/CSV. |
| `crates/central` · `atalaia-central` | Comunicação, pareamento, sessões, comandos, banco e integridade. |
| `crates/suap` · `atalaia-suap` | Autenticação e turmas/alunos do SUAP. |
| `crates/professor` · `atalaia` | Interface do professor e central embutida. |
| `crates/aluno` · `atalaia-aluno` | Identificação, aviso, pílula e ações do aluno. |
| `crates/instalador` · `atalaia-instalador` | Instalação do aluno com chave, laboratório e cadeira. |
| `agente/` · compilado à parte | Serviços, detectores, recuperação e fila de eventos. |
| `agente/sessao/` · biblioteca compartilhada | Canal com o app, captura e acesso às janelas no Windows e no Linux/X11. |

Tecnologias: **Rust** (edições 2024/2021), **Slint 1.19**, APIs **Win32/ETW/UI Automation**, **systemd, netlink/BPF e X11** no Ubuntu, **rustls/ring** para TLS, **tungstenite** para WebSocket e **rusqlite/SQLite** para registros. A mesa usa 8443/TCP e descoberta autenticada em 48555/UDP. O agente confere o certificado da mesa e mantém uma fila limitada de eventos até a confirmação.

## Instalação e uso

No Windows, o mesmo Setup instala os dois papéis. Como administrador, instale primeiro a **mesa**, escolhendo o laboratório; o Setup grava a chave ao lado do instalador. Depois, em cada **PC do aluno**, use Setup e chave na mesma pasta e escolha laboratório/cadeira. Mesa e alunos devem estar na mesma rede local; alunos usam contas comuns do Windows.

No Ubuntu, instale os pacotes `.deb` da mesa e do aluno e prepare a chave conforme o [guia Ubuntu](docs/instalacao.md#ubuntu).

Passos completos, atualização, desinstalação e problemas comuns: [guia de instalação](docs/instalacao.md).

```mermaid
flowchart TD
    mesa["Instalar a mesa e gerar a chave"] --> alunos["Instalar os alunos: laboratório e cadeira"]
    alunos --> turma["Professor entra e escolhe ou cria a turma"]
    turma --> regras["Continuar → Regras da avaliação"]
    regras --> iniciar["Continuar → Iniciar avaliação → Confirmar"]
    iniciar --> identificar["Aluno se identifica e confirma ciência"]
    identificar --> acompanhar["Acompanhar máquinas e ocorrências"]
    acompanhar --> encerrar["Encerrar e exportar PDF ou CSV"]
```

1. No Windows, entre no computador com a matrícula de professor de **7 dígitos** e abra **Atalaia**. O painel verifica a conta Windows antes de oferecer qualquer entrada; contas de aluno não podem usá-lo, inclusive sem SUAP. Depois, use **Entrar sem o SUAP** para avaliar offline ou autentique-se no SUAP. No Ubuntu, a conta precisa pertencer ao grupo `atalaia` configurado pelo técnico.
2. Escolha uma turma ou **Criar turma à mão**. Confira os PCs na planta e a lista de matrículas/nomes.
3. Clique em **Continuar** e revise **Liberados**, **Proibidos** e as opções de monitoramento. Para os testes abaixo, mantenha ChatGPT e Discord proibidos; habilite bloqueio ativo para demonstrar fechamento.
4. Clique em **Continuar** para abrir a sala, depois em **Iniciar avaliação** e **Confirmar**. O agente abre o app do aluno, que se identifica e confirma **Estou ciente**. Nome digitado fora da lista aparece como não conferido.
5. Acompanhe a atividade e os detalhes do aluno. Marcar uma ocorrência como vista não apaga seu registro.

### Reproduzir três detecções

Execute em equipamento próprio ou laboratório autorizado, um caso por vez. Confira aluno, máquina, horário e descrição no painel.

| Tentativa | Ação | Resultado a conferir |
|---|---|---|
| Programa proibido | Abrir Discord, instalado e incluído em **Proibidos**. | Ocorrência do programa; com bloqueio ativo, encerramento. |
| Serviço de IA | No Edge (Windows) ou Firefox/Chrome (Ubuntu), tentar abrir `https://chatgpt.com`. | Registro da tentativa e fechamento/bloqueio conforme as regras. |
| Desconexão | Desconectar a rede do aluno por mais de sete segundos e reconectar. | Máquina desconectada, ocorrência de perda de resposta e recuperação. |

A triagem do item 8.2.2 também inclui **ativar plugin de IA na IDE** e **tentar encerrar o agente**. Nesses casos, observe o registro no painel: instalação de uma extensão e acesso negado pelo Windows, isoladamente, não comprovam a detecção de uso ou de tentativa de interrupção.

### Encerrar e exportar

Use **Encerrar avaliação** e **Avaliação → Relatório…**. **Exportar planilha (CSV)** e **Exportar PDF** geram arquivos com identificação e histórico. Confira se os três casos aparecem no arquivo. Escolha **Por aluno** ou **Por máquina** e selecione uma linha para exportar seu histórico; **Exportar todos** inclui a avaliação inteira. Em **Avaliações anteriores**, a exportação respeita o aluno e os filtros selecionados. O hash exibido é o da avaliação completa, inclusive em um recorte.

Ao exportar, escolha a pasta na janela **Salvar**; o painel sugere a pasta `Atalaia` dentro de `Documentos` ou `Documents`. O aviso oferece **Abrir**. As avaliações guardadas ficam em **Avaliações anteriores**.

## Requisitos e limites da versão

A tabela descreve os recursos implementados e suas limitações. Os testes de Windows e Ubuntu estão resumidos abaixo; os resultados correspondem às versões e aos ambientes indicados.

| Item do edital | Situação |
|---|---|
| 3.2(a) · Processos | Detecção contínua e lista configurável em Windows e Ubuntu; no Linux, eventos do kernel e varredura de processos. |
| 3.2(b) · Rede | Windows: DNS/rede por ETW, domínios e abas; políticas de navegador quando habilitadas. Ubuntu: captura de DNS e SNI, associação ao processo e políticas de navegador; não lê conteúdo HTTPS. |
| 3.2(c) · Interrupção | Serviços núcleo/vigia e detecção de falta de sinal. Silêncio não distingue imediatamente queda de rede, travamento e desligamento abrupto. |
| 3.2(d) · Painel | Planta, estados e atividade ligados à central em tempo real. |
| 3.2(e) · Registro | SQLite na mesa, data/hora, máquina, descrição e cadeia de hash. O protocolo do aluno não oferece exclusão; veja os limites de acesso local em [Privacidade](#privacidade). |
| 3.2(f) · Relatório | PDF/CSV com identificação, agrupamento por aluno/máquina e exportação da linha selecionada. O histórico anterior exporta a seleção e os filtros da tela. |
| 3.2(g–h) · LAN e instalação | Modo manual sem SUAP; Setup Windows e pacotes `.deb` Ubuntu, com guia para mesa/aluno. |
| 3.3(a) · Plugins | Extensões e sinais de ativação em editores compatíveis. A presença da extensão não comprova seu uso. |
| 3.3(b) · Captura | Windows e Ubuntu/X11: prévia local e envio da mesma imagem após autorização do aluno; recusa, expiração ou fim da avaliação descartam a imagem. Wayland não oferece a mesma captura. |
| 3.3(c) · Bloqueio ativo | Encerramento automático/manual de programas no Windows e no Ubuntu. |
| 3.3(d) · USB, VM, usuário | Detectores de USB, virtualização e sessões no Windows e no Ubuntu; evidências e limites nos relatórios de cada plataforma. |
| 3.3(e) · Windows/Linux | Windows 10/11 e Ubuntu 22.04+. Fluxo real relatado em VMs Ubuntu 24.04; X11 para captura/janelas, com aviso de limitação em Wayland. |
| 3.3(f) · Matrícula | Identificação por máquina, recusa de duplicidade e autorização de retorno; nome digitado não autentica identidade. |
| 3.3(g) · Sessão | Detectores e identificação do usuário seguem a avaliação. Fora dela, núcleo e vigia mantêm apenas a comunicação e os dados técnicos da máquina. |

Mensagens, chamados, entrega, cancelamento da prova de um aluno pelo professor e bloqueio de tela são recursos adicionais. Transmissão da tela do professor está fora desta entrega e não é requisito do edital.

### Evidências de testes

Os [testes 0.4.0](https://github.com/1Rodrigues/Atalaia/blob/fc3a680/docs/relatorio-testes-0.4.0.md) e [0.4.1](https://github.com/1Rodrigues/Atalaia/blob/fc3a680/docs/relatorio-testes-0.4.1.md), preservados no histórico do Git, relatam instalação/ciclo em VMs Windows 10. As [correções de 28/11](https://github.com/1Rodrigues/Atalaia/blob/fc3a680/docs/relatorio-testes-0.4.2.md) foram conferidas em três VMs Windows 11, com Setup 0.4.1 e executáveis substituídos. A carga de 40 agentes inclui **38 clientes simulados**; as 30 tentativas no Edge repetem um cenário, não são 30 casos distintos.

O [relatório Ubuntu](docs/relatorio-ubuntu.md) registra o agente real, testes automatizados e o roteiro em duas VMs Ubuntu 24.04, com pacotes 0.4.2, instalação, três detecções, captura, exportação e remoção. São evidências anteriores ao pacote 0.5.1; não equivalem a uma nova validação integral dessa release.

Os relatórios registram as versões testadas, falhas e casos não executados. Testes automatizados estão em [crates/central/tests](crates/central/tests), [agente/src](agente/src) e [crates/suap/tests](crates/suap/tests).

## Privacidade

O uso previsto é durante avaliações nos laboratórios, com informação prévia aos estudantes. Eventos e capturas são enviados à mesa pela LAN; SUAP é opcional para login/turmas. Não há keylogger, coleta da área de transferência, áudio ou webcam. A captura é pontual: a imagem é tirada ao receber o pedido do professor, permanece apenas na memória do PC do aluno e é mostrada em uma prévia. O aluno autoriza o envio dessa mesma imagem ou recusa. Sem resposta em até 45 segundos, ou com o fim da avaliação, a imagem é descartada sem envio à mesa.

O histórico acessado pelo painel é separado pela matrícula autenticada no SUAP. No Windows, abrir o painel exige uma conta com matrícula de 7 dígitos; esse formato é o critério adotado pelo laboratório e não uma comprovação de cargo docente. A preparação da mesa pelo técnico exige elevação de administrador. Uma entrada manual permite avaliar offline, mas não assume a identidade de professores autenticados: seu histórico fica acessível durante essa entrada, devendo ser exportado antes de sair. Registros antigos sem matrícula vinculada não são atribuídos automaticamente a quem entrar.

No Ubuntu, a pasta da mesa é restrita ao root e ao grupo `atalaia`, conforme o [guia](docs/instalacao.md#ubuntu).

Limites de privacidade: [capturas](agente/sessao/src/windows/tela.rs) e títulos podem conter conteúdo pessoal. A autorização do aluno não garante que a imagem esteja livre desse conteúdo. O Setup ainda concede `users-modify` à [pasta da mesa](instalacao/windows/setup/atalaia.iss): a separação por matrícula no aplicativo não protege contra acesso direto aos arquivos pelo Windows. A cadeia de hash detecta alterações, mas não impede exclusão do banco.

Com bloqueio ativo e política de navegador, o agente altera temporariamente configurações gerenciadas de domínios, DNS sobre HTTPS, QUIC e assistentes. As [rotinas de restauração](agente/src/win/navegadores.rs) preservam o diário de recuperação quando ocorre uma falha. No Windows, o desinstalador verifica a restauração antes de permitir a remoção dos executáveis. O histórico da mesa é preservado pelo desinstalador; avaliações antigas podem ser apagadas pelo professor responsável ou pelo prazo de guarda configurado.

## Compilar e testar

Use Rust stable compatível com manifestos/lockfiles. No Linux, também são necessárias as dependências do backend Slint escolhido (compilador C, fontconfig, xkbcommon e Wayland/X11).

```sh
cargo build --release --locked
cargo build --release --locked --manifest-path agente/Cargo.toml
cargo run --locked -p atalaia
cargo test --locked -p atalaia-core -p atalaia-central -p atalaia-suap
cargo test --locked --manifest-path agente/Cargo.toml
```

Binários do workspace: `target/release/`; agente: `agente/target/release/`. O app do aluno normal é iniciado pelo agente. O [Setup](instalacao/windows/setup/atalaia.iss) e o [workflow](.github/workflows/interface.yml) definem o empacotamento Windows; os [scripts de pacotes `.deb`](instalacao/linux/deb/) preparam a distribuição Ubuntu.

Compilações com `--features demonstracao` oferecem dados fictícios identificados como **Atalaia Demo**. `ATALAIA_SIMULADO=1` simula a sala sem central; `ATALAIA_SESSAO_SIMULADA=1` simula a sessão do aluno. Esses modos não comprovam detecções reais.

## Uso de inteligência artificial

A equipe utilizou **Claude Code** e **Codex** como apoio à implementação, inclusive para gerar trechos de código, e à automação de testes repetidos em máquinas virtuais. Na produção do vídeo, utilizou assistência de IA para elaborar o roteiro e auxiliar na montagem e nos ajustes de edição. **A narração final é humana.**

## Créditos e licenças

O código próprio tem licença [MIT](LICENSE). As licenças de terceiros continuam aplicáveis aos respectivos componentes. A lista identifica dependências diretas e recursos incorporados; não substitui os avisos do pacote nem comprova compatibilidade integral da distribuição.

### Interface e recursos

| Recurso | Origem, licença e atribuição |
|---|---|
| Slint 1.19 · SixtyFPS GmbH | [Licenças](https://github.com/slint-ui/slint/tree/v1.19.0/LICENSES): alternativas GPL-3.0-only, Royalty-free 2.0 ou comercial. A [Royalty-free 2.0](https://github.com/slint-ui/slint/blob/v1.19.0/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md) permite distribuição desktop sob suas condições de atribuição. |
| Solar Bold · 480 Design | [Solar via Iconify](https://icon-sets.iconify.design/solar/), CC BY 4.0. SVGs separados, nomes/cor adaptados; [atribuição](ui/icons/LICENSE-SOLAR.txt). |
| Open Sans · Open Sans Project Authors | Fontes incorporadas, [SIL OFL 1.1](ui/fonts/OFL.txt), copyright 2020. |
| Simple Icons | [Registro local](ui/marcas/README.md), [CC0 1.0](https://github.com/simple-icons/simple-icons/blob/develop/LICENSE.md). A licença dos SVGs não concede direitos sobre marcas. |
| XP.css · Adam Hammad e Jordan Scales | CSS do protótipo Python, baseado em 98.css. [MIT preservada](atalaia/painel/web/xp/LICENSE-XP.css.txt), [origem](https://github.com/botoxparty/XP.css). A licença do CSS não estabelece, por si só, a licença das fontes WOFF do diretório. |
| Identidade IFRN | Referência: Manual de Aplicação da Identidade Visual para os Setores do IFRN (ASCE). MIT do código não relicencia sinais institucionais. |

<a href="https://slint.dev"><img src="https://raw.githubusercontent.com/slint-ui/slint/v1.19.0/logo/MadeWithSlint-logo-whitebg.png" alt="Made with Slint" width="180"></a>

A alternativa de atribuição pelo selo Slint exige uma página publicamente acessível. A licença também prevê atribuição pelo widget `AboutSlint` em uma tela acessível do aplicativo.

### Bibliotecas Rust do painel, central e agente

Manifestos: [workspace](Cargo.toml), crates da arquitetura acima, [agente](agente/Cargo.toml) e [sessão](agente/sessao/Cargo.toml). Versões resolvidas/transitivas: [Cargo.lock](Cargo.lock) e [agente/Cargo.lock](agente/Cargo.lock).

| Dependências diretas | Licença declarada nas fontes consultadas |
|---|---|
| [serde](https://crates.io/crates/serde), [serde_json](https://crates.io/crates/serde_json), [chrono](https://crates.io/crates/chrono), [rand](https://crates.io/crates/rand), [base64](https://crates.io/crates/base64) | MIT OR Apache-2.0 |
| [rcgen](https://crates.io/crates/rcgen), [tungstenite](https://crates.io/crates/tungstenite), [ureq](https://crates.io/crates/ureq), [windows](https://crates.io/crates/windows), [windows-sys](https://crates.io/crates/windows-sys) | MIT OR Apache-2.0 |
| [rustls](https://crates.io/crates/rustls) | Apache-2.0 OR ISC OR MIT |
| [ring](https://github.com/briansmith/ring/blob/main/LICENSE) | Apache-2.0 AND ISC; conservar os avisos dos componentes incluídos. |
| [rusqlite](https://crates.io/crates/rusqlite), [rfd](https://crates.io/crates/rfd), [winresource](https://crates.io/crates/winresource) | MIT. `rusqlite` incorpora SQLite via `libsqlite3-sys`. |
| [rpassword](https://crates.io/crates/rpassword) | Apache-2.0 |
| [jpeg-encoder](https://crates.io/crates/jpeg-encoder) | (MIT OR Apache-2.0) AND IJG. This software is based in part on the work of the Independent JPEG Group. |
| [libc](https://crates.io/crates/libc), [x11rb](https://crates.io/crates/x11rb) | MIT OR Apache-2.0; chamadas do sistema e integração X11 no Linux. |
| slint e slint-build | Alternativas descritas na tabela da interface. |

### Protótipo, experimentos e ferramentas

O protótipo Python tem dependências no [pyproject.toml](pyproject.toml) e em [requirements.txt](requirements.txt): [aiohttp](https://pypi.org/project/aiohttp/) (Apache-2.0), [psutil](https://pypi.org/project/psutil/) (BSD-3-Clause), [cryptography](https://pypi.org/project/cryptography/) (Apache-2.0 OR BSD-3-Clause), [fpdf2](https://pypi.org/project/fpdf2/) (LGPL-3.0-or-later), [mss](https://pypi.org/project/mss/) (MIT) e [Pillow](https://pypi.org/project/Pillow/) (MIT-CMU). Não são a implementação Rust do painel entregue.

Testes/empacotamento Python declaram [pytest](https://pypi.org/project/pytest/), [pytest-asyncio](https://pypi.org/project/pytest-asyncio/), [Hypothesis](https://pypi.org/project/hypothesis/), [PyInstaller](https://pypi.org/project/pyinstaller/) e [setuptools](https://pypi.org/project/setuptools/). Experimentos em [bench/](bench/) usam [Electron](https://github.com/electron/electron/blob/main/LICENSE), [eframe/egui](https://github.com/emilk/egui/blob/main/LICENSE-MIT), [tao](https://crates.io/crates/tao), [wry](https://crates.io/crates/wry), [aes](https://crates.io/crates/aes), [aes-gcm](https://crates.io/crates/aes-gcm), [hkdf](https://crates.io/crates/hkdf), [libc](https://crates.io/crates/libc) e [sha2](https://crates.io/crates/sha2); scripts usam [Playwright](https://github.com/microsoft/playwright-python) e [pywebview](https://github.com/r0x0r/pywebview/blob/master/LICENSE). Esses projetos mantêm suas próprias licenças/transitivas e não integram o Setup Rust apenas por estarem no repositório. A distribuição desses componentes está sujeita às respectivas licenças, incluindo LGPL do fpdf2 e a [exceção do PyInstaller](https://github.com/pyinstaller/pyinstaller/blob/develop/COPYING.txt).

Referências de projeto também registradas na documentação: Veyon como inspiração para ações do professor; `emilkowalski/skills` no [plano visual histórico](https://github.com/1Rodrigues/Atalaia/blob/fc3a680/docs/PLANO.md); `mgifford/accessibility-skills` nas [diretrizes de acessibilidade](https://github.com/1Rodrigues/Atalaia/blob/fc3a680/docs/DESIGN.md); e os projetos consultados na [pesquisa SUAP](https://github.com/1Rodrigues/Atalaia/blob/fc3a680/docs/suap.md#projetos-consultados). Essas referências orientaram comportamento e desenho do projeto.

O instalador usa [Inno Setup, de Jordan Russell e Martijn Laan](https://jrsoftware.org/files/is/license.txt). Os relatos de automação utilizam QEMU/KVM, Wine e cargo-xwin. As licenças e os avisos das dependências transitivas também se aplicam aos componentes incorporados na distribuição.

## Documentação complementar

- [Instalação da mesa e dos PCs de alunos](docs/instalacao.md).
- [Casos de uso e fluxos principais](docs/casos-de-uso.md).
- [Evidências de instalação e testes no Ubuntu](docs/relatorio-ubuntu.md).
- [Diagramas de sequência e estados](docs/diagramas-de-sequencia.md).
