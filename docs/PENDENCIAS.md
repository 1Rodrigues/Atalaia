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
- Os executáveis Linux saem agora do Ubuntu 22.04 na integração contínua (glibc 2.35), em pacotes
  `.deb`; o binário compilado no Arch exigia glibc 2.43.
- Ubuntu: instalar o `.deb` numa VM Ubuntu 24.04 com GDM e no laboratório: sessão X11 depois do
  login, app do aluno aberto pelo núcleo, política no Firefox em snap e no Chrome, `apt remove`
  devolvendo tudo. O agente como root, o filtro de rede e o app numa tela X11 já passam no teste
  `crates/central/tests/agente_ubuntu.rs`.
- Política dos navegadores no Windows: conferir numa VM fora de domínio que o Chrome e o Edge
  aplicam a lista com o navegador aberto e que a remoção devolve a política da TI.
