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
| Interface | `v0.4.0` (27/11): `Atalaia-Setup.exe` e chave de instalação por laboratório; crates e agente em `0.4.0` |
| Agente | `0.2.0`, vindo de `feature/sites-permitidos` (`b0f18e3`, PR #3), com o histórico preservado |
| Painel Python | `atalaia/painel`, mantido só como referência até a central em Rust ficar pronta |
| Versões | `v0.3.0` (26/11): primeira em que a interface conversa com o agente de verdade. `v0.4.0` (27/11): instala-se o laboratório, não o professor. `v0.4.1` (27/11): uma mesa por laboratório, modo de depuração e equipe com turmas simuladas. `v0.4.2` (27/11): a pílula do aluno não recolhe sobre os botões |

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
- **SUAP:** a entrada do professor já usa o SUAP real e grava um registro das respostas sem dados pessoais. As turmas seguem simuladas até vermos o formato numa conta de professor (ver `docs/suap.md`).
- **Pausa:** congela o cronômetro e cobre a tela dos alunos com "Avaliação pausada", para ninguém
  seguir fazendo a prova com o tempo parado. Os detectores continuam ligados, para a pausa não
  virar uma brecha. Retomar libera as telas.
- **Privacidade:** a janela em foco e as abas passam a ser coletadas durante a prova. O aviso ao
  aluno e o `privacidade.md` precisam dizer isso.

## Quem faz o quê

Revisado em 24/11 à noite. O painel Python (`atalaia/painel`) foi substituído pela central em
Rust e fica só como referência: o endurecimento feito nele (`tests/test_brechas.py`) vira a
lista de casos da central.

### Rodrigues: agente (`agente/`) e privacidade

Tudo o que roda no Windows do aluno, nesta ordem.

- [x] `ola` com `local` e `recursos`; `instalar --laboratorio LAB3 --pc 12` grava o lugar na configuração
- [x] Pausa pelo campo `sessao.pausada` (o `estado` continua `iniciada`; a pausa cobre a tela e os detectores seguem ligados) e `limite` atualizado ("mais tempo"); recurso `pausa`
- [x] Comandos `encerrar` (por pid) e `processos` com `memoria_mb`; recurso `encerrar`
- [x] Política: `fechar_abas`, `pagina_bloqueio`, `detectar_usb`, `detectar_vm`, `detectar_extensoes`
- [ ] Lado Windows da `agente/sessao` (`src/windows.rs`; a API, as mensagens e o modo simulado já estão lá):
  - [x] canal nomeado com o núcleo, conferindo o executável como o auxiliar atual
  - [x] comparação de títulos (o que `win/auxiliar.rs` faz hoje) e janela em foco (`sinal.resumo.janela`); recurso `janela`
  - [x] captura de tela em JPEG; recurso `captura`
  - [ ] abas dos navegadores por UI Automation (Chrome, Edge, Firefox) e fechar aba por título, abrindo `bloqueado.html` no lugar; recursos `abas` e `fechar_aba` (código pronto; falta conferir num Windows com navegador de verdade)
- [x] Núcleo abre o `atalaia-aluno.exe` no lugar do auxiliar Win32; repassa `sessao`, `aluno`, `mensagem`, `bloquear_tela`, `chamado_atendido`, `site_bloqueado`; transforma em evento o que vem do app (`DoAluno::evento`); recursos `mensagem` e `bloquear_tela`
- [x] `docs/privacidade.md` e `docs/aviso-aos-estudantes.md`: janela em foco, abas e captura sob demanda durante a avaliação (o texto do aviso vai também para o app do aluno)
- [ ] Banca: casos novos (pausa, encerrar, captura, aba fechada) e os que já reprovavam (T1c, C1, R1, R2, R5)

### Kellyson: central, painel do professor, app do aluno e instalador (`crates/`)

- [x] `crates/central`: porte de `atalaia/painel/central.py`, `banco.py`, `certificado.py`, `farol.py` e `comum/pareamento.py`
  - [x] TLS com certificado próprio, WebSocket, desafio HMAC, descoberta UDP
  - [x] SQLite com gatilhos que recusam `UPDATE`/`DELETE` e a cadeia de hash
  - [x] comandos com resposta (`id`), sessões, pausa, mais tempo, política, `aluno` como resposta à `identificacao`
  - [x] teste com o agente de verdade (`crates/central/tests/agente_real.rs`) e CI (`.github/workflows/central.yml`)
- [x] Painel ligado à central (`crates/professor/src/ao_vivo.rs`; na versão de demonstração, `ATALAIA_SIMULADO=1` volta ao simulador): gravidades, eventos novos, máquina na planta pelo `local`, código de pareamento, ações do professor, regras reenviadas, botões conforme `recursos`, hash no relatório
- [x] Branches `correcao/sites-permitidos` e `feature/documentacao-casos-de-uso` trazidas para esta
- [x] Esqueleto da `agente/sessao`: API do contrato, mensagens do canal (`mensagens.rs`, usadas pelos dois lados) e modo simulado
- [x] Endurecer a central com os casos de `tests/test_brechas.py` (`crates/central/tests/brechas.rs`, 13 casos) que valem para ela: formato do `maquina_id`, nome do arquivo da captura, cache de sessões inventadas, resposta de outra máquina, rajada de eventos e de identificações, conexões por IP, `conexao_substituida` e `ip_mudou`, prazo de entrega depois do fim
- [x] CSV do relatório neutraliza fórmulas vindas do aluno
- [x] Painel e app do aluno compilando no CI do Windows (`.github/workflows/interface.yml`; os `.exe` com o agente ficam como artefato da execução)
- [x] App do aluno ligado à `atalaia-sessao` (testado com `ATALAIA_SESSAO_SIMULADA=1` na versão de demonstração; sem agente, diz que o Atalaia não está ativo)
- [x] Instalador (`crates/instalador`): lê o `atalaia-pareamento.txt` ao lado ou aberto, mostra as plantas do painel e chama `atalaia-agente instalar` com elevação
- [x] 0.4.0: `Atalaia-Setup.exe` (Inno Setup, `instalacao/windows/setup/atalaia.iss`) para mesa ou aluno; central da mesa em `%ProgramData%\Atalaia\painel`; chave de instalação cifrada (`crates/central/src/chave.rs`) ao lado do Setup; "Chave de instalação" e "Gerar nova chave" nas Configurações, só com o SUAP. O agente não mudou
- [x] 0.4.1: a mesa escolhe o laboratório no Setup e a central recusa agentes de outro laboratório (código 4403); chave por laboratório (`atalaia-chave-LAB03.atalaia`), várias no mesmo pendrive; no aluno, sala e cadeira. `Atalaia-Setup-…-depuracao.exe` com registros e diagnóstico de rede (`crates/core/src/depuracao.rs`, `crates/central/src/diagnostico.rs`). Equipe do Atalaia entra com o SUAP de verdade e turmas simuladas (`crates/professor/src/simulacao.rs`). O agente não mudou (só a versão)
- [x] 0.4.2: a pílula do aluno continua aberta com o mouse sobre **Chamar professor** e **Terminei** (o conteúdo fica dentro da área de hover, `crates/aluno/ui/pilula.slint`). O agente e o painel não mudaram (só a versão)
- [x] Painel: mover a máquina de assento ("Mudar de lugar na planta" nos detalhes), imagem da captura nos detalhes, botão "Conferir registro" no relatório
- [x] Entrada no SUAP real, com registro das respostas (`crates/suap`)
- [ ] Turmas reais do SUAP (falta ver o formato numa conta de professor; `docs/suap.md`)

## Ordem

| Quando | Rodrigues | Kellyson |
|---|---|---|
| 25/11 | Pausa, `encerrar`, política nova | Endurecer a central, CSV, CI do Windows |
| 26/11 | Canal nomeado, janela em foco, captura | App do aluno pela `atalaia-sessao`, instalador |
| 27/11 | Abas, fechar aba, núcleo abrindo o app do aluno | Mover máquina, captura nos detalhes, "Conferir" |
| 27/11 (fim do dia) | **Juntos:** agente como serviço numa VM Windows falando com o painel na mesma rede | |
| 28/11 | Privacidade e aviso, banca | Correções do teste na VM |
| 29/11 | **Juntos:** `release/0.3.0` → `main`, tag `v0.3.0`, `main` de volta para a `develop` | |
| 30/11 | Entrega | |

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

- **Turmas do SUAP:** a entrada já é real. Falta o registro de uma conta de professor para montar as turmas (`docs/suap.md`).
- **Planta na instalação:** sem servidor, o instalador mostra os laboratórios de fábrica. Mostrar
  os lugares já ocupados só dá se o painel estiver ligado na rede (descoberta UDP).
- **Programas em lista de permitidos** como padrão (combinado antes): ainda falta no agente.
