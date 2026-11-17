# Perguntas para os professores

Material de apoio para a reunião com os professores do Técnico em Informática e de ADS.
Objetivo: entender como a prova prática acontece de verdade, validar as ideias do Atalaia
(principalmente a integração com o SUAP e com o Google Sala de Aula) e ouvir o que eles
consideram útil, exagerado ou arriscado.

> **Pedido de sigilo.** Começar e terminar a reunião pedindo que as ideias apresentadas,
> em especial a do SUAP, não sejam comentadas com outras equipes até o resultado do desafio.

---

## 1. Como a prova prática acontece hoje

- [ ] Como vocês aplicam uma prova prática no laboratório, do começo ao fim?
- [ ] Quanto tempo dura, em média? Começa e termina no horário da aula do SUAP?
- [ ] A internet fica ligada durante a prova? Se fica, o que é permitido consultar
      (documentação oficial, Stack Overflow, material da disciplina, repositório próprio)?
- [ ] Como a prova chega ao aluno (pendrive, Sala de Aula, GitHub, pasta da rede) e como volta?
- [ ] Hoje, como vocês percebem que alguém colou? O que já pegaram?
- [ ] O que mais incomoda: IA no navegador, plugin na IDE, colega passando código, celular?

## 2. O laboratório

> Já sabemos (pela equipe): os PCs são Windows na prática; o login é com matrícula e senha; cada
> PC guarda o perfil de quem entrou nele (os arquivos não seguem o aluno para outro PC); não há
> restauração a cada reinício; a rede do laboratório é por cabo.

- [ ] O login com matrícula é de um domínio do campus (Active Directory)? Quem administra?
- [ ] O aluno tem conta de administrador nas máquinas? (Se não, ele não consegue parar um serviço do Windows.)
- [ ] Podemos instalar um serviço do Windows que liga junto com o PC e fica parado fora da prova?
- [ ] Há antivírus ou política do campus que bloqueia programas novos ou portas de rede?
- [ ] O aluno consegue ligar o celular no USB e usar a internet dele (roteamento USB)?
- [ ] O computador do professor fica na mesma rede dos alunos? Tem internet durante a aula?
- [ ] Há alguém da TI do campus que poderíamos consultar sobre rede e instalação?

## 3. O que é cola (e o que é normal)

- [ ] O que vocês consideram cola numa prova de programação?
- [ ] O que é normal e **não** pode virar alerta? Exemplos que estamos tratando como normais:
      copiar e colar entre arquivos próprios, `git pull` num repositório permitido, servidor de
      desenvolvimento local, Docker, mouse e teclado USB.
- [ ] IA rodando no próprio PC (Ollama, LM Studio) deve ser tratada igual à IA na internet?
- [ ] Clonar um repositório pessoal com código antigo é problema? Vocês informariam o
      repositório modelo da prova?
- [ ] Um alerta falso é pior que um alerta perdido? (Nossa regra: é pior acusar um inocente.)

## 4. SUAP

- [ ] Os diários de vocês têm horário e local (laboratório) preenchidos corretamente?
- [ ] Uma tela que já mostra "Agora: disciplina, laboratório, horário, alunos — Iniciar" ajudaria?
- [ ] Encerrar o monitoramento sozinho no fim do horário do diário faz sentido, ou a prova às vezes estoura?
- [ ] Mostrar a **foto do SUAP** de cada aluno no painel ajudaria a conferir quem está na máquina?
      Vocês veem algum problema nisso (LGPD, constrangimento)?
- [ ] Vocês aceitariam entrar com o login do SUAP no painel? Preferem:
      - (a) login pelo próprio SUAP (OAuth), em que o Atalaia nunca vê a senha, ou
      - (b) digitar a senha uma vez, sem que ela seja guardada?
- [ ] Sabem quem no IFRN autoriza o registro de uma aplicação OAuth no SUAP?
- [ ] Um relatório final com o cabeçalho do diário e a **lista de presença da avaliação** seria útil?
- [ ] Alguém já trouxe uma ideia parecida (integração com o SUAP para provas)?

## 5. Google Sala de Aula

- [ ] Vocês usam atividades do Sala de Aula como prova prática?
- [ ] Ver no painel quem já entregou (e ser avisado quando alguém sai sem entregar) ajudaria?
- [ ] Saber se a entrega foi feita de dentro do laboratório ou depois tem valor para vocês?
- [ ] Sabem se o Google do IFRN permite que um aplicativo leia o status das entregas?

## 6. Painel e alertas

- [ ] O que precisa estar à vista o tempo todo no painel? O que pode ficar escondido num clique?
- [ ] Alerta com som ajuda ou atrapalha durante a prova?
- [ ] O **bloqueio ativo** (fechar sozinho o programa proibido) deve vir ligado ou desligado?
- [ ] O **print da tela sob demanda** é útil? Capturar só a janela suspeita, desfocando o resto, é suficiente?
- [ ] A **quarentena** (tela do aluno travada quando o PC perde contato com o painel) é bem-vinda ou exagero?
- [ ] Vocês preferem perfis prontos (Prova sem internet · Consulta liberada · Só observar) ou configurar listas?

## 7. Relatório e uso posterior

- [ ] O que o relatório precisa ter para ser útil numa revisão de nota ou num processo disciplinar?
- [ ] PDF, CSV ou os dois? Por aluno, por máquina ou da turma inteira?
- [ ] Por quanto tempo vocês guardariam esses registros?

## 8. Distribuir e recolher a prova

- [ ] Distribuir o arquivo da prova e recolher as respostas pela rede local, direto no painel,
      seria útil? Ou o Sala de Aula/GitHub já resolve?

## 9. Privacidade e aviso aos alunos

- [ ] Como vocês preferem avisar os alunos de que o laboratório é monitorado (item 11.3 do edital)?
- [ ] Uma tela de regras que o aluno confirma no início da prova (o "bloco zero") é adequada?
- [ ] Quando algo é detectado, o aluno deve ver um aviso de que o professor foi avisado? Ou só o professor sabe?
- [ ] Há algo que vocês **não** gostariam que fosse coletado, mesmo que o edital permita?

## 10. Depois do desafio

- [ ] Se o projeto for adotado pelo NADIC (item 9.4), quem poderia manter a lista de IAs e extensões atualizada?
- [ ] Vocês usariam o Atalaia nas próprias provas? O que faltaria para isso?

---

## Perguntas para a comissão organizadora (por e-mail)

- [ ] A triagem será nos laboratórios Windows de sempre, com as contas de aluno comuns?
- [ ] O computador do professor terá internet antes da prova (para sincronizar com o SUAP)?
- [ ] A integração com o SUAP é permitida, desde que a prova funcione sem internet?
- [ ] Código iniciado antes de 15/11 é aceito, desde que declarado no README?
- [ ] Os alunos usarão contas comuns ou de administrador nas máquinas da triagem?
