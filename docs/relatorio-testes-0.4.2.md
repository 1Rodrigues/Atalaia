# Correções do teste no laboratório e medições (28/11/2026)

O teste com turmas reais em 26/11 (0.4.2) mostrou brechas na detecção, ruído no relatório e consumo
de memória acima do esperado. Este relatório reúne as correções e como cada uma foi conferida.

## Ambiente

- Três VMs **Windows 11 Enterprise LTSC 2024** (avaliação), clones da mesma base, em rede isolada:
  a mesa do professor (MESA-LAB03, 2,5 GB de RAM, 2 vCPU) e dois PCs de aluno (LAB03-PC01 e
  LAB03-PC02, 2 GB cada). O Setup 0.4.1 foi instalado e os executáveis trocados pelos desta versão.
- Executáveis compilados com `cargo xwin` para `x86_64-pc-windows-msvc`, perfil release.
- Carga: além das duas VMs, 38 máquinas do `ferramentas/simulador.py` falando o protocolo real
  (TLS com o certificado conferido, pareamento, sinais e eventos), totalizando 40 agentes.
- A entrada do mouse nas VMs é feita pelo tablet USB do QEMU; nenhuma janela é aberta na máquina
  que conduz os testes.

## Brechas do teste e o que foi conferido

| # | Brecha | Correção | Conferido |
|---|---|---|---|
| 1 | Áreas de trabalho virtuais escapavam da cobertura, da pílula e do fechamento | O app acompanha a área atual; a vigia de abas e de programas olha todas as janelas | Até a 8ª área: pílula presente, Discord e aba do ChatGPT fechados, cobertura acompanha 8 → 7 → 2 |
| 2 | Aba bloqueada demorava ou parava de fechar | A aba fecha antes de abrir a página de bloqueio; abas em segundo plano são lidas e fechadas. Com o aluno digitando na barra de endereço, a aba não é julgada pelo texto digitado | 30 tentativas seguidas no Edge: 30 fechadas, média **584 ms**, máximo 1468 ms (antes: média 2812 ms, uma não fechou). "chatgpt.com" digitado sem Enter: a aba permitida fica; com Enter, fecha em menos de 1,5 s. Ctrl+clique num link bloqueado: a aba de fundo fecha em ~2 s e a ativa fica |
| 3 | Encerrar o app do aluno | Conta de aluno recebe "Acesso negado"; o app sai na hora quando o núcleo manda e volta sozinho | Como administrador: volta em ~40 ms direto em "Monitorado", com alerta crítico ao professor. Reiniciar o serviço também volta em "Monitorado"; reiniciar o PC ou sair da conta pede a identificação de novo |
| 4 | O que já estava aberto antes da prova | Varredura completa no início, inclusive abas em segundo plano | Discord aberto antes foi fechado no início; aba de fundo do ChatGPT fechada em 3–6 s, com a aba ativa restaurada |
| 5 | Mesma matrícula em dois PCs | Recusa no segundo PC | "Esta matrícula já está em uso no LAB03-PC01. Chame o professor." e alerta crítico com as duas máquinas |
| 6 | Professor via só a matrícula; dados simulados como se fossem reais | Nome da lista ou informado pelo aluno ("não conferido"); dados simulados só na versão de demonstração | Nome da lista e nome digitado aparecem; "Avaliações anteriores" lista as avaliações do registro da central; a avaliação deixada aberta aparece com Voltar ao painel / Encerrar e, ao encerrar, a sala nova começa sem eventos da anterior |
| 7 | Listas sem rolagem pela roda do mouse | Rolagem em todas as listas | Linha do tempo e processos |
| 8 | Sem busca nos processos, abas e linha do tempo | Campo de busca nas três listas | Linha do tempo de um aluno: "reinic" deixa só as 5 ocorrências do reinício |
| 9 | Animações não apareciam no Windows | Renderização por software (sem carregar o driver de vídeo) | Pílula: 18 quadros distintos em ~0,3 s; janela "Avaliações anteriores": 14 quadros distintos ao abrir. A causa no laboratório não pôde ser reproduzida; ver abaixo |
| 10 | Como os PCs do laboratório estão configurados | `instalacao/windows/retratar-windows.ps1`, somente leitura | Ver [teste-no-laboratorio.md](teste-no-laboratorio.md) |

### Ruído do relatório real

O relatório do teste tinha 75 eventos (55 críticos) em 10 minutos para dois alunos. Causas e correções:

- **Placa de rede com fio como "internet do celular"**: a palavra "lte" dentro de "Realtek". As
  siglas curtas (lte, 4g, 5g, wsl) agora só valem como palavra inteira; nomes como "TAP-NordVPN" e
  "ProtonVPN" continuam sendo VPN (conferido: placa renomeada "ProtonVPN" ligada durante a prova →
  "Rede nova ligada: VPN ou túnel").
- **WSL como "máquina virtual" crítica**: o VS Code inicia o `wsl.exe` sozinho. Iniciado pelo editor,
  vira aviso espaçado.
- **Extensão "instalada durante a avaliação"** quando só a versão mudou, e GitHub Copilot contado
  duas vezes (`copilot` e `copilot-chat`): a chave ignora a versão e o rótulo é avisado uma vez por
  fase (início ou durante). A ativação avisa uma vez por abertura do editor: conferido com duas
  aberturas do VS Code com o Copilot durante a prova, dois avisos.
- **"Site fora da lista" crítico para anúncios, contadores e telemetria** que a página permitida
  carrega: no modo "somente permitidos", a consulta de nome do navegador é registro informativo e
  quem acusa é a aba fechada. Componentes do Windows (widgets, pesquisa) não contam como o aluno
  navegando quando o executável está na pasta do Windows ou dos apps do sistema; o WebView2 só
  quando quem o abriu é um desses componentes. O tráfego próprio do editor vira aviso.
- **A mesma janela com "gemini" no título a cada 30 s**: repete por título, a cada 2 min em primeiro
  plano e a cada 15 min atrás das outras.
- **"'+10 min de avaliação"** na planilha (o "+" ganhava apóstrofo contra fórmulas): agora "Mais 10
  min de avaliação".
- **Conta de aluno do SUAP entrando no painel**: recusada; o painel é só para servidores.

### Animações no laboratório

No laboratório todas as animações sumiram; nas VMs elas sempre apareceram. O que foi descartado e o
que mudou:

- **Chave "Efeitos de animação" do Windows**: o Slint 1.19 lê essa chave
  (`SPI_GETCLIENTAREAANIMATION`), mas só a usa para a rolagem suave das listas. As transições do
  Atalaia dependem apenas de "Reduzir animações" nas configurações do painel. Não é a causa.
- **Caminho de desenho**: a 0.4.2 desenhava com OpenGL, que depende do driver de vídeo de cada PC.
  As VMs não têm driver de vídeo (adaptador básico da Microsoft), então o OpenGL delas é outro que o
  dos PCs do laboratório. Esta versão desenha por software, sem OpenGL, e é esse mesmo caminho que
  anima nas VMs.
- Não foi possível reproduzir o PC do laboratório. Se o problema voltar, o retrato do
  `retratar-windows.ps1` (vídeo, efeitos visuais) e uma abertura do painel com
  `SLINT_DEBUG_PERFORMANCE=overlay` mostram se os quadros estão faltando ou lentos.

## Participação única e volta autorizada

Conferido nas VMs: o PC do aluno reiniciado no meio da avaliação mostra "Aguardando o professor
autorizar sua volta"; o painel mostra o pedido nos detalhes do aluno com Recusar / Autorizar; depois
de autorizar, o aluno se identifica de novo e volta a "Monitorado" com o relógio da avaliação
seguindo. A recusa, a troca de computador, a entrega repetida e as entradas simultâneas estão nos
testes de integração da central.

Entrega com pedido de volta aberto: com o PC da prova fora da rede por mais de 2 min, outra máquina
pede a volta do mesmo aluno; o aluno clica "Terminei" no PC da prova ainda sem rede. Quando a rede
volta, a entrega conta e o pedido é recusado com "Você já entregou esta avaliação." Uma entrega de
máquina sem aluno identificado fica no registro (`entrega_sem_participacao`). O professor associar
o aluno ao PC da própria prova vale como autorizar a volta.

## Memória e CPU

Medidas nas VMs Windows 11, release, a cada 10 s, depois de 10 minutos de aquecimento. Em cada PC de
aluno, a soma do serviço, da vigia e do app.

### Três medidas diferentes

- **Working set (WS)**: o que está na RAM, incluindo as bibliotecas do Windows compartilhadas com
  todos os outros programas (contadas de novo em cada processo).
- **Memória privada (Private Bytes)**: o que só o processo usa, na RAM ou não.
- **WS privado**: a parte privada que está na RAM. É a coluna "Memória" do Gerenciador de Tarefas.

### Antes e depois

| | Antes (0.4.2) | Depois |
|---|---|---|
| Painel, como o professor vê no Gerenciador (laboratório real) | ~150 MB | — |
| Painel com o renderizador OpenGL (Mesa), WS / privada | ~125 / ~106 MiB | — |
| Painel ocioso, WS / privada (VM Windows 10, mesmo renderizador) | | 49,3 / 14,9 MiB |
| Painel com 40 agentes, 1 h, WS / privada (mediana) | | **46,9 / 30,4 MiB** (máx. 48,3 / 31,6) |
| Painel com 40 agentes, 2 h 10 min, WS / privada (mediana) | | **46,7 / 29,5 MiB** (máx. 47,8 / 30,6) |
| PC do aluno no Gerenciador (WS privado) | ~40 MB (laboratório real) | **5,7–5,9 MiB** (máx. 8,4) |
| PC do aluno, privada (mediana) | | **12,8–13,3 MiB** (máx. 13,7) |
| PC do aluno, WS (mediana) | | 57,0–58,8 MiB |
| CPU do PC do aluno, média | | **0,57–0,59 %** (p95 0,94 %) |

A queda do painel vem de desenhar por software: o renderizador OpenGL carregava o driver de vídeo
(e, nas VMs, a Mesa inteira) em cada janela.

### Metas

- **Painel ≤ 60 MB ocioso e ≤ 90 MB com 40 agentes**: atendidas em todas as medidas.
- **Painel sem crescimento**: o painel guarda as ocorrências da avaliação em memória até ela
  terminar (linha do tempo, alertas, relatório). Na mesma avaliação, com o mesmo processo por 4 h 40
  min e 40 conexões o tempo todo, duas medições de 130 min depois de 10 min de aquecimento:

  | Painel, memória privada | 10 min iniciais | 10 min finais | Inclinação |
  |---|---|---|---|
  | 38 simulados mandando eventos (um a cada 15–90 s cada) | 28,33 MiB | 30,56 MiB | +1,19 MiB/h |
  | Mesmos 38 conectados, sem eventos | 30,61 MiB | 30,61 MiB | **0,00 MiB/h** |

  Sem eventos, a memória fica parada; com eventos, cresce ~1,3 KiB por ocorrência registrada (1.774
  na avaliação). Uma avaliação de 4 h nesse ritmo somaria ~5 MiB.
- **PC do aluno ≤ 25 MB e CPU < 1 %**: atendidas em memória privada, em WS privado (o que o
  Gerenciador mostra) e na CPU média. Em 10 das ~360 amostras a CPU passou de 1 % (máximo 1,25 %).
  Nas duas medições de 130 min: privada 12,5–14,4 MiB, crescimento ≤ 0,3 MiB/h com eventos e ≤ 0,05
  MiB/h sem; CPU média 0,51–0,52 %, p95 ≤ 0,86 %; WS total 35,7–43,2 MiB.
- **WS total ≤ 25 MB no PC do aluno: não é possível com esta interface.** Uma janela Slint vazia
  no mesmo renderizador ocupa 9,5 MiB de WS; com os dois serviços, o piso já fica em ~31 MiB, acima
  da meta sem desenhar nada. A maior parte é biblioteca do Windows compartilhada (interface gráfica,
  fontes, composição), que já está na RAM por causa dos outros programas. O produto fica 75–82 %
  acima desse piso em WS e 42–47 % em memória privada: a janela vazia fica inativa e o Windows
  devolve as páginas dela, então a comparação não é de igual para igual.
- Uma janela Win32 vazia em Rust ocupa 1,7 MiB de WS, mas não desenha texto nem controles e não tem
  acessibilidade; não é base para comparar com uma interface completa.

## Limitações conhecidas

- **Um quadro de transição na pílula**: ao expandir, a janela cresce antes do conteúdo, e o
  Windows mostra por ~40 ms (um quadro) uma faixa antiga na borda que acabou de aparecer. O quadro
  final é sempre correto. Vem do caminho de apresentação do renderizador por software do Slint
  (`softbuffer` com área danificada parcial); corrigir exigiria mudar a biblioteca.
- **Reabrir uma entrega**: não existe nesta versão. "Terminei" é final para o aluno.
