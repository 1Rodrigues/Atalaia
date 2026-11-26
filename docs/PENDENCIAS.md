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
- O binário Linux da release foi compilado com glibc 2.43 e não roda no Fedora 43. O de Windows
  foi compilado a partir do Linux e ainda não foi testado numa máquina Windows.
