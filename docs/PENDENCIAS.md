# Pendências da equipe

Lista curta do que foi combinado no grupo e ainda não está pronto. Quem terminar um item tira
daqui no mesmo commit.

## Decidido em 24/11 (ver `INTEGRACAO.md`)

- **Texto colado no editor:** saiu. A opção foi tirada das configurações.
- **Bloqueio de sites:** o agente registra e fecha a aba (UI Automation, sem firewall nem `hosts`)
  e abre a página "Este site é bloqueado pelo Atalaia". Enquanto o agente não fecha abas, a opção
  só registra.
- **Transmitir tela:** saiu. Ao vivo, o item do menu fica desligado; continua na demonstração.

## Agente (Rodrigues)

- **Captura de tela sob demanda** (edital, item 3.3 b). A interface mantém o recurso; o agente
  ainda responde "captura de tela não é feita por este agente". O auxiliar já roda na sessão do
  aluno, então a captura sai dele. A imagem vai como resposta do comando `captura`, não pela
  fila de eventos. O aviso ao aluno precisa mudar junto ("conteúdo de telas" hoje está na lista
  do que não é coletado).

## Interface (Matheus)

- Responsividade (janela menor que a mínima no Hyprland corta a tela de entrada).
- Revisão de acessibilidade e contraste, por último, quando a interface estiver perto de integrar.

## Combinados

- **O Atalaia funciona sem internet.** O SUAP é conveniência: dá para entrar sem ele e abrir o
  laboratório sem turma.
- **Não sobrecarregar o SUAP:** conferir o formato da matrícula no próprio Atalaia e só consultar
  o SUAP quando o formato estiver certo.

## Para testar no laboratório

- Em alguns cliques nos botões de ação a janela fechou (visto no Hyprland). Conferir no Windows.
- Ubuntu: o roteiro B passou em duas VMs Ubuntu 24.04 (mesa e aluno, 29 e 30/11, com vídeo):
  instalação pelos `.deb`, sessão X11, app do aluno, política no Firefox em snap e no Chrome,
  tentativas de burla, `apt remove` e o aviso de Wayland (`relatorio-ubuntu.md`). Falta conferir em
  máquinas físicas do laboratório.
- Ubuntu: conferir no laboratório os falsos críticos que o relatório real mostrou no Windows, agora
  tratados no Linux (adaptador USB com fio, ferramentas de convidado de VM, serviços do GNOME).
- Os `.deb` precisam ser montados no Ubuntu 22.04 (integração contínua ou um contêiner
  `ubuntu:22.04`): montados noutra distribuição, o painel, o app do aluno e o instalador exigem um
  glibc mais novo, e a montagem para. Montados num contêiner 22.04 (commit `ef10b46`), os quatro
  executáveis exigem no máximo o glibc 2.35, os dois pacotes instalam pelo `apt` no 22.04 e nenhuma
  biblioteca falta; no Ubuntu 24.04 com GNOME, painel, app do aluno e instalador abrem.
- Política dos navegadores no Windows: conferir numa VM fora de domínio que o Chrome e o Edge
  aplicam a lista com o navegador aberto e que a remoção devolve a política da TI.
