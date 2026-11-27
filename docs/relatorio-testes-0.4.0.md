# Testes da 0.4.0 em Windows limpo (madrugada de 27/11/2026)

Testes da instalação e do uso com o `Atalaia-Setup-0.4.0.exe` em máquinas virtuais Windows 10
recém-instaladas. Cada execução é um roteiro automático de cliques que:
- volta as VMs ao estado limpo;
- faz tudo pela tela, como o técnico faria;
- grava um vídeo e salva um print por passo.

## Ambiente

| Máquina | Papel | Rede | Contas |
|---|---|---|---|
| PROFESSOR | PC da mesa | 10.10.0.1 | Professor (sem administrador), Tecnico (administrador) |
| LAB1-PC07 | Aluno, PC 07 | 10.10.0.17 | Ana Beatriz Lima (`20251094010001`), Tecnico |
| LAB1-PC08 | Aluno, PC 08 | 10.10.0.18 | Joao Pedro Fernandes (`20251094010002`), Tecnico |

- Windows 10 Enterprise 22H2 de avaliação, em pt-BR.
- QEMU/KVM com um switch virtual entre as máquinas e sem internet.
- O PC de teste tem 15 GB de RAM, que dá para duas VMs por vez. Com três, o sistema começou a encerrar processos.

## Resultados

| # | Teste | Resultado |
|---|---|---|
| 1 | Mesa: Setup do pendrive, conta sem administrador, senha do técnico no UAC | **Passou.** Sem SmartScreen (o arquivo veio de pendrive) e sem o aviso de firewall ao abrir |
| 2 | Aluno: Setup com a chave ao lado, escolha do PC na planta | **Passou.** "Computador de aluno" já marcado; o PC aparece no painel em segundos |
| 3 | Avaliação completa: identificação, aviso, pílula, encerramento e resumo | **Passou** |
| 4 | Outra conta do Windows na mesma mesa | **Passou.** Mesmo laboratório, PC já conectado, nada reinstalado |
| 5 | Instalação silenciosa (`/VERYSILENT /TIPO=aluno /LAB=LAB03 /PC=8`) | **Passou.** Um comando e uma pergunta do Windows |
| 6 | Setup rodado do pendrive **durante** a avaliação | **Bloqueado pelo agente (correto).** Alertas de pendrive conectado e de "Programa executado a partir de um pendrive" (crítico); o Setup foi encerrado como programa não autorizado |
| 7 | Atualização por cima, com a avaliação encerrada | **Passou com um defeito**, corrigido em `11f93df` e conferido (abaixo) |
| 8 | PC do aluno com o relógio diferente do da mesa | **Defeito na pílula**, corrigido em `c9be4bf` e conferido (abaixo) |
| 9 | Validação: PC 08 instalado com a release 0.4.0 e atualizado com o Setup corrigido; avaliação com o relógio do PC 13 h à frente | **Passou.** Atualização sem perguntas, PC de volta ao painel, pílula com `00:00:12` |

O teste 1 a 4 rodou do zero quatro vezes, primeiro com o Setup do CI e depois com o da release
v0.4.0. O roteiro leva cerca de 6 minutos.

## Defeitos achados

<img src="imagens/testes/setup-do-pendrive-bloqueado-na-prova.png" width="640" alt="Painel: Setup executado do pendrive durante a prova vira alerta crítico e é encerrado">

### Corrigidos antes da release (`a05cb4b`)
- O texto da tela final da mesa ficava cortado e cobria a caixa "Abrir o Atalaia agora".
- O resumo do Setup do aluno mostrava "Chave de instalação:" vazio, porque a chave só era procurada depois.
- Com a chave ao lado do Setup, "Computador de aluno" não vinha marcado.

### Corrigidos depois da release, ainda fora da `main`
- **Atualização perguntava se podia fechar o agente** (`11f93df`, branch `correcao/atualizacao-sem-fechar-agente`).
  - A página "Preparando para instalar" listava "Atalaia - agente de avaliação" e "Atalaia - vigia do agente".
  - Motivo: o Setup parava o agente só depois de procurar os arquivos em uso.

    <img src="imagens/testes/atualizacao-pergunta-fechar-agente.png" width="420" alt="Setup pedindo para fechar o agente e o vigia na atualização">

  - Agora para antes (`PrepareToInstall`). Se o Setup for cancelado, o agente volta a rodar.
  - A atualização já terminava certo antes da correção, com os serviços de volta e o PC no mesmo lugar. Só havia a pergunta a mais.
  - Conferido no teste 9: do resumo direto para "Agente atualizado para a versão 0.4.0", sem a pergunta. Já está na `develop`.
- **Pílula com o tempo errado quando os relógios diferem** (`c9be4bf`, branch `correcao/relogio-da-pilula`).
  - O PC 08 estava 13 h à frente da mesa, e a pílula mostrava "13:55:42" logo no início da prova.
  - O agente já corrige a diferença para o painel no prazo da sessão (o fusível de privacidade não foi afetado). Mas repassava ao app do aluno o início no relógio do painel.
  - É uma linha no agente, com teste. Conferido no teste 9: a pílula mostrou `00:00:12`.
  - **Precisa da revisão do Rodrigues** antes de ir para a `develop`.

### Para saber
- **Não tire o pendrive antes de "Concluir".** O Setup lê os arquivos do próprio `.exe` no pendrive até o fim da cópia. Tirado antes, aparece "erro ao ler o arquivo de origem" (visto quando o roteiro tirou cedo demais).
- **Atualize fora da avaliação** (teste 6). Já está no guia de instalação.
- O app do aluno mostra embaixo o nome do Windows (`LAB1-PC07`), não o lugar na planta (`LAB03-PC07`). Não é erro, mas pode confundir.
- Uma vez, o primeiro duplo clique no atalho da área de trabalho não abriu o Atalaia. O segundo abriu. Não se repetiu nas outras execuções.

## CI

- **banca simulada:** T1a e T1b (chatgpt.com no Chrome e no Edge) são instáveis.
  - Reprovaram em `aa55eca`, passaram em `6b71bf5` e reprovaram de novo depois. Não é regressão da 0.4.0.
  - Hipótese: o navegador do runner usa DNS seguro, ou a resposta vem do cache, e o acesso não passa pelo caminho que o agente observa.
  - As reprovações conhecidas continuam: C1 (`wsl.exe` do runner visto como máquina virtual), C3 e R1.
- **testes e pacotes** (painel Python antigo): `test_rajada_de_eventos_fica_no_teto_e_gera_um_aviso` falha desde 26/11, antes da 0.4.0. O painel Python não vai no pacote.

## Ainda não testado
- "Gerar nova chave", que precisa de entrada pelo SUAP. As VMs estão sem internet. Dá para testar com `ATALAIA_SUAP=simulado`.
- Reinício do PC do aluno e da mesa no meio da avaliação.
- Duas mesas (dois laboratórios) na mesma rede. Precisa de três VMs ou mais memória.
- Desinstalação pelas Configurações do Windows.

## Onde estão os arquivos
- Prints, logs e vídeos: `~/VMs/atalaia/rel/0.4.0/`, no PC de teste, fora do repositório.
- Os prints usados no guia estão em `docs/imagens/instalacao/`.
- Vídeo da instalação: na release v0.4.0 (`atalaia-instalacao-0.4.0.mp4`).
