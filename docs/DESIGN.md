# Design e UX do Atalaia

Regras que valem para o painel do professor e para o app do aluno. Os valores ficam em
`ui/theme.slint`, e os componentes que as aplicam ficam em `ui/components.slint` e `ui/marca.slint`.
Quando uma regra mudar, atualize este documento junto com o código.

## Identidade visual (IFRN)

Base: *Manual de Aplicação da Identidade Visual dos Setores do IFRN* e o manual de identidade
dos Institutos Federais.

- **Cores institucionais:** verde `#2f9e41` (Pantone 362 C), vermelho `#cd191e` (Pantone 187 C) e
  preto. Use sempre os valores oficiais, sem variações.
- **Fonte:** Open Sans, embutida no app (`ui/fonts/`), para que nenhuma máquina do laboratório
  dependa de fonte instalada. Siglas e títulos ficam em Bold; o nome do setor, em Regular.
- **Ícones:** Solar, estilo Bold (`ui/icons/`), preenchidos e de um único conjunto. Ícone novo
  vem do mesmo pacote e do mesmo estilo, para que todos tenham o mesmo volume na interface.
- **Assinatura de setor:** sigla, linha verde com o círculo vermelho no centro e nome
  (`AssinaturaSetor`). É a "logo" do Atalaia na tela de boas-vindas e na entrada do aluno.
- **Símbolo do IF:** desenhado em formas (`MarcaIF`), sem imagem. Em cores na barra de título e
  na versão monocromática branca (`mono`) sobre fundo colorido.
- **Verde chapado:** só em áreas institucionais, como a coluna da boas-vindas. A barra de título
  é neutra: o verde não compete com o conteúdo de trabalho.

## Cor

- **Só cores sólidas.** Nada de tons pastéis, fundos verdes ou vermelhos com opacidade baixa nem
  "soft tints". Um estado que precisa de destaque ganha a cor cheia com conteúdo branco por cima.
- **A cor nunca fala sozinha:** todo status tem palavra ou ícone junto ("Alerta", "Crítico",
  "Offline"), ao lado do ponto colorido.
- **Status:** verde (normal), âmbar (alerta), vermelho (crítico), cinza (livre, desconectada,
  desligada, terminou). Azul só para o chamado do aluno ("Chamando"). Severidade "info" é
  neutra, para os alertas saltarem.
- **Normal é o silêncio:** o cartão de quem está bem não tem ponto nem palavra; só os estados
  que pedem atenção aparecem.
- **A cor fica no ponto, não no texto:** listas (atividade, linha do tempo, processos) usam
  ícone neutro e texto neutro, com um ponto pequeno da severidade ao lado da hora ou da
  palavra. Nada de linhas inteiras em vermelho ou âmbar.
- **Avatar neutro:** iniciais em cinza sobre um tom da superfície. Cor por aluno não
  significa nada, então não existe.
- **Ícone do programa:** o cartão da grade mostra o programa em primeiro plano como um ícone
  de app em miniatura (glifo branco sobre cor chapada) e, ao lado, só o arquivo, o domínio ou
  o nome da janela. A cor identifica o programa; o vermelho só no site bloqueado. O
  navegador, o caso mais comum, fica em cinza claro com glifo cinza. Os detalhes do aluno
  mostram o mesmo ícone em "Em primeiro plano".
- **Canto do cartão:** o ponto de status fica centrado na altura do avatar e recua da direita
  o mesmo tanto que fica do topo, para o canto parecer simétrico.
- **Seleção:** cartão verde sólido com conteúdo branco. Sem contorno e sem fundo claro esverdeado.
- **Dois temas, claro e escuro:** toda tela é conferida nos dois. O claro é o padrão; o
  professor pode trocar para escuro ou seguir o sistema nas configurações. O escuro é cinza
  neutro, sem puxar para azul ou verde, e não chega ao preto: fundo `#1c1c1d`, superfícies `#252526`,
  `#2c2c2d` e `#343435` (da mais baixa à mais alta), modais `#2b2b2c`. A página de bloqueio usa os
  mesmos tons.

## Superfícies e forma

- **Ilhas:** barra lateral, ferramentas, grade e ocorrências são superfícies separadas por tom
  sobre o fundo (`bg` → `surface` → `surface-2` → `surface-3`), sem bordas sólidas.
- **O que não é botão não parece botão:** a mesa do professor, por exemplo, é só rótulo e
  traço, sem preenchimento.
- **Cantos macios, mas firmes:** `r-sm` 8, `r-control` 10, `r-card` 14, `r-panel` 22,
  `r-modal` 22. Nada vira pílula sem ser pílula.
- **Cantos concêntricos:** uma forma a `d` px da borda de um canto de raio `R` usa `R − d`,
  nunca abaixo de `r-sm` (`Theme.concentrico`).
- **Materiais quase opacos**, sem blur, por desempenho nas máquinas do laboratório.

## Tipografia

- Escala fixa: `fs-caption` 11, `fs-small` 12, `fs-body` 13, `fs-title` 15, `fs-headline` 20,
  `fs-display` 28.
- Títulos de seção em verde e Bold (`Rotulo`).
- Números que mudam a cada segundo (cronômetros) usam células de largura fixa para não "dançar".
- Texto que não cabe é truncado com reticências, nunca cortado no meio do caractere. Domínios
  longos são abreviados no meio, porque diferem no começo e no fim.

## Movimento

- **Feedback no pointer-down:** o controle encolhe para 0.97 ao ser pressionado.
- **Springs sem bounce por padrão.** Um leve bounce só onde ajuda a ler a mudança (a pílula do
  aluno ao expandir).
- **A saída faz o mesmo caminho da entrada, mais rápida.**
- **Nada de animação em loop.** O anel de alerta pulsa uma vez a cada piora de status. A única
  exceção é o indicador de espera enquanto o SUAP responde, e ele para com "Reduzir animações".
- **Ação de teclado não anima:** modais abertos ou fechados por atalho, Esc ou Enter aparecem e
  somem na hora.

## Interação

- **Teclado em tudo:** o que se aperta recebe foco pelo Tab e funciona com Enter ou Espaço
  (`Foco`). O anel de foco aparece só pelo teclado; o clique não deixa anel. Ver também "Acessibilidade".
- **Alvo mínimo de 32 px**, mesmo quando o desenho é menor.
- **Botão só de ícone tem dica** (`Dica`), que aparece depois de um instante com o ponteiro em cima.
- **Atalhos:** Esc fecha o modal ou volta um passo (limpa a busca); Ctrl+F vai para a busca;
  Ctrl+, abre as configurações; F10 abre os menus;
  Ctrl+Z desfaz; Enter no assento abre os detalhes; Ctrl+Enter ou Ctrl+clique seleciona.
  Nas janelas e na preparação, os mesmos atalhos valem onde fazem sentido: Ctrl+F busca na
  janela aberta, Ctrl+N cria ou adiciona (outra turma, laboratório, site, programa), Ctrl+I
  importa uma lista, Ctrl+S salva o laboratório, Ctrl+Enter faz a ação principal (abrir o
  painel, preparar a turma criada) e Ctrl+1…4 troca de seção ou aba. Esc limpa a busca da
  janela antes de fechá-la. As teclas aparecem nos campos de busca e nos itens de trilho;
  botões não carregam teclas. Todos estão na lista de atalhos das configurações.
- **Desfazer em vez de perguntar:** ações reversíveis (remover site, limpar seleção) acontecem na
  hora e oferecem "Desfazer" no toast. Confirmação só para o que não volta atrás, como encerrar
  a avaliação.
- **Uma informação, um lugar:** quem está em alerta aparece no próprio cartão da grade (status em
  palavra e cor) e é revisado nos detalhes do aluno; a "Atividade" da barra lateral é o registro
  de tudo: quem (ou o quê), o ponto da severidade e a hora na primeira linha, o que aconteceu
  na segunda. Nenhum painel repete o que outro já mostra (no cartão, bloqueio e transmissão
  aparecem na linha do programa, não também como marca).
- **Detalhes do aluno:** coluna lateral tonal com quem é, onde está, os dados e as ações;
  à direita, linha do tempo, processos e tela. O nome não se repete nas linhas da linha do
  tempo, e "Marcar como visto" só aparece quando há o que revisar.
- **A avaliação tem começo, meio e fim:** tudo se decide na preparação, então "Iniciar
  avaliação" começa direto, sem outra janela; encerrar abre o resumo com o que ainda pede
  revisão. Um modal aberto a partir dele volta para ele ao fechar.
- **Avaliação que ficou aberta:** se o painel fechou no meio de uma avaliação, os computadores
  seguem monitorando, e a tela inicial mostra "Avaliação em andamento: nome", com a turma e a
  hora em que começou, "Voltar ao painel" (verde) e "Encerrar" (pede um segundo clique, porque
  não volta atrás). Abrir a mesma turma também volta ao painel dela. Iniciar outra avaliação
  encerra e lacra a que ficou aberta antes, e um aviso diz isso: as duas nunca se misturam.
- **Importar em vez de digitar:** listas longas aceitam arquivo CSV, TXT ou JSON (sites,
  programas e extensões, a lista de alunos de uma turma criada à mão). As configurações e os
  laboratórios são exportados e importados em JSON, para levar a outro computador. Um
  programa ou extensão também pode ser acrescentado à mão; os de fábrica só desligam, os
  acrescentados têm o X para sair da lista.
- **O aluno também fala:** "Chamar professor" e "Terminei" ficam na pílula. Terminar confirma no
  próprio cartão, porque desliga o monitoramento. O chamado tem um botão "Atender" no aviso e
  nos detalhes; o aluno vê que o professor está a caminho.
- **Volta à avaliação só com o professor:** o pedido do aluno que reiniciou ou trocou de
  computador chega como aviso crítico ("Ana Lima pede para voltar", "LAB03-PC02 · estava em
  LAB03-PC01") com "Ver", que abre os detalhes de quem pede (sem assento com o aluno, o botão
  é "Autorizar"). Nos detalhes, o cartão "Pede para voltar à avaliação" diz onde e por quê e
  vem antes do chamado, com "Recusar" e "Autorizar" (o verde); "Atender" e "Marcar como visto"
  ficam secundários enquanto o pedido espera. Autorizado com a máquina fora do ar, o cartão diz
  que a avaliação continua quando ela reconectar e oferece "Cancelar autorização".
- **Falha à vista, sem drama:** sem conexão com o laboratório, uma faixa âmbar diz o que está
  acontecendo e que nada se perde; quando a conexão volta, um aviso diz quanto foi sincronizado.
- **Comandos nos menus da barra de título** (Avaliação, Alunos, Ajuda), como num app de desktop:
  cada item diz o que faz, mostra o atalho quando há um, e itens indisponíveis aparecem apagados
  em vez de sumir. Itens que abrem uma janela terminam em "…". F10 abre os menus pelo teclado.
- **Encerrar pelo menu também confirma:** o menu leva ao botão da barra lateral já pedindo a
  confirmação, em vez de abrir outra janela.
- **Configurações valem na hora:** sem botão "Salvar". "Restaurar padrões" oferece "Desfazer";
  só o que não volta atrás (apagar dados) pede um segundo clique para confirmar.
- **Detalhes com busca:** linha do tempo, processos (nome, descrição ou PID) e navegador
  (aba ou domínio) aceitam filtro; Ctrl+F foca o campo e Esc limpa antes de fechar o modal.
  A rolagem funciona pela roda do mouse e continua trazendo controles focados para a vista.
  Uma nova busca volta ao primeiro resultado; atualizações dos dados preservam a posição.
- **Busca em toda lista longa:** as configurações abrem com o cursor na busca, que aceita
  sinônimos ("escuro" encontra "Tema") e ignora acentos.
- **Estados vazios ensinam:** dizem o que falta e como resolver ("Nenhum aluno encontrado",
  com a dica "[Esc] para limpar a busca"; "Nenhuma turma encontrada no SUAP hoje", com
  "Criar turma").
- **Nada inventado fora da demonstração:** o que não veio do SUAP nem do registro da central não
  aparece como dado. Sem a lista da turma, a estimativa do professor ("Alunos esperados") é só
  um número, marcado "esperados", e nunca vira nomes; sem lista e sem estimativa, o cartão diz
  "Alunos entram pela matrícula" e a presença fica só com quem entrou ("12", não "12/0"). O que
  o registro não guarda (o laboratório ou a estimativa de uma avaliação antiga) fica de fora da
  linha, em vez de preenchido.
- **Teclas em dica são teclas:** fora de menus e tooltips, um atalho aparece como tecla
  desenhada (`Tecla`, com a borda de baixo mais grossa) seguida da ação: `DicaAtalho` monta
  "[Ctrl] + clique para selecionar". Menus mostram o atalho em texto, alinhado à direita;
  tooltips usam "Fechar (Esc)".
- **Busca com cara de campo:** `CampoBusca` tem 36 px, borda fina (verde no foco), lupa de
  traço e, vazio, mostra o atalho em teclas; com texto, vira um X para limpar.
- **Aceitar entrada bagunçada:** a matrícula pode vir com espaços, pontos ou traços; os domínios
  são normalizados (um link vira o domínio, e o caminho sai com aviso, porque o agente só vê o
  nome do site); a busca ignora acentos e maiúsculas.
- **Recusar com motivo, sem apagar:** o que não é nome de site (espaço, sem ponto, IP, acento)
  fica no campo com borda vermelha e o motivo logo abaixo. O motivo some quando se volta a digitar.
- **Responsivo sem cortar:** a janela vai de 960 × 600 (meia tela de 1920 ou um notebook de
  1366 × 768) a telas grandes. Nada se sobrepõe nem fica fora de alcance; o que não cabe rola.
  - **Abertura:** o painel abre em 1440 × 900, centralizado; se isso não cabe no monitor
    (1366 × 768, 1024 × 768), abre maximizado em vez de ficar com a borda para fora da tela.
  - **Largura:** abaixo de 1100 px as barras laterais afinam; abaixo de 1180 px o resumo
    "Como vai ficar" da preparação sai (cada linha dele tem a sua seção no trilho); abaixo de
    1300 px a boas-vindas tira a coluna verde. As turmas quebram linha em vez de sair da tela.
  - **Altura:** abaixo de 700 px a barra lateral do painel fica compacta (cronômetro menor, a
    legenda sobe para a linha da fase e as máquinas entram no bloco de presença), para a
    atividade continuar visível. Trilhos dos modais e a boas-vindas rolam quando faltam linhas.
  - **Grade:** no cartão estreito, o status desce para a linha da janela; se o nome curto não
    cabe, fica o primeiro nome inteiro (iniciais no avatar e nome completo no leitor de tela),
    nunca um nome cortado ao meio.
  - **Tela grande:** os cartões têm largura máxima; a grade e o conteúdo ficam centrados em
    vez de esticar.

## Acessibilidade

Adaptado das [accessibility-skills](https://github.com/mgifford/accessibility-skills) (feitas
para a web) para o Slint, que expõe a interface aos leitores de tela pelo AccessKit (AT-SPI no
Linux, UI Automation no Windows).

- **Todo controle tem nome e papel.** Os componentes de `ui/components.slint` já trazem
  `accessible-role` e `accessible-label`: `Button` usa o texto (ou `nome`, se só tiver ícone),
  `IconButton` usa a `dica`, `Switch` e `Segmented` usam `nome`, `TextField` e `CampoBusca`
  usam `nome` (o rótulo de cima) e o placeholder como dica. Componente novo que recebe clique
  declara o papel na raiz, `forward-focus` para o `Foco` e `accessible-action-default`; o texto
  interno fica com `accessible-role: none` para não ser lido duas vezes. Ícones são decorativos.
- **Uma frase por cartão:** o assento é lido como "LAB03-PC08, Clara Vasconcelos, Crítico,
  janela: chatgpt.com, 2 ocorrências"; a atividade, como "Crítico. Nome, o que fez, hora"; o
  cronômetro, inteiro ("Tempo 1:24:59"), nunca dígito a dígito.
- **Janelas prendem o foco:** ao abrir, o foco entra na janela, que se anuncia pelo título
  (todo modal tem `title`, mesmo sem cabeçalho desenhado). O Tab só anda dentro dela (`Camada`:
  o Slint não tem `inert`) e, ao fechar, o foco volta ao controle que a abriu pelo teclado.
  Listas roláveis trazem o controle focado para a vista.
- **Grade como uma grade:** o Tab entra na grade uma vez (no último assento focado) e as setas
  andam entre os assentos com aluno; Home e End vão ao começo e ao fim da fileira.
- **O que é mouse também é teclado:** miniaturas de captura, mensagens prontas, lugares da planta
  e do mapa de lugares, linhas do resumo e da checagem: todos com `Foco`. A explicação de uma
  configuração (dica do ícone de informação) aparece também quando o controle da linha está
  focado.
- **Avisos falam sozinhos:** a pilha de toasts é uma região ao vivo (educada); na pílula do aluno,
  site bloqueado, mensagem do professor e chamado atendido são anunciados na hora, sem precisar
  abrir a pílula com o ponteiro.
- **Contraste de 4,5:1 para texto** nos dois temas, inclusive o de apoio (`fg-3`). O verde do
  botão principal fica um tom abaixo do oficial (`#258535`), para o branco por cima passar de
  4,5:1; o âmbar leva texto escuro. Cor nunca fala sozinha: status sempre com a palavra.
  O vermelho tem dois papéis: `danger` é fundo sólido com branco por cima (botão de perigo,
  ícone de crítico) e `danger-text` é texto ou ícone sobre as superfícies ("Crítico", "Suspeito",
  campo inválido). No escuro, um só tom não passa de 4,5:1 nos dois papéis.
- **Regiões:** a grade, a tela de boas-vindas e a preparação são `main`; a barra lateral é
  `complementary`; a tela de entrar é `form`; a barra de título é `window-title-bar`.
- **Preferências** (Configurações > Aparência > Acessibilidade): "Tamanho da interface" (100%,
  110% ou 125%, por cima da escala do sistema), "Mais contraste" (textos de apoio e divisões
  mais fortes) e "Reduzir animações".
- **Como conferir:** com o AT-SPI ligado (`busctl --user set-property org.a11y.Bus /org/a11y/bus
  org.a11y.Status IsEnabled b true`), a árvore aparece no Accerciser ou no Orca. Desligue depois.

## Preparar a avaliação

Escolher a turma não abre o painel: abre a **preparação**, uma tela de trilho e conteúdo.

- **Avaliação:** nome (vai para o painel e o relatório) e duração, com a hora em que terminaria.
- **Laboratório:** a planta de cada laboratório em miniatura; marcar um troca a grade do painel.
  "Novo laboratório" e o lápis abrem o editor: nome, prefixo das máquinas, fileiras e colunas
  de cada lado, e um clique num lugar tira ou põe o computador. Fica salvo neste computador.
- **Lugares:** livres (cada aluno senta onde quiser) ou marcados. Marcados distribui a turma em
  ordem alfabética, espaçada ou aleatória, pulando máquinas desligadas; clicar num aluno e
  depois numa máquina muda o lugar (ocupada, os dois trocam).
- **Regras:** atalhos para sites, programas e monitoramento.
- "Abrir o painel" é a única ação verde. Antes de iniciar, o painel tem "Voltar à preparação".
- No painel, máquinas reservadas mostram "Aguardando" e o nome de quem senta ali; "Faltam N"
  abre a lista de quem ainda não entrou, com o lugar de cada um.

**Outra turma:** o último cartão da lista abre diários do SUAP de outros dias (reposição,
segunda chamada) ou cria uma turma à mão: sigla e, se quiser, uma lista colada com matrícula e
nome por linha. **Sem o SUAP:** a entrada tem "Entrar sem o SUAP" (só o nome do professor);
não é o caminho padrão, é a saída quando o SUAP está fora do ar.

## Modais: trilho e conteúdo

Todos os modais seguem o mesmo desenho dos detalhes do aluno:

- **Trilho** à esquerda (`Trilho`, tom neutro, cantos concêntricos): título e uma linha de apoio
  (`TituloTrilho`), os números que importam (`Campo`, grande quando é o dado principal), filtros
  e escolhas (`ItemTrilho`, a escolhida em cinza, nunca em verde) e, embaixo, **uma** ação
  principal verde seguida das secundárias como `ItemTrilho`.
- **Conteúdo** à direita: `CabecalhoConteudo` (título, apoio e o X), depois a lista. Linhas sem
  fundo, só o hover; cabeçalhos de coluna em caixa normal (`Coluna`); números em texto neutro,
  com o ponto vermelho ao lado quando há críticas. Lista vazia usa `Vazio` (ícone, frase, dica).
- Destinatários (transmitir, mensagem, bloquear) ficam no trilho como "Para quem".
- Botão verde que ainda não pode agir não aparece (ex.: "Enviar" só com texto escrito).
- Configurações usa o mesmo trilho, com a busca no topo.
- **Tela do aluno:** a captura mais recente em destaque, as anteriores numa faixa de
  miniaturas com a hora, e "Capturar agora" no cabeçalho e no trilho.

## App do aluno

Segue as mesmas regras do painel: avatar neutro, ícones de estado em caixa neutra (a cor vai só
no ponto da linha da sessão, com o rótulo sempre neutro) e verde só na ação principal. A
prévia de "Bloquear telas" no painel é uma miniatura fiel da tela `Bloqueada` do aluno: se uma
mudar, a outra muda junto.

Sem o agente (aberto à mão, ou o serviço não respondeu), o app só diz "O Atalaia não está ativo
nesta máquina", sem aluno, turma ou laboratório inventados. A demonstração do app existe só na
versão de demonstração.

Identificação: se a conta do Windows é a matrícula, o app pergunta "Você é Fulano?" direto. Em
conta genérica do laboratório (ou depois de "Não sou eu"), o campo "Matrícula" aparece com o foco
e o aluno confirma com Enter; a pergunta volta com o nome da turma. Sem resposta do painel em
20 segundos, o campo também aparece. Matrícula em uso em outro computador da avaliação: o campo volta
vazio, com o motivo embaixo ("Esta matrícula já está em uso no LAB03-PC01. Chame o professor."),
e o professor recebe um alerta com as duas máquinas. O mesmo vale para quem já entregou ("Você já
entregou esta avaliação.") e para a recusa do professor ("O professor não autorizou. Chame o
professor."). A prova que já tinha começado (o computador reiniciou, o aluno saiu da conta ou
mudou de máquina) espera o professor: no lugar do campo, o mesmo cartão da confirmação mostra o
relógio num ícone neutro, "Aguardando o professor autorizar sua volta", o motivo ("Sua avaliação
começou no LAB03-PC01.") e "Fique neste computador. Quando o professor autorizar, a avaliação
continua aqui."; o único botão, "Usar outra matrícula" (discreto, com o foco), volta ao campo.
Sem verde: não há nada a confirmar. A queda da rede não pede nada: o aluno continua de onde
estava. Já na pílula, se a prova passa para outra máquina, o app volta à entrada com o motivo
("Sua avaliação continua no LAB03-PC02."). Fora da lista, o aluno informa o nome;
a origem aparece nos detalhes como não conferida. O campo permite voltar à matrícula.
O cartão de identificação fica sempre na frente das outras janelas (como a pílula), para não
sumir atrás de um navegador em tela cheia; não rouba o foco de quem está digitando.

## Hover

`Theme.hover` é 7% de preto no claro e 8% de branco no escuro: abaixo disso some no branco.
Botões de apagar ou tirar usam `IconButton { perigo: true }`: no hover, fundo e ícone vermelhos.

## Versão de demonstração

Turmas, alunos, avaliações anteriores, ocorrências simuladas ("Demonstração", Ctrl+Shift+D), a
transmissão de tela simulada e as cenas existem só na versão de demonstração (`--features
demonstracao`). Nela, a janela se chama "Atalaia Demo" e a barra de título leva, ao lado da marca,
o selo âmbar chapado "DEMO · DADOS SIMULADOS" (no app do aluno, "DEMO"), em todas as telas, para
ninguém tomar um dado simulado por real. A versão normal não tem o selo nem nada simulado; a de
depuração (debug) também não: ela só escreve o registro de depuração.

## Barra de título

Nas telas com a coluna verde (boas-vindas e entrar), a barra fica **por cima** do conteúdo: o
verde sobe até o topo e a marca, o "ATALAIA" e o título ficam brancos sobre ele
(`TitleBar.sobre-faixa`). No painel, a barra fica acima do conteúdo, como antes.

## Entrar

A matrícula e a senha do SUAP são digitadas no próprio Atalaia; nada abre no navegador. Erro de
credencial apaga só a senha e mostra um ponto vermelho com a frase, sem caixa colorida.

O SUAP é opcional: o Atalaia precisa funcionar só com a rede do laboratório. "Entrar sem o
SUAP" pede só o nome; a tela inicial mostra "Sem SUAP · modo manual" e a turma é criada à mão
em "Outra turma" (sem lista, os alunos entram pela matrícula). Nas configurações, a conexão diz
"Sem SUAP" e a sincronização vira "Entrar com o SUAP".

Antes de entrar não há configurações: o botão some e o menu Ajuda leva só ao "Sobre".

## Exportar

PDF e CSV são gravados de verdade em `Documentos/Atalaia` (nunca sobrescrevem: "nome (2).pdf").
O PDF segue o padrão da tela de turmas e do IFRN: assinatura institucional no topo, a sigla
grande com a linha de setor (verde · ponto vermelho · verde), números em caixas cinza de cantos
redondos, severidade só no ponto e a faixa vermelho/verde/preto no pé de cada página.
O toast diz onde ficou e oferece **Abrir**. O PDF é escrito à mão em `core::exportar` (A4,
Helvetica, sem dependências); o CSV usa ponto e vírgula e BOM para o Excel.

## Privacidade (edital)

- **A grade nunca mostra a tela do aluno:** no máximo o título da janela em primeiro plano,
  acima do nome.
- **Captura de tela só sob demanda e só durante a avaliação** (item 3.3 b): fica nos detalhes
  do aluno, é registrada no histórico e mostra o horário em que foi feita.
- **O monitoramento começa quando o professor inicia a avaliação e termina ao encerrá-la**, e o
  aluno vê isso o tempo todo pela pílula.
- **Quem terminou deixa de ser monitorado:** o cartão perde até o título da janela e a máquina
  sai das ações em massa (mensagem, bloqueio, transmissão).
- **Avaliações anteriores têm prazo:** vêm do registro da central e são apagadas de vez (eventos e
  capturas) depois do prazo de guarda das configurações. Também podem ser apagadas uma a uma, com
  "Desfazer" enquanto o aviso está na tela.
- **Coletar só o necessário** (critério e, item 11): cada dado na tela precisa justificar por que
  o professor precisa dele.

## Texto

- Toda a interface em português do Brasil, com maiúscula só no início da frase.
- **Sem travessões nem hífens como separador:** "·" entre itens ("Main.java · Visual Studio
  Code"), "às" em intervalos de hora ("07:00 às 08:30").
- Frases curtas e diretas, sem jargão técnico para o professor ou o aluno.
- **Sem subtítulo que repete o título.** Nas configurações, a linha mostra só o título; a
  explicação vai para a dica do ícone de informação (e para o leitor de tela). À vista fica só
  o que o professor precisa saber antes de mexer: consequência ("Não dá para desfazer") ou
  garantia de privacidade ("Só a quantidade de linhas, nunca o conteúdo"). Seção não tem
  subtítulo.
- Toast: título com o que aconteceu e, abaixo, o alvo ("Captura salva no histórico" ·
  "LAB03-PC08").

## Como conferir

- Abrir o app em debug (`cargo run -p atalaia`), nos dois temas (`ATALAIA_TEMA=claro|escuro`).
- As cenas usam dados simulados, então só existem na versão de demonstração:
  `cargo run -p atalaia --features demonstracao` (e `-p atalaia-aluno --features demonstracao`).
- `ATALAIA_MINUTOS=<n>` avança a sessão das cenas em `n` minutos (padrão 5), para encher a
  atividade.
- `ATALAIA_CENA=<nome>` abre direto em um estado (lista em `crates/professor/src/cenas.rs` e
  `crates/aluno/src/cena.rs`).
- Pior caso: `ATALAIA_CENA=estresse` (nomes longos, 42 máquinas em alerta, mais de 500 eventos),
  na janela mínima.
- Tamanhos: a janela mínima (960 × 600), 1280 × 720 e 1920 × 1080.

## Desempenho sem regressão visual

Otimizações preservam todas as funcionalidades e a qualidade visual: animações, sombras,
transparência, tipografia, ícones, cores, estados, acessibilidade e interações. Trocar o
renderizador exige comparar os fluxos afetados no Windows, nos dois temas e nos tamanhos
mínimo e normal, incluindo a pílula e imagens de captura. Uma redução de memória não justifica
retirar recursos, reduzir a qualidade de imagens ou simplificar a interface.
