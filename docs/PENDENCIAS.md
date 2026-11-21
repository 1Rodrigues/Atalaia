# Pendências da equipe

Lista curta do que foi combinado no grupo e ainda não está pronto. Quem terminar um item tira
daqui no mesmo commit.

## Decidir se vai para o agente

- **Texto colado no editor.** A opção existe nas configurações, mas o agente não detecta colagem
  (não há evento no protocolo). Saber que a área de transferência mudou é fácil; saber que algo
  foi colado na IDE exige olhar o teclado, o que contradiz o aviso ao aluno ("não são coletadas
  teclas digitadas"). Gera alarme falso e acrescenta pouco: copiar de um site de IA já aparece
  pelos alertas de site e de janela.
- **Bloqueio de sites.** A opção "Bloquear o que estiver fora das listas" promete bloquear, mas o
  agente só avisa sobre sites (programas ele já fecha). Bloquear de verdade pede firewall ou o
  arquivo hosts, e o agente precisa desfazer tudo se cair no meio da prova. Se ficar só o aviso,
  a opção precisa dizer "registrar" em vez de "bloquear".

## Agente (Rodrigues)

- **Captura de tela sob demanda** (edital, item 3.3 b). A interface mantém o recurso; o agente
  ainda responde "captura de tela não é feita por este agente". O auxiliar já roda na sessão do
  aluno, então a captura sai dele. A imagem vai como resposta do comando `captura`, não pela
  fila de eventos. O aviso ao aluno precisa mudar junto ("conteúdo de telas" hoje está na lista
  do que não é coletado).

## Interface (Matheus)

- Responsividade (janela menor que a mínima no Hyprland corta a tela de entrada).
- Tela antes da prova: duração (o padrão é o tempo da aula, mas pode passar dele) e o
  laboratório, com o layout de cada um. Clicar na turma prepara a avaliação em vez de começar.
- Histórico de capturas nos detalhes do aluno e uma "captura rápida" quando há atividade suspeita.
- Teclas como ícone de tecla (Esc, Ctrl...) no lugar do texto, inclusive em "Esc limpa a busca".
- Trocar de turma e "nenhuma turma" a partir das turmas do SUAP.
- Revisão de acessibilidade e contraste, por último, quando a interface estiver perto de integrar.

## Combinados

- **O Atalaia funciona sem internet.** O SUAP é conveniência: dá para entrar sem ele e abrir o
  laboratório sem turma.
- **Não sobrecarregar o SUAP:** conferir o formato da matrícula no próprio Atalaia e só consultar
  o SUAP quando o formato estiver certo.

## Para testar no laboratório

- Em alguns cliques nos botões de ação a janela fechou (visto no Hyprland). Conferir no Windows.
- O binário Linux da release foi compilado com glibc 2.43 e não roda no Fedora 43. O de Windows
  foi compilado a partir do Linux e ainda não foi testado numa máquina Windows.
