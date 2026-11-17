# Mock do painel do professor

Protótipo navegável da interface, em um arquivo só (`index.html`). **Nada aqui fala com o
agente**: os alunos, as máquinas e as ocorrências são simulados no navegador. Serve para decidir
como o painel vai ser antes de escrever o painel de verdade.

## Como abrir

Dê dois cliques em `index.html` (qualquer navegador recente). As fontes vêm do Google Fonts; sem
internet o mock usa as fontes do sistema. No painel de verdade elas terão de ir embutidas, porque
o edital exige funcionar só na rede local.

No trilho da esquerda, embaixo, ficam os controles **Demo**: pausar a simulação e disparar um
alerta. Eles não existem no painel de verdade.

## O que tem

| Tela | O que mostra |
|---|---|
| **Sala** | Três números (em alerta, desconectadas, tranquilas), a planta do laboratório, o ritmo da avaliação e a coluna de ocorrências |
| **Ficha do aluno** | Abre ao clicar numa máquina: situação, linha do tempo, programas abertos, anotação do professor |
| **Início** | A aula do momento (vinda do diário), como vai ser a avaliação, o que o aluno vê |
| **Regras** | Três pontos de partida e um nível por categoria: ignorar, avisar, alertar ou bloquear |
| **Relatórios** | Selo de integridade, números da avaliação e uma linha por aluno com o momento de cada ocorrência |
| **Instalar** | Código de pareamento e os três passos em cada computador |

## Decisões de interface

- **As três situações do edital, e só elas.** Normal, em alerta e desconectada. O rosto do monitor
  muda com a situação; cor nunca é o único sinal.
- **Alerta precisa ser visto.** A máquina fica em alerta até o professor marcar como visto. Depois
  volta a "tranquila", com um rosto neutro que lembra que já houve alerta.
- **A planta é a sala.** A mesa do professor fica no topo e as máquinas podem ser arrastadas para
  o lugar em que ficam de verdade ("Organizar").
- **Resolver sem sair da tela.** Liberar um site para a turma, marcar como visto e dar mais dez
  minutos são feitos de onde o professor está, e todos têm "Desfazer".
- **Explicar sem acusar.** Cada ocorrência tem "O que isso quer dizer", que também diz o que o
  Atalaia *não* vê.
- **Modo discreto.** Troca nomes e matrículas por "Aluno 07" para quando a tela estiver projetada.
- **Teclado.** `J`/`K` percorrem os alertas, `V` marca como visto, `N` abre a próxima máquina em
  alerta, `/` busca, `Ctrl K` vai para qualquer lugar, `?` mostra todos.

## O que o painel de verdade precisa para isso funcionar

O mock supõe coisas que hoje não existem ou não estão ligadas:

| No mock | O que falta |
|---|---|
| Marcar como visto / desfazer | Guardar o "visto" no painel, fora do registro inalterável |
| Liberar um site no meio da prova | Reenviar a política aos agentes na hora (`dominios_liberados`) |
| Mais 10 minutos | Comando para estender o prazo máximo da sessão no agente |
| Nível por categoria | Traduzir os níveis para as chaves atuais da política |
| "Agora no seu diário" | Integração com o SUAP, ainda em conversa com os professores |
| Planta arrastável | Guardar a posição de cada máquina no painel |
| Programas abertos | Já existe no agente 0.2.0 (comando `processos`) |
| Captura de tela | **Não está no mock**: o agente 0.2.0 não faz |

## Limites do mock

- A marca "suap" é só um rótulo de texto; o logotipo oficial não foi usado.
- Os botões de baixar relatório só mostram um aviso.
- O "selo de integridade" é ilustrativo.
