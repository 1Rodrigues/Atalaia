# Testes da 0.4.1 em Windows limpo (27/11/2026)

Mesmo ambiente dos [testes da 0.4.0](relatorio-testes-0.4.0.md): VMs Windows 10 22H2 em pt-BR, no
mesmo switch virtual, sem internet. A mesa (PROFESSOR, 10.10.0.1) e o LAB1-PC07 (10.10.0.17).

Os executáveis foram compilados neste PC (Linux, `cargo xwin` para `x86_64-pc-windows-msvc`, com o
runtime do C embutido), porque o GitHub Actions está parado por falta de minutos na conta. Os dois
Setups saíram do Inno Setup 6 no Wine.

## Resultados

| # | Teste | Resultado |
|---|---|---|
| 1 | Setup: "Computador de aluno" vem marcado | **Passou** |
| 2 | Mesa: página "Qual é o laboratório desta mesa?", com LAB03 já marcado | **Passou.** O resumo diz "PC da mesa do professor do LAB03" |
| 3 | Mesa: a chave sai como `atalaia-chave-LAB03.atalaia` no pendrive | **Passou** |
| 4 | Painel da mesa: em Preparar avaliação → Laboratório, só o LAB03 | **Passou** |
| 5 | Aluno: a planta lista só as salas com chave no pendrive (LAB03) e instala em LAB03-PC07 | **Passou** |
| 6 | O PC 07 aparece no painel da mesa do LAB03 | **Passou** |
| 7 | Mesa recusa um PC de outro laboratório, mesmo com o código da mesa | **Passou** no teste com o agente de verdade (`crates/central/tests/agente_real.rs`) |
| 8 | Setup de depuração: pasta "Atalaia depuração" na área de trabalho, com os registros e o `simulacao.json` | **Passou depois de uma correção** (abaixo) |
| 9 | Diagnóstico agendado como SYSTEM a cada 5 minutos | **Passou.** Rodou às 13:22 (Setup) e 13:27 (tarefa) |
| 10 | Entrada da equipe com o SUAP de verdade | **Não testado nas VMs** (sem internet). Coberto por testes de unidade (`crates/professor/src/simulacao.rs`) |

<p>
  <img src="imagens/testes-0.4.1/setup-laboratorio-da-mesa.png" width="420" alt="Setup: qual é o laboratório desta mesa?">
  <img src="imagens/testes-0.4.1/planta-so-com-o-lab03.png" width="420" alt="Instalador do aluno: só o LAB03, PC 07 instalado">
</p>

A rodada completa com o `Atalaia-Setup-0.4.1.exe` normal (mesa no LAB03, aluno no PC 07,
avaliação com identificação, aviso, pílula e encerramento) foi gravada pelo roteiro automático e
passou do começo ao fim. É o vídeo `atalaia-instalacao-0.4.1.mp4` da release, com a música
Tobu – Candyland [NCS Release].

## Defeitos achados e corrigidos

- **Painel travava ao abrir com o modo de depuração** (`b24feff`).
  - Visto na VM: o atalho não abria nada. O próprio `PROFESSOR painel.log` mostrou que o painel parava logo depois de "partida do painel".
  - Causa: a linha do registro que anota a partida da central pedia o cadeado da central duas vezes na mesma expressão.
  - Só acontecia com a depuração ligada.
  - O teste `crates/central/tests/depuracao.rs` liga a central com a depuração ativada. Ele reprova sem a correção e passa com ela.
- **Acentos do diagnóstico** (`147c7f9`). O `ipconfig` redirecionado escreve na página de código do console (CP850), não em UTF-8. Agora a saída é convertida.
- **Ordem do diagnóstico no Setup** (`147c7f9`). O primeiro diagnóstico rodava antes de o Setup liberar o firewall e mostrava "nenhuma regra do Atalaia". Agora roda no fim.
- O `tasklist` com filtro não passava pelo `cmd /c`. Agora a lista inteira é filtrada pelo Atalaia.

<p>
  <img src="imagens/testes-0.4.1/pasta-de-depuracao.png" width="420" alt="Pasta Atalaia depuração na área de trabalho da mesa">
  <img src="imagens/testes-0.4.1/registro-do-painel.png" width="420" alt="PROFESSOR painel.log: a partida do painel e o laboratório da mesa">
</p>

## O que o diagnóstico mostrou na mesa

Retrato das 13:27, com o painel aberto:

```
porta UDP 48555 ocupada (o painel está aberto)
descoberta: pergunta para a própria mesa (127.0.0.1)
  resposta de 127.0.0.1:48555 em 4 ms: porta 8443, assinatura certa (é a mesa deste computador)
TCP 127.0.0.1:8443 (127.0.0.1:8443): conectou em 5 ms
```

Também apareceram:
- as duas regras do firewall ("Atalaia - painel (agentes)" e "(descoberta)");
- quem escuta nas portas 8443 e 48555;
- a falha de DNS do SUAP, esperada nas VMs, que não têm internet.

## Ainda não testado

- Duas mesas de laboratórios diferentes na mesma rede, com três VMs ao mesmo tempo. O caso está
  coberto pelo teste com o agente de verdade e pela descoberta, que ignora respostas com a
  assinatura de outra mesa.
- A entrada da equipe com o SUAP real numa VM com internet.
