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
- **Seleção:** cartão verde sólido com conteúdo branco. Sem contorno e sem fundo claro esverdeado.
- **Dois temas, claro e escuro:** toda tela é conferida nos dois. O claro é o padrão; o
  professor pode trocar para escuro ou seguir o sistema nas configurações.

## Superfícies e forma

- **Ilhas:** barra lateral, ferramentas, grade e ocorrências são superfícies separadas por tom
  sobre o fundo (`bg` → `surface` → `surface-2` → `surface-3`), sem bordas sólidas.
- **O que não é botão não parece botão:** a mesa do professor, por exemplo, é só rótulo e
  traço, sem preenchimento.
- **Raios contidos**, como os módulos do símbolo do IF: `r-sm` 6, `r-control` 7, `r-card` 9,
  `r-panel` 12, `r-modal` 14.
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
  de tudo: quem (ou o quê) e a hora na primeira linha, o que aconteceu na segunda, na cor da
  severidade, com o ícone num quadrado tonal da mesma cor. Nenhum painel repete
  o que outro já mostra.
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
- Frases curtas e diretas, sem jargão técnico para o professor ou o aluno.
- Toast: título com o que aconteceu e, abaixo, o alvo ("Captura salva no histórico" ·
  "LAB03-PC08").

## Como conferir

- Abrir o app em debug (`cargo run -p atalaia`), nos dois temas (`ATALAIA_TEMA=claro|escuro`).
- `ATALAIA_CENA=<nome>` abre direto em um estado (lista em `crates/professor/src/cenas.rs` e
  `crates/aluno/src/cena.rs`).
- Pior caso: `ATALAIA_CENA=estresse` (nomes longos, 42 máquinas em alerta, mais de 500 eventos),
  na janela mínima.
