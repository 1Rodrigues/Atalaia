# Privacidade e uso responsável

Este documento mostra como o Atalaia atende ao item 11 do edital e à Lei nº 13.709/2018 (LGPD).
O princípio de projeto foi **coletar o mínimo que permite ao professor saber que algo fora do
combinado aconteceu** — e nada sobre o que o estudante faz dentro do combinado.

## Item 11.1 do edital

| Exigência | Como o Atalaia atende | Onde verificar |
|---|---|---|
| a) Monitorar somente durante a avaliação | Os detectores, a janela em foco, as abas e a captura só existem entre "Iniciar" e "Encerrar"; a biblioteca na sessão do estudante também não olha nada fora disso. Fora da avaliação o agente apenas mantém a conexão. Se o painel sumir, o agente para sozinho no prazo máximo da sessão (duração prevista + 30 min, teto de 12 h); a pausa empurra esse prazo no máximo 2 h | `agente/src/nucleo.rs` (`aplicar_sessao`, `conferir_prazo_e_usuario`); no protótipo, `nucleo.py`. Testes `test_fora_de_sessao_nada_e_observado` e `test_prazo_maximo_encerra_sozinho_mesmo_sem_painel` |
| a) Exclusivamente nos computadores do laboratório | O agente só existe onde o administrador o instalou e só responde ao painel com que foi pareado | `instalacao/` |
| b) Vedado coletar senhas, mensagens e teclas | Não há captura de teclado, de área de transferência, de conteúdo de rede ou de arquivos. Da rede, lê-se apenas o **nome do domínio**: no Windows, pelo aviso de consulta DNS do próprio sistema (ETW), sem ler pacotes; no Ubuntu, de um filtro no kernel que só deixa passar a consulta DNS e o começo do TLS, dos quais se lê só o nome | `agente/src/win/etw.rs`, `win/monitor.rs`; no protótipo, `detectores/farejador.py` |
| c) Dados na rede local, acessíveis só ao professor | Agente → central por TLS com certificado conferido; a central roda dentro do app do professor e só aceita agentes pareados; não há nenhum envio a servidor externo. Na máquina do estudante, o app do aluno só conversa com o núcleo do agente por um canal local que confere o executável dos dois lados | `crates/central/src/conexao.rs`, `agente/src/canal.rs`, `agente/src/win/auxiliar.rs`, `agente/sessao/src/windows/cano.rs` |
| d) Remoção completa pelo administrador | Desinstalador remove programa, serviços/tarefas e dados. O Atalaia não altera DNS, proxy, firewall nem o arquivo `hosts`. Faz duas alterações, anotadas e desfeitas: durante a avaliação, a **política dos navegadores** (lista de sites; padrão ligado, desligável), apagada no fim da avaliação, ao religar o agente sem avaliação e na desinstalação, devolvendo a política que a TI já tivesse; e, no Ubuntu, a **sessão X11** no GDM, com o original guardado ao lado e devolvido na desinstalação | `agente/src/win/servico.rs` e `agente/src/plataforma/linux/servico.rs` (`desinstalar`), `agente/src/navegadores.rs`, `win/navegadores.rs`, `plataforma/linux/navegadores.rs`, `instalacao/*/desinstalar-agente.*` |

Itens 11.2 a 11.4: os testes devem ocorrer em equipamentos próprios ou laboratórios autorizados;
os estudantes são avisados (ver abaixo); o uso de IA no desenvolvimento está declarado no README.

## O que sai da máquina do estudante — lista completa

| Dado | Quando | Para quê |
|---|---|---|
| Nome do computador, sistema operacional, nome do usuário logado | Ao conectar | Identificar a máquina na sala |
| Matrícula: no Windows, o usuário logado (o login do laboratório é a matrícula); no protótipo, a matrícula e o nome digitados | Início da avaliação e troca de usuário | Associar máquina e estudante (item 3.3 f) |
| Nome do programa **que está na lista de bloqueio**, caminho do executável e usuário | Quando é aberto | Requisito 3.2 a |
| Nome do domínio acessado e do programa que acessou | Quando há acesso à internet não liberado | Requisito 3.2 b |
| Endereço IP público e porta, quando não há nome de domínio | Idem | Requisito 3.2 b |
| Nome da extensão de IA instalada e do editor | Início e quando muda | Requisito 3.3 a |
| Nome do dispositivo USB ou do volume removível | Quando é conectado | Requisito 3.3 d |
| Nome de usuário que entrou e origem de sessão remota | Quando ocorre | Requisito 3.3 d |
| Título de qualquer janela aberta **somente se contiver palavra da lista** (vira evento) | Quando ocorre | Indício de uso de IA pelo navegador |
| Programa e título da **janela em foco** (não vira evento: aparece no cartão da máquina e é substituído a cada sinal) | A cada 2 s, só durante a avaliação | Mostrar ao professor o que está na tela de cada aluno sem precisar de captura |
| Títulos das **abas abertas** nos navegadores (Chrome, Edge, Firefox) e o **domínio da aba ativa**, lido na barra de endereço (o caminho e os parâmetros do endereço são descartados na máquina) | Só a pedido do professor, durante a avaliação | Conferência pontual; fechar uma aba |
| Domínio, programa e motivo de uma **aba fechada** pelo agente (site proibido) ou pelo professor | Quando ocorre | Requisito 3.2 b |
| O que o estudante faz no aviso e no app do aluno: "Estou ciente", "Chamar professor", "Terminei", "Não sou eu" | Quando ocorre | Transparência (item 11.3) e comunicação com o professor |
| Estado do próprio agente (parado, pausado, reerguido) | Quando ocorre | Requisito 3.2 c |
| Captura de tela (JPEG reduzido, todos os monitores), feita na sessão do estudante pelo próprio agente | Só a pedido do professor, durante a avaliação | Requisito 3.3 b |
| Lista de nomes dos programas abertos do usuário, com o número do processo, o dono e a memória em uso (sem janelas, sem argumentos) | Só a pedido do professor, durante a avaliação | Conferência pontual; encerrar um programa |
| Resumo do estado do agente (usuário logado, se está em avaliação, se o app do aluno está aberto, tamanho da fila, versão e, durante a avaliação, a janela em foco) | A cada 2 s, com o sinal de vida | Mostrar a situação da máquina (requisito 3.2 d) |

## O que nunca é coletado

Teclas digitadas; senhas; área de transferência; conteúdo de páginas, mensagens, e-mails ou
arquivos; URLs completas; histórico do navegador; áudio; webcam; localização; qualquer dado fora
do período da avaliação.

Os programas, sites e títulos de janela que **não** estão nas listas são conferidos na própria
máquina e descartados ali: não trafegam nem são gravados. As exceções são a janela em foco (só o
programa e o título, durante a avaliação) e, quando o professor pede, os títulos das abas e a
captura de tela. Da barra de endereço do navegador só sai o domínio; o resto do endereço não sai
da máquina.

## Captura de tela, janela em foco e abas

- **Captura:** só por ação explícita do professor, uma máquina por vez. Não há captura periódica
  nem transmissão contínua da tela. Desligável por avaliação ("Captura de tela sob demanda" nas
  configurações; a regra vai na política como `permitir_captura`).
- Recusada fora de avaliação em três pontos: na central, no núcleo do agente e na biblioteca que
  roda na sessão do estudante (`agente/sessao`). Com a captura desligada na avaliação, a central e o
  núcleo recusam.
- Cada pedido de captura vira um evento no registro (inclusive os que falharam), então o uso é
  auditável. A imagem é reduzida (largura máxima de 1600 px, JPEG) e fica apenas no computador do
  professor (`capturas/<sessão>/`).
- **Janela em foco:** o programa e o título da janela em primeiro plano acompanham o sinal de vida,
  só durante a avaliação. Não são gravados como evento: o professor vê no cartão da máquina, e o
  valor é substituído no sinal seguinte.
- **Abas:** a lista de títulos das abas e o domínio da aba ativa só são lidos quando o professor
  pede. Para isso o agente usa a acessibilidade do Windows (UI Automation), que expõe o que a
  própria janela do navegador mostra: nenhum conteúdo de página é lido. No Ubuntu, só o título da
  aba ativa de cada janela (o que o X11 mostra), sem o domínio.

Na versão anterior, o agente para Windows não capturava a tela (decisão 14 em
[`decisoes.md`](decisoes.md)). Com o app do aluno na sessão do estudante, a captura passou a ser
feita pelo próprio agente, com as mesmas regras.

## O que o agente faz na máquina do estudante

Além de observar, durante a avaliação o agente pode:

- **encerrar um programa** do estudante: um da lista de bloqueio, se o professor ligou o "Bloqueio
  ativo", ou um escolhido pelo professor na lista de programas. Nunca um programa do sistema, de
  outra conta ou o próprio agente;
- **fechar uma aba** de site proibido ou fora da lista de permitidos (se a regra `fechar_abas`
  estiver ligada) ou escolhida pelo professor, abrindo no lugar a página "Este site é bloqueado
  pelo Atalaia";
- **cobrir a tela** com um aviso quando o professor bloqueia as telas ou pausa a avaliação, e
  mostrar mensagens do professor;
- **gravar a política dos navegadores** com a lista de sites da avaliação (padrão ligado), para o
  próprio navegador recusar o site proibido. Enquanto ela existe, o navegador mostra "gerenciado
  pela sua organização". No fim da avaliação ela é apagada e a política anterior volta.

Cada uma dessas ações vira um evento (`processo_encerrado`, `aba_fechada`), com o motivo
(`politica` ou `professor`).

## Transparência com o estudante (item 11.3)

No início da avaliação, o app do aluno (ou, sem ele, uma janela do próprio agente) mostra que o
computador está sendo monitorado, o que é e o que não é coletado, e onde ficam os registros. O
estudante confirma com "Estou ciente", e a confirmação fica no registro (`aviso_aceito`). O texto
é o mesmo de [`aviso-aos-estudantes.md`](aviso-aos-estudantes.md#texto-da-tela-estou-ciente).
Durante a avaliação, o app mostra que o monitoramento está ligado; sem o app, uma faixa fica
visível no topo da tela ("AVALIAÇÃO EM ANDAMENTO · este computador está sendo monitorado
(Atalaia)"). No protótipo Python, a janela pede a matrícula e só fecha quando o estudante
confirma. Um texto para o professor ler ou
projetar antes da prova está em [`aviso-aos-estudantes.md`](aviso-aos-estudantes.md).

## Quem acessa o quê

| Dado | Onde fica | Quem acessa |
|---|---|---|
| Registro de eventos, participantes e lista da turma | Banco da central, no computador do professor | Quem usa o painel nesse computador (no protótipo Python, a interface só responde em `127.0.0.1`) |
| Janela em foco | Só na memória da central, substituída a cada sinal | Quem usa o painel durante a avaliação |
| Capturas de tela | `capturas/<sessão>/`, ao lado do banco | Idem |
| Fila de eventos ainda não entregues | `%ProgramData%\Atalaia\fila` (Windows) ou `/var/lib/atalaia-agente/fila` (Ubuntu), na máquina do estudante | Só o administrador e o próprio agente |
| Segredo de pareamento | `config.json` no agente; `atalaia.db` no painel | Administrador; quem usa o painel |
| Lista da turma | Só no painel | Nunca vai para as máquinas dos estudantes |

Os casos de uso que tocam em dado pessoal (UC06, UC07, UC11, UC12, UC18) estão em
[`casos-de-uso.md`](casos-de-uso.md), com as regras que limitam cada um.

## LGPD

| Tema | Tratamento no Atalaia |
|---|---|
| Finalidade (art. 6º, I) | Apoiar a integridade de avaliações práticas em laboratório; os dados não servem a outro uso |
| Adequação e necessidade (art. 6º, II e III) | Só ocorrências, só durante a avaliação; janela em foco sem registro; abas e tela só a pedido; lista completa acima |
| Transparência (art. 6º, VI) | Aviso na tela com "Estou ciente" registrado, indicação permanente de monitoramento, este documento público |
| Segurança (art. 6º, VII; art. 46) | TLS com certificado conferido, autenticação por segredo de pareamento, interface restrita ao computador do professor, pasta do agente restrita ao administrador, registro com cadeia de hash |
| Base legal | A definir pela instituição; a hipótese mais aderente é a execução de políticas públicas educacionais pela administração pública (art. 7º, III, c/c art. 23), com o IFRN como controlador |
| Retenção | Os registros ficam no computador do professor. O Atalaia não apaga registros sozinho; recomenda-se que o campus defina um prazo (por exemplo, até o fim do período de revisão de notas) e remova os dados depois |
| Direitos do titular (art. 18) | O relatório por máquina (PDF/CSV) permite entregar ao estudante tudo o que foi registrado sobre ele |
| Menores de idade | Há estudantes do Técnico Integrado com menos de 18 anos: o campus deve observar o art. 14 (melhor interesse) e informar os responsáveis conforme sua política |

A definição da base legal, do prazo de retenção e da comunicação aos responsáveis é da
instituição, não do software; os dois últimos itens da tabela são recomendações da equipe.
