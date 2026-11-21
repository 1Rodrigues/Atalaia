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
  professor pode trocar para escuro ou seguir o sistema nas configurações.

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
  (`Foco`). O anel de foco aparece só pelo teclado; o clique não deixa anel.
- **Alvo mínimo de 32 px**, mesmo quando o desenho é menor.
- **Botão só de ícone tem dica** (`Dica`), que aparece depois de um instante com o ponteiro em cima.
- **Atalhos:** Esc fecha o modal ou volta um passo (limpa a busca); Ctrl+F vai para a busca;
  Ctrl+, abre as configurações; F10 abre os menus;
  Ctrl+Z desfaz; Enter no assento abre os detalhes; Ctrl+Enter ou Ctrl+clique seleciona.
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
- **A avaliação tem começo, meio e fim:** iniciar passa por uma checagem do que vai valer
  (desligável nas configurações), com atalhos para corrigir na hora; encerrar abre o resumo com o
  que ainda pede revisão. Um modal aberto a partir deles volta para eles ao fechar.
- **O aluno também fala:** "Chamar professor" e "Terminei" ficam na pílula. Terminar confirma no
  próprio cartão, porque desliga o monitoramento. O chamado tem um botão "Atender" no aviso e
  nos detalhes; o aluno vê que o professor está a caminho.
- **Falha à vista, sem drama:** sem conexão com o laboratório, uma faixa âmbar diz o que está
  acontecendo e que nada se perde; quando a conexão volta, um aviso diz quanto foi sincronizado.
- **Comandos nos menus da barra de título** (Avaliação, Alunos, Ajuda), como num app de desktop:
  cada item diz o que faz, mostra o atalho quando há um, e itens indisponíveis aparecem apagados
  em vez de sumir. Itens que abrem uma janela terminam em "…". F10 abre os menus pelo teclado.
- **Encerrar pelo menu também confirma:** o menu leva ao botão da barra lateral já pedindo a
  confirmação, em vez de abrir outra janela.
- **Configurações valem na hora:** sem botão "Salvar". "Restaurar padrões" oferece "Desfazer";
  só o que não volta atrás (apagar dados) pede um segundo clique para confirmar.
- **Busca em toda lista longa:** as configurações abrem com o cursor na busca, que aceita
  sinônimos ("escuro" encontra "Tema") e ignora acentos.
- **Estados vazios ensinam:** dizem o que falta e como resolver ("Nenhum aluno encontrado ·
  Esc limpa a busca").
- **Aceitar entrada bagunçada:** a matrícula pode vir com espaços, pontos ou traços; os domínios
  são normalizados; a busca ignora acentos e maiúsculas.
- **Responsivo sem cortar:** na janela mínima (1200 × 760), rótulos encurtam e depois viram só
  ícones com dica, e as barras laterais recolhem para um trilho. Nada se sobrepõe nem some.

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

## App do aluno

Segue as mesmas regras do painel: avatar neutro, ícones de estado em caixa neutra (a cor vai só
no ponto da linha da sessão, com o rótulo sempre neutro) e verde só na ação principal. A
prévia de "Bloquear telas" no painel é uma miniatura fiel da tela `Bloqueada` do aluno: se uma
mudar, a outra muda junto.

## Hover

`Theme.hover` é 7% de preto no claro e 8% de branco no escuro: abaixo disso some no branco.
Botões de apagar ou tirar usam `IconButton { perigo: true }`: no hover, fundo e ícone vermelhos.

## Barra de título

Nas telas com a coluna verde (boas-vindas e entrar), a barra fica **por cima** do conteúdo: o
verde sobe até o topo e a marca, o "ATALAIA" e o título ficam brancos sobre ele
(`TitleBar.sobre-faixa`). No painel, a barra fica acima do conteúdo, como antes.

## Entrar

A matrícula e a senha do SUAP são digitadas no próprio Atalaia; nada abre no navegador. Erro de
credencial apaga só a senha e mostra um ponto vermelho com a frase, sem caixa colorida.

O SUAP é opcional: o Atalaia precisa funcionar só com a rede do laboratório. "Entrar sem SUAP"
pede só o nome; a tela inicial mostra "Sem SUAP" e, no lugar das turmas, "Abrir o laboratório"
(avaliação sem turma, com os alunos entrando pela matrícula). Nas configurações, a conexão diz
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
- **Avaliações anteriores têm prazo:** somem depois do prazo de guarda das configurações e
  podem ser apagadas uma a uma.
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
- `ATALAIA_MINUTOS=<n>` avança a sessão das cenas em `n` minutos (padrão 5), para encher a
  atividade.
- `ATALAIA_CENA=<nome>` abre direto em um estado (lista em `crates/professor/src/cenas.rs` e
  `crates/aluno/src/cena.rs`).
- Pior caso: `ATALAIA_CENA=estresse` (nomes longos, 42 máquinas em alerta, mais de 500 eventos),
  na janela mínima.
