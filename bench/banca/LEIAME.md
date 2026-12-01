# Banca simulada

Reproduz a triagem da comissão (item 8.2.2 do edital) e as burlas descritas em `casos.py` contra o
agente **instalado como serviço**, com as ações feitas por uma **conta comum**, sem administrador.
Para cada tentativa a banca registra: ação → tempo até o alerta **chegar ao painel** → aprovado ou
reprovado. Os controles negativos (sites e extensões comuns) só passam se nada alertar.

`RESULTADOS.md` é gerado pela bateria e é o critério de "pronto" do agente.

## Como rodar

Windows 10/11, num prompt de **administrador** (a banca instala o serviço e cria o usuário
`aluno.banca`, removidos no fim):

```powershell
pip install -e .
cargo build --release --manifest-path agente/Cargo.toml
cargo build --release --manifest-path bench/banca/ator/Cargo.toml
python bench/banca/banca.py --agente agente/target/release/atalaia-agente.exe `
                            --ator bench/banca/ator/target/release/banca-ator.exe
```

`--grupos triagem,controle` roda só alguns grupos; `--grupos T1a` roda um caso.

A banca sobe a **central em Rust** (`crates/central`), a mesma do app do professor, por meio da
ponte `central/` (compilada na hora com `cargo`, ou indicada com `--central caminho/banca-central`).
Com `--painel python`, ou se a ponte não compilar, ela usa o painel Python (`atalaia/painel`); os
casos que só a central tem (pausa, encerrar programa, captura pelo app do aluno, abas) ficam como
"não rodou". O `RESULTADOS.md` diz qual das duas foi usada.

No Linux a banca roda em modo de desenvolvimento (agente em primeiro plano, sem serviço). Serve
para testar a banca e o núcleo portátil; não vale como comprovação.

## Peças

| Arquivo | O que faz |
|---|---|
| `banca.py` | sobe a central real, instala o agente, abre a sessão, roda os casos e mede o consumo |
| `central/` | ponte para a central em Rust: a mesma API HTTP do painel Python, mais pausa e comandos do professor |
| `casos.py` | as tentativas, uma função por caso |
| `aluno.py` | cria a conta comum e roda programas com ela (`CreateProcessWithLogonW`) |
| `cabo.py` | repetidor TCP entre agente e painel: "puxar o cabo" é parar de repassar, sem fechar a conexão |
| `ator/` | programa que faz o papel de outros (copiado como `ollama.exe`, `copilot-language-server.exe`...) |
| `relatorio.py` | transforma `resultados.json` em `RESULTADOS.md` |

## Como o tempo é medido

O cronômetro começa no instante da ação e para na **hora de chegada gravada pelo painel**
(`ts_recebido`), não na hora em que o agente percebeu. É o tempo que o professor espera.
