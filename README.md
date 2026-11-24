# Atalaia

Projeto inscrito no **I Desafio NADIC** — IFRN, Campus Pau dos Ferros (Edital nº 01/2026).

A ideia é ajudar o professor a acompanhar o laboratório de informática durante avaliações
práticas: um **agente** em cada computador avisa um **painel** no computador do professor quando
algo fora do combinado acontece, e só enquanto a avaliação estiver em andamento.

> **Estado atual:** fase inicial. O que está aqui é um protótipo para explorar ideias, medir
> alternativas e conversar com os professores. Muita coisa ainda vai mudar.

## O que tem no repositório

```
atalaia/        protótipo em Python (painel do professor; o agente Python é só referência)
agente/         agente do estudante em Rust, para Windows 10/11
tests/          testes do protótipo
ferramentas/    simulador de laboratório, para ver o painel sem uma sala de verdade
instalacao/     scripts de instalação para Windows e Linux (em teste)
empacotamento/  geração de executáveis com PyInstaller
bench/          experimentos: linguagens, interfaces, consumo e tentativas de burla
bench/banca/    banca simulada: reproduz a triagem contra o agente instalado
docs/           casos de uso, diagramas, arquitetura, protocolo, decisões, burlas, instalação e privacidade
planejamento/   perguntas e material para as reuniões com os professores
apresentacao/   rascunho da apresentação
referencias/    edital do desafio
```

## Documentação

| Para quem | Documento |
|---|---|
| Quem instala | [`docs/instalacao.md`](docs/instalacao.md) |
| Quem quer entender o sistema | [`docs/casos-de-uso.md`](docs/casos-de-uso.md), [`docs/casos-de-uso-expandidos.md`](docs/casos-de-uso-expandidos.md) |
| Quem mexe no código | [`docs/arquitetura.md`](docs/arquitetura.md), [`docs/diagrama-de-classes.md`](docs/diagrama-de-classes.md), [`docs/diagramas-de-sequencia.md`](docs/diagramas-de-sequencia.md), [`docs/protocolo.md`](docs/protocolo.md), [`docs/decisoes.md`](docs/decisoes.md) |
| Quem avalia privacidade e segurança | [`docs/privacidade.md`](docs/privacidade.md), [`docs/burlas.md`](docs/burlas.md), [`docs/relatorio-brechas.md`](docs/relatorio-brechas.md) |
| Estudantes | [`docs/aviso-aos-estudantes.md`](docs/aviso-aos-estudantes.md) |
| Resultados dos testes | [`docs/relatorio-agente.md`](docs/relatorio-agente.md), [`docs/relatorio-sites-permitidos.md`](docs/relatorio-sites-permitidos.md), [`bench/banca/RESULTADOS.md`](bench/banca/RESULTADOS.md) |

Os diagramas de classes, sequência e estados estão em Mermaid; os de casos de uso, em SVG gerado por `docs/diagramas/casos_de_uso.py`. Todos aparecem desenhados na própria página do GitHub.

## Rodando o protótipo

Requer Python 3.10 ou superior.

```sh
pip install -e ".[dev]"
python -m atalaia.painel                                    # painel do professor
python -m atalaia.agente configurar --codigo "ATL1-..."     # agente, com o código mostrado no painel
python -m atalaia.agente nucleo
python ferramentas/simulador.py --codigo "ATL1-..." --maquinas 24   # sala simulada
python -m pytest -q                                         # testes
```

## Próximos passos

- Validar o funcionamento nos computadores do laboratório (Windows).
- Ouvir os professores sobre como a avaliação prática acontece de fato.
- Escolher a tecnologia definitiva do agente a partir dos experimentos em `bench/`.
- Tratar a privacidade dos estudantes com cuidado: só o necessário, só durante a avaliação.

## Uso de inteligência artificial

Conforme o item 11.4 do edital, o desenvolvimento conta com apoio de ferramentas de inteligência
artificial. A declaração detalhada será feita na entrega.

## Equipe

Bolsistas do NADIC — IFRN, Campus Pau dos Ferros.

Licença: [MIT](LICENSE).
