# Integração da interface com o agente

Plano combinado em 24/11/2026. A interface Slint (`crates/`) deixa de ser simulada e passa a
conversar com o agente para Windows (`agente/`). O contrato entre os dois lados está em
[`protocolo.md`](protocolo.md#extensões-da-integração-v1--recursos). Quem terminar uma tarefa marca
o `[x]` no mesmo commit.

## Onde estamos

| | |
|---|---|
| Repositório | `github.com/1Rodrigues/Atalaia` |
| Branch de trabalho | `feature/prototipo-interface` (**os dois trabalham nela**) |
| Ponto de partida | commit `c1988a1`, o merge que trouxe o agente para a branch da interface |
| Interface | última tag `v0.2.0-prototipo.2` (`9920f06`); crates em `0.1.0` |
| Agente | `0.2.0`, vindo de `feature/sites-permitidos` (`b0f18e3`, PR #3), com o histórico preservado |
| Painel Python | `atalaia/painel`, mantido só como referência até a central em Rust ficar pronta |
| Próxima versão | `v0.3.0`: primeira em que a interface conversa com o agente de verdade |

As linhas de `main`/`develop`, do agente e da interface não tinham ancestral comum. Por isso o
merge foi feito com `--allow-unrelated-histories`, e o mesmo vai valer para levar a branch à
`develop` no fim.

## Decisões

- **Central em Rust**, dentro do app do professor. O protocolo v1 fica como está; o resto é acréscimo.
- **O app do aluno (Slint) vira o auxiliar** que o agente abre na sessão do estudante. A matrícula
  vem do login do Windows, e o aluno só confirma "Você é Fulano?".
- **Entram:** mensagem, chamar professor, terminei, captura sob demanda, bloquear telas, encerrar
  processo, pausar, ver e fechar abas do navegador, janela em foco na grade.
- **Saem:** transmitir tela e texto colado.
- **Sites proibidos:** registrar, fechar a aba (UI Automation, sem firewall nem `hosts`) e abrir a
  página "Este site é bloqueado pelo Atalaia".
- **Lugar da máquina:** escolhido na instalação (laboratório e número do PC), com a planta de
  referência. A central usa esse lugar, e o professor pode mover.
- **SUAP continua simulado** por enquanto. O real fica para quando tivermos uma conta de professor para testar.
- **Pausa:** congela o cronômetro e cobre a tela dos alunos com "Avaliação pausada", para ninguém
  seguir fazendo a prova com o tempo parado. Os detectores continuam ligados, para a pausa não
  virar uma brecha. Retomar libera as telas.
- **Privacidade:** a janela em foco e as abas passam a ser coletadas durante a prova. O aviso ao
  aluno e o `privacidade.md` precisam dizer isso.

## Quem faz o quê

### Rodrigues: agente (`agente/`)

Tudo o que roda no Windows do aluno.

- [x] `ola` com `local` e `recursos`; `instalar --laboratorio LAB3 --pc 12` grava o lugar na configuração
- [ ] Pausa pelo campo `sessao.pausada` (o `estado` continua `iniciada`; a pausa cobre a tela e os detectores seguem ligados) e `limite` atualizado ("mais tempo")
- [ ] Repassar ao app do aluno: `sessao`, `aluno`, `mensagem`, `bloquear_tela`, `chamado_atendido`, `site_bloqueado`
- [ ] Receber do app do aluno e virar evento: `ciente`, `chamar`, `cancelar_chamado`, `terminei`, `nao_sou_eu`
- [ ] Abrir o `atalaia-aluno.exe` no lugar do auxiliar Win32, conferindo o executável como hoje
- [ ] Biblioteca `agente/sessao` (roda na sessão do aluno), chamada pelo app do aluno:
  - [ ] captura de tela em JPEG
  - [ ] janela em foco (`programa`, `titulo`)
  - [ ] abas dos navegadores por UI Automation (Chrome, Edge, Firefox)
  - [ ] fechar aba por título e abrir `bloqueado.html` no lugar
- [ ] Comandos `encerrar` (por pid), `abas`, `fechar_aba`, `captura`
- [ ] Política: `fechar_abas`, `pagina_bloqueio`, `detectar_usb`, `detectar_vm`, `detectar_extensoes`
- [ ] Banca: casos novos (aba fechada, captura, encerrar, pausa)

### Kellyson: central, painel do professor e app do aluno (`crates/`)

- [x] `crates/central`: porte de `atalaia/painel/central.py`, `banco.py`, `certificado.py`, `farol.py` e `comum/pareamento.py`
  - [x] TLS com certificado próprio, WebSocket, desafio HMAC, descoberta UDP
  - [x] SQLite com gatilhos que recusam `UPDATE`/`DELETE` e a cadeia de hash; "Conferir" (falta o botão no painel)
  - [x] comandos com resposta (`id`), sessões, pausa, mais tempo, política, `aluno` como resposta à `identificacao`
  - [x] teste com o agente de verdade (`crates/central/tests/agente_real.rs`) e CI (`.github/workflows/central.yml`)
- [x] Painel: trocar o `Sala::passo()` simulado pela central (`crates/professor/src/ao_vivo.rs`; `ATALAIA_SIMULADO=1` volta à demonstração)
  - [x] gravidades: `info` → Info, `aviso` → Alerta, `alerta` → Crítico
  - [x] eventos novos do agente aparecem com a descrição dele (IA local, VPN, relógio, agente caiu...)
  - [x] máquina na planta pelo `local`; sem `local` (ou de outro laboratório), ocupa o primeiro assento livre
  - [ ] professor mover a máquina para outro assento (`Central::mover` já existe; falta na tela)
  - [x] código de pareamento para a instalação (Configurações → Conta → Laboratório → Salvar)
  - [x] ações ligadas à central: iniciar, pausar, retomar, mais tempo, encerrar, visto, chamado atendido, mensagem, bloquear telas, encerrar processo, captura; regras reenviadas quando as listas mudam
  - [ ] mostrar a imagem da captura nos detalhes (hoje salva o arquivo e oferece "Abrir")
  - [x] esconder o botão do que não estiver em `recursos` (mensagem, bloquear, encerrar, captura); tirar transmissão e colagem
  - [x] relatório com o hash final (PDF e CSV)
- [ ] App do aluno como cliente do canal nomeado (o mock fica para a demonstração)
- [ ] Instalador: tela de laboratório e PC com a planta, que chama `atalaia-agente instalar`
- [ ] SUAP real: login do professor, turmas do dia e alunos (**adiado**; segue simulado)
- [ ] Aviso ao aluno e `docs/privacidade.md` com a janela em foco, as abas e a captura

## Ordem

| Quando | O quê |
|---|---|
| 24/11 | Merge do agente, contrato no `protocolo.md`, este plano |
| 25–27/11 | Os dois em paralelo, cada um nas suas pastas, seguindo o contrato |
| 27/11 | Primeira conversa de ponta a ponta: agente numa VM Windows falando com a central em Rust |
| 28/11 | Testes no laboratório ou em VMs na mesma rede; correções |
| 29/11 | `release/0.3.0` → `main`, tag `v0.3.0`, `main` de volta para a `develop` |
| 30/11 | Entrega |

Enquanto a central em Rust não fica pronta, o agente pode ser testado contra o painel Python. As
extensões são acréscimos, e ele ignora o que não conhece.

## Git e GitHub

Primeira vez:

```sh
git fetch origin
git switch feature/prototipo-interface      # ou: git switch -c feature/prototipo-interface origin/feature/prototipo-interface
```

No dia a dia:

```sh
git pull --rebase origin feature/prototipo-interface   # sempre antes de começar e antes de enviar
# ... trabalho, commits pequenos ...
git push origin feature/prototipo-interface
```

Regras:

- **Cada um nas suas pastas.** Rodrigues: `agente/`, `bench/banca/`, `docs/arquitetura.md`.
  Kellyson: `crates/`, `ui/`. Arquivos dos dois (`docs/protocolo.md`, este plano, `README.md`): só
  depois de avisar no grupo.
- **Mudança no contrato** (`docs/protocolo.md`): avisar antes, mudar o documento e o código no mesmo commit.
- **Nada de `push --force`** nesta branch. Se o `pull --rebase` der conflito, resolver e seguir;
  se for em arquivo do outro, chamar o outro.
- **Commits em português**, com o prefixo e a área: `funcionalidade(agente): ...`,
  `correção(agente): ...`, `funcionalidade(interface): ...`, `funcionalidade(central): ...`,
  `documentação: ...`, `testes: ...`.
- **Banca:** todo push que mexe em `agente/` roda a banca no Windows do GitHub Actions
  (`.github/workflows/banca.yml`); o resultado vai para a branch `banca/resultados`.
- **Compilar o agente:** `cargo build --release --manifest-path agente/Cargo.toml`. Ele fica fora do
  workspace da interface (`exclude` no `Cargo.toml` da raiz) e tem o próprio `Cargo.lock`.
- **PR #3** (`feature/sites-permitidos`): fechado em 24/11; o conteúdo está nesta branch.
- **No fim:** PR `feature/prototipo-interface` → `develop`, depois `release/0.3.0` → `main` e tag `v0.3.0`.

## Em aberto

- **SUAP real:** adiado. Falta uma conta de professor para testar o login e as turmas.
- **Planta na instalação:** sem servidor, o instalador mostra os laboratórios de fábrica. Mostrar
  os lugares já ocupados só dá se o painel estiver ligado na rede (descoberta UDP).
- **Programas em lista de permitidos** como padrão (combinado antes): ainda falta no agente.
