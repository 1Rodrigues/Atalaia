# Privacidade e uso responsável

Este documento mostra como o Atalaia atende ao item 11 do edital e à Lei nº 13.709/2018 (LGPD).
O princípio de projeto foi **coletar o mínimo que permite ao professor saber que algo fora do
combinado aconteceu** — e nada sobre o que o estudante faz dentro do combinado.

## Item 11.1 do edital

| Exigência | Como o Atalaia atende | Onde verificar |
|---|---|---|
| a) Monitorar somente durante a avaliação | Os detectores só existem entre "Iniciar" e "Encerrar". Fora disso o agente apenas mantém a conexão. Se o painel sumir, o agente para sozinho no prazo máximo da sessão (duração prevista + 30 min, teto de 12 h) | `nucleo.py` (`_rondas`, `_encerrar_sessao`), teste `test_ciclo_completo_de_uma_avaliacao` |
| a) Exclusivamente nos computadores do laboratório | O agente só existe onde o administrador o instalou e só responde ao painel com que foi pareado | `instalacao/` |
| b) Vedado coletar senhas, mensagens e teclas | Não há captura de teclado, de área de transferência, de conteúdo de rede ou de arquivos. Da rede, lê-se apenas o **nome do domínio** | `detectores/farejador.py` |
| c) Dados na rede local, acessíveis só ao professor | Agente → painel por TLS com certificado conferido; a interface do painel escuta só em `127.0.0.1`; não há nenhum envio a servidor externo | `painel/servidor.py`, `nucleo.py` |
| d) Remoção completa pelo administrador | Desinstalador remove programa, serviços/tarefas e dados; o instalador não altera registro, DNS, proxy ou firewall nas máquinas dos estudantes | `instalacao/*/desinstalar-agente.*` |

Itens 11.2 a 11.4: os testes devem ocorrer em equipamentos próprios ou laboratórios autorizados;
os estudantes são avisados (ver abaixo); o uso de IA no desenvolvimento está declarado no README.

## O que sai da máquina do estudante — lista completa

| Dado | Quando | Para quê |
|---|---|---|
| Nome do computador, sistema operacional, nome do usuário logado | Ao conectar | Identificar a máquina na sala |
| Matrícula e nome digitados pelo estudante | Início da avaliação | Associar máquina e estudante (item 3.3 f) |
| Nome do programa **que está na lista de bloqueio**, caminho do executável e usuário | Quando é aberto | Requisito 3.2 a |
| Nome do domínio acessado e do programa que acessou | Quando há acesso à internet não liberado | Requisito 3.2 b |
| Endereço IP público e porta, quando não há nome de domínio | Idem | Requisito 3.2 b |
| Nome da extensão de IA instalada e do editor | Início e quando muda | Requisito 3.3 a |
| Nome do dispositivo USB ou do volume removível | Quando é conectado | Requisito 3.3 d |
| Nome de usuário que entrou e origem de sessão remota | Quando ocorre | Requisito 3.3 d |
| Título da janela em foco **somente se contiver palavra da lista** | Quando ocorre | Indício de uso de IA pelo navegador |
| Estado do próprio agente (parado, pausado, reerguido) | Quando ocorre | Requisito 3.2 c |
| Captura de tela (JPEG reduzido) | Só a pedido do professor, durante a avaliação | Requisito 3.3 b |
| Lista de nomes dos programas abertos (sem janelas, sem argumentos) | Só a pedido do professor, durante a avaliação | Conferência pontual |

## O que nunca é coletado

Teclas digitadas; senhas; área de transferência; conteúdo de páginas, mensagens, e-mails ou
arquivos; URLs completas; histórico do navegador; áudio; webcam; localização; qualquer dado fora
do período da avaliação.

Os programas, sites e títulos de janela que **não** estão nas listas são conferidos na própria
máquina e descartados ali: não trafegam nem são gravados.

## Captura de tela

- Desligável por avaliação ("Permitir captura de tela").
- Só acontece por ação explícita do professor, uma máquina por vez. Não há captura periódica.
- Recusada fora de avaliação em três pontos: no painel, no núcleo do agente e no auxiliar.
- Cada pedido vira um evento no registro (inclusive os que falharam), então o uso da captura é
  auditável.
- A imagem é reduzida (largura máxima de 1600 px, JPEG) e fica apenas no computador do professor.

## Transparência com o estudante (item 11.3)

No início da avaliação, uma janela na máquina do estudante informa que o computador está sendo
monitorado, o que é e o que não é coletado, e só fecha quando ele confirma. Durante a avaliação,
uma faixa "Avaliação monitorada · Atalaia" fica visível. Um texto para o professor ler ou
projetar antes da prova está em [`aviso-aos-estudantes.md`](aviso-aos-estudantes.md).

## LGPD

| Tema | Tratamento no Atalaia |
|---|---|
| Finalidade (art. 6º, I) | Apoiar a integridade de avaliações práticas em laboratório; os dados não servem a outro uso |
| Adequação e necessidade (art. 6º, II e III) | Só ocorrências, só durante a avaliação; lista completa acima |
| Transparência (art. 6º, VI) | Aviso na tela, faixa permanente, este documento público |
| Segurança (art. 6º, VII; art. 46) | TLS com certificado conferido, autenticação por segredo de pareamento, interface restrita ao computador do professor, pasta do agente restrita ao administrador, registro com cadeia de hash |
| Base legal | A definir pela instituição; a hipótese mais aderente é a execução de políticas públicas educacionais pela administração pública (art. 7º, III, c/c art. 23), com o IFRN como controlador |
| Retenção | Os registros ficam no computador do professor. O Atalaia não apaga registros sozinho; recomenda-se que o campus defina um prazo (por exemplo, até o fim do período de revisão de notas) e remova os dados depois |
| Direitos do titular (art. 18) | O relatório por máquina (PDF/CSV) permite entregar ao estudante tudo o que foi registrado sobre ele |
| Menores de idade | Há estudantes do Técnico Integrado com menos de 18 anos: o campus deve observar o art. 14 (melhor interesse) e informar os responsáveis conforme sua política |

A definição da base legal, do prazo de retenção e da comunicação aos responsáveis é da
instituição, não do software; os dois últimos itens da tabela são recomendações da equipe.
