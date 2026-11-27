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
| 10 | Reiniciar o PC do aluno no meio da prova (`shutdown /r`) | **Passou** (abaixo) |
| 11 | "Gerar nova chave" (com o SUAP simulado) e reinstalar o PC com a chave nova | **Passou com dois defeitos**, corrigidos em `83f903f` e `01c85dc` (abaixo) |
| 12 | Desinstalar pelo Painel de Controle (Programas e Recursos) | **Passou.** Aparece como "Atalaia · Equipe Atalaia (IFRN) · 0.4.0", pede o UAC e remove os serviços, `C:\Program Files\Atalaia` e `C:\ProgramData\Atalaia` |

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

### Achados no fim da madrugada (já na `develop`, ainda sem build de Windows)
- **Setup por cima não aplicava a chave nova** (`83f903f`).
  - Depois de "Gerar nova chave", o técnico roda o Setup de novo no PC, com a chave nova ao lado. Mas o Setup só atualizava os arquivos, e o agente seguia com a chave antiga.
  - Agora, numa atualização com uma chave ao lado, o instalador (`--manter-lugar`) liga o agente à chave nova e mantém o lugar na planta. O resumo do Setup avisa "Passa a usar a chave do pendrive".
  - Conferido na VM: o agente ficou com LAB03 / PC 8 e conectou à mesa com a chave nova.
- **"Gerar nova chave" religava a central sem o farol** (`01c85dc`).
  - A mesa escutava na 8443, mas não na 48555 (descoberta): o farol antigo ainda segurava a porta UDP. Os PCs com a chave nova não achavam a mesa até reabrir o Atalaia.
  - Agora a central só é aceita com o farol ligado.
  - O teste `crates/central/tests/religar.rs` reproduz a corrida (o farol só sobe na terceira tentativa, uns 600 ms depois) e confere a correção.
  - **Falta conferir no Windows**: o CI do Windows parou (abaixo).
- A linha "Agentes" das Configurações não se atualiza com a janela aberta. Mostrou "1 conectada" depois da chave nova, e "0 conectadas" ao reabrir.

### Reinício no meio da prova (teste 10)
- **Na hora:**
  - "Agente avisou antes de sair: computador sendo desligado ou reiniciado" (crítico);
  - "Usuário saiu da máquina (logoff)";
  - o PC aparece como offline.
- **Depois do reinício:**
  - o agente voltou sozinho e a avaliação continuou;
  - "Outro usuário entrou na máquina", porque a VM entra automaticamente com o técnico;
  - o app do aluno pediu a matrícula, já que o usuário do Windows não é uma matrícula;
  - a lista da turma devolveu "Você é Joao Pedro Fernandes?".
- A pílula continuou de onde estava (`00:02:41`), sem zerar.

<img src="imagens/testes/reinicio-no-meio-da-prova.png" width="640" alt="Painel depois do reinício: PC 08 de volta, crítico, com os registros do reinício">

- Também apareceu "Abriu aplicativo de mensagem: Skype", e o programa foi encerrado: é o Skype que o Windows 10 abre sozinho no login. A detecção está certa, mas na imagem dos laboratórios vale desligar o Skype na inicialização para não gerar alerta à toa.

### Para saber
- **Não tire o pendrive antes de "Concluir".** O Setup lê os arquivos do próprio `.exe` no pendrive até o fim da cópia. Tirado antes, aparece "erro ao ler o arquivo de origem" (visto quando o roteiro tirou cedo demais).
- **Atualize fora da avaliação** (teste 6). Já está no guia de instalação.
- O app do aluno mostra embaixo o nome do Windows (`LAB1-PC07`), não o lugar na planta (`LAB03-PC07`). Não é erro, mas pode confundir.
- Às vezes o duplo clique no atalho só selecionava o ícone. Foi o tempo de clique do controlador das VMs, não o Atalaia: com Enter abre sempre.
- No modo sem SUAP, a turma criada à mão some da lista depois de encerrar a avaliação. Para outra avaliação, é preciso criá-la de novo.

## CI

- **banca simulada:** T1a e T1b (chatgpt.com no Chrome e no Edge) são instáveis.
  - Reprovaram em `aa55eca`, passaram em `6b71bf5` e reprovaram de novo depois. Não é regressão da 0.4.0.
  - Hipótese: o navegador do runner usa DNS seguro, ou a resposta vem do cache, e o acesso não passa pelo caminho que o agente observa.
  - As reprovações conhecidas continuam: C1 (`wsl.exe` do runner visto como máquina virtual), C3 e R1.
- **testes e pacotes** (painel Python antigo): `test_rajada_de_eventos_fica_no_teto_e_gera_um_aviso` falha desde 26/11, antes da 0.4.0. O painel Python não vai no pacote.

## CI do Windows parado
A partir das 06:10 de 27/11, os jobs do workflow `interface` não começam mais. O GitHub responde: *"recent account payments have failed or your spending limit needs to be increased"*.
- O repositório é privado, e os minutos de Actions da conta acabaram (o runner Windows conta em dobro).
- A release v0.4.0 já estava publicada e não foi afetada.
- **Caminhos:**
  - aumentar o limite de gastos nas configurações de cobrança;
  - tornar o repositório público (minutos ilimitados);
  - esperar a renovação mensal dos minutos.
- Sem isso, nenhum `.exe` novo sai, nem a 0.4.1 com as correções desta noite.

## Ainda não testado
- Reinício da mesa no meio da avaliação.
- Duas mesas (dois laboratórios) na mesma rede. Precisa de três VMs ou mais memória.

## Onde estão os arquivos
- Prints, logs e vídeos: `~/VMs/atalaia/rel/0.4.0/`, no PC de teste, fora do repositório.
- Os prints usados no guia estão em `docs/imagens/instalacao/`.
- Vídeo da instalação: na release v0.4.0 (`atalaia-instalacao-0.4.0.mp4`).
