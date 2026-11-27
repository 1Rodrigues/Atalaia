# Instalação do Atalaia nos computadores do IFRN

A partir da versão 0.4.0 existe **um arquivo só**: o `Atalaia-Setup-0.4.0.exe`. É o mesmo Setup nos
dois tipos de computador. Na segunda tela, ele pergunta qual dos dois é:

- **PC da mesa do professor**: instala o painel (`atalaia.exe`), com a central que recebe os agentes
  (não há servidor à parte). Cria a **chave de instalação** do laboratório.
- **Computador de aluno**: instala o agente e o app do aluno. Usa a chave de instalação, que ele acha
  sozinho ao lado do Setup.

## A ideia: instala-se o laboratório, não o professor

| Regra | O que significa |
|---|---|
| A unidade de instalação é o laboratório | O PC da mesa guarda a identidade do laboratório na pasta do computador (`C:\ProgramData\Atalaia\painel`), não no perfil de quem entrou no Windows |
| O professor não instala nada | Senta na mesa, abre o Atalaia pelo atalho e entra com o SUAP. Qualquer professor, em qualquer dia |
| Trocar de professor não exige nada | Os computadores dos alunos não são tocados |
| O técnico só volta quando muda o hardware | Laboratório novo, PC novo ou PC formatado |
| Laboratórios não se misturam | Cada PC de aluno conhece só a mesa do seu laboratório (a chave de cada mesa é diferente) |

## Antes de começar

| Item | Requisito |
|---|---|
| Sistema | Windows 10 ou 11, 64 bits. Nada mais para instalar (nem Python, nem Visual C++ Redistributable) |
| Rede | Mesa do professor e computadores dos alunos **na mesma rede local** (a mesma faixa de IP). Não precisa ser cabo, mas o Wi-Fi do campus costuma ser outra rede |
| Administrador | O técnico, uma vez em cada computador (o Setup pede o UAC no início) |
| Pendrive | Com o `Atalaia-Setup-0.4.0.exe`. A chave de instalação vai para a mesma pasta |
| Contas dos alunos | Conta comum; o nome de usuário do Windows é a matrícula |

> **Congelamento de imagem.** Se os computadores do laboratório voltam a uma imagem a cada
> reinício (Deep Freeze ou parecido), o Atalaia precisa estar na imagem, ou `C:\Program Files\Atalaia`
> e `C:\ProgramData\Atalaia` precisam ficar fora do congelamento. Senão, a instalação some no
> próximo reinício.

## 1. PC da mesa do professor (uma vez por laboratório)

1. Copie o `Atalaia-Setup-0.4.0.exe` para o pendrive e rode o Setup **do pendrive**. Assim a chave
   de instalação já fica no pendrive, ao lado dele.
2. O Windows pergunta se o Setup pode fazer alterações (UAC): **Sim**.
3. **Avançar** na tela de boas-vindas.
4. Em **O que é este computador?**, escolha **PC da mesa do professor do laboratório** → **Avançar**
   → **Instalar**.
5. Na tela final, o Setup mostra onde gravou a chave: `atalaia-chave.atalaia`, no pendrive. Deixe
   marcado **Abrir o Atalaia agora** e clique em **Concluir**.

<p>
  <img src="imagens/instalacao/1-setup-tipo.png" width="420" alt="Setup: O que é este computador? PC da mesa do professor ou computador de aluno">
  <img src="imagens/instalacao/2-setup-final-mesa.png" width="420" alt="Setup da mesa concluído, com o caminho da chave de instalação no pendrive">
</p>

O Setup também:
- libera o painel no firewall do Windows (8443/TCP e 48555/UDP), sem o aviso de "Permitir acesso";
- cria o atalho **Atalaia** na área de trabalho e no menu Iniciar, para todos os usuários do Windows.

Não precisa de PowerShell.

**Guarde o pendrive com a chave.** Ela serve para instalar todos os computadores dos alunos deste
laboratório, hoje e no futuro. A chave vai cifrada, mas trate-a como uma senha: com ela, um
computador passa a se ligar a este painel.

## 2. Cada computador de aluno

Com o mesmo pendrive (o `Atalaia-Setup-0.4.0.exe` e o `atalaia-chave.atalaia` na mesma pasta):

1. Rode o Setup do pendrive → UAC: **Sim** → **Avançar**.
2. Escolha **Computador de aluno** → **Avançar** → **Instalar**.
3. Abre a planta do laboratório, com **Chave encontrada** e o nome da mesa que gerou a chave.
   Escolha o **laboratório** e clique no **PC**. Embaixo aparece "Instalar em LAB03-PC07".
4. Clique em **Instalar** e depois em **Concluir**.
5. Tela final do Setup: "Este computador já aparece no painel do professor" → **Concluir**.

<p>
  <img src="imagens/instalacao/3-setup-resumo-aluno.png" width="420" alt="Resumo do Setup do aluno, com a chave encontrada no pendrive">
  <img src="imagens/instalacao/4-planta-chave-encontrada.png" width="420" alt="Planta do laboratório com a chave encontrada, da mesa PROFESSOR">
</p>

O painel do professor não precisa estar aberto durante a instalação. A máquina aparece na planta
dele, no lugar escolhido, assim que o Atalaia abrir na mesa.

Antes da prova, **tire o pendrive**: pendrive conectado gera alerta.

### Instalação silenciosa (opcional)

Num terminal de administrador, na pasta do pendrive:

```
Atalaia-Setup-0.4.0.exe /VERYSILENT /TIPO=mesa
Atalaia-Setup-0.4.0.exe /VERYSILENT /TIPO=aluno /LAB=LAB03 /PC=7
```

`/CHAVE=D:\outra-pasta\atalaia-chave.atalaia` indica a chave quando ela não está ao lado do Setup.

## 3. O professor, no dia a dia

1. Abre o **Atalaia** pelo atalho da área de trabalho da mesa.
2. Entra com a matrícula e a senha do SUAP. Sem internet, usa **Entrar sem o SUAP** e digita o nome.
3. Escolhe a turma (ou **Criar turma**, colando "matrícula nome" por linha), confere o laboratório em
   **Preparar avaliação** e clica em **Abrir o painel**.

Nada de código, arquivo ou configuração por professor.

Outra conta do Windows na mesma mesa vê o mesmo laboratório, com os PCs já conectados. O print
abaixo é do teste de 27/11, com a conta Tecnico depois da conta Professor:

<img src="imagens/instalacao/6-outra-conta-mesmo-laboratorio.png" width="640" alt="Outra conta do Windows na mesma mesa: LAB03-PC07 já conectado">

## 4. O aluno

O aluno entra no Windows com a própria conta (usuário = matrícula). Nada do Atalaia aparece até o
professor clicar em **Iniciar avaliação**. Aí a janela do Atalaia abre sozinha:

1. "Você é Ana Beatriz Lima?" → **Sou eu** (ou **Não sou eu**, que avisa o professor).
2. O aviso do que é acompanhado → **Estou ciente**.
3. Fica só a pílula "Monitorado · POO · 00:02:19" no canto da tela.

<img src="imagens/instalacao/5-painel-em-andamento.png" width="640" alt="Painel da mesa com a avaliação em andamento e Ana Lima no PC 07">

## Teste em Windows limpo (27/11/2026)

O roteiro acima foi seguido de ponta a ponta com o `Atalaia-Setup-0.4.0.exe` da release em dois
Windows 10 recém-instalados: a mesa e o LAB1-PC07. O vídeo da release mostra a execução, feita por
um roteiro automático de cliques (`~/VMs/atalaia/scripts/teste_instalacao.py`) que leva cerca de 6 min.

| Etapa | Resultado |
|---|---|
| Setup da mesa a partir do pendrive, conta Professor sem administrador (senha do técnico no UAC) | Passou. Sem aviso do SmartScreen, porque o arquivo veio de pendrive |
| Painel abre depois do Setup | Passou, sem o aviso de firewall |
| Setup do aluno com a chave ao lado | Passou. "Computador de aluno" já vem marcado e o resumo mostra a chave |
| PC aparece no painel no lugar escolhido | Passou, em segundos |
| Avaliação: identificação, aviso, pílula, encerramento | Passou |
| Outra conta do Windows na mesa | Passou: o mesmo laboratório, com o PC já conectado |

Defeitos achados e corrigidos antes da release (`a05cb4b`):
- o texto da tela final da mesa ficava cortado;
- o resumo do aluno mostrava a chave vazia;
- a opção "Computador de aluno" não vinha marcada com a chave ao lado.

## Suporte

| Situação | O que fazer |
|---|---|
| Professor novo | Nada |
| Computador de aluno novo ou formatado | Rodar o Setup nele, com a chave ao lado (passo 2) |
| Perdeu a chave | Um professor entra com o SUAP na mesa → **Configurações** → **Conta e SUAP** → **Chave de instalação** → **Salvar**. É a mesma chave: os computadores já instalados continuam valendo |
| A chave vazou | Na mesa, com o SUAP: **Configurações** → **Conta e SUAP** → **Gerar nova chave**. A chave antiga para de valer. Em cada computador dos alunos, rode o Setup de novo com a chave nova ao lado: ele passa para a chave nova e mantém o lugar na planta (a partir da 0.4.1; na 0.4.0, o Setup por cima não troca a chave) |
| PC da mesa mudou de IP | Nada: os agentes acham a mesa pela rede sozinhos |
| PC da mesa formatado | Rodar o Setup como mesa. Ele cria uma identidade nova, então os computadores dos alunos precisam do Setup de novo com a chave nova. Para evitar isso, copie antes a pasta `C:\ProgramData\Atalaia\painel` e devolva-a depois de instalar |
| Versão nova do Atalaia | Rodar o Setup novo em cada computador, **com a avaliação encerrada**. Ele lembra o tipo, não pergunta a chave nem o lugar na planta, e o agente continua no mesmo PC. Durante a prova, o agente encerra programas que rodam do pendrive, e isso inclui o Setup (vira alerta crítico no painel) |
| Desinstalar | **Configurações do Windows** → **Aplicativos** → **Atalaia** → **Desinstalar** (pede administrador; o aluno não consegue) |

As opções de chave nas Configurações só funcionam para quem entrou com o SUAP. Quem entrou sem o
SUAP vê as duas desabilitadas.

<img src="imagens/instalacao/7-configuracoes-chave.png" width="480" alt="Configurações, Conta e SUAP: Chave de instalação e Gerar nova chave, desabilitadas sem o SUAP">

## Conferir

| | |
|---|---|
| Painel (mesa) | `C:\Program Files\Atalaia\atalaia.exe` |
| Central do laboratório (mesa) | `C:\ProgramData\Atalaia\painel` (registro das avaliações, certificado, segredo, plantas). Fica depois de desinstalar, para uma reinstalação não invalidar a chave |
| Regras do firewall (mesa) | "Atalaia - painel (agentes)" e "Atalaia - painel (descoberta)" |
| Programa (aluno) | `C:\Program Files\Atalaia\` (agente, app do aluno, instalador, página de bloqueio) |
| Dados (aluno) | `C:\ProgramData\Atalaia\agente\` (só SYSTEM e Administradores) |
| Serviços (aluno) | `AtalaiaNucleo` e `AtalaiaVigia` (conta SYSTEM, início automático) |
| Situação do agente | `"C:\Program Files\Atalaia\atalaia-agente.exe" estado` |

Nos computadores dos alunos não entra nenhum driver, regra de firewall, mudança de DNS, `hosts`
ou proxy.

## Aviso do Windows ao abrir o Setup

Os executáveis ainda não têm assinatura digital. Por isso:

- **Baixado da internet:** o SmartScreen mostra "O Windows protegeu o computador". Clique em
  **Mais informações** → **Executar assim mesmo**.
- **Copiado para o pendrive:** em geral não há aviso. O SmartScreen olha uma marca que o navegador
  põe no arquivo baixado, e essa marca se perde ao copiar para um pendrive FAT32 ou exFAT.
- **UAC:** a pergunta de sempre aparece, com "Fornecedor: desconhecido" em vez de um nome.

### Como tirar o aviso

| Caminho | Custo | Observação |
|---|---|---|
| [SignPath Foundation](https://signpath.org) | Gratuito para projetos de código aberto | O repositório precisa ser público e com licença aberta (o Atalaia é MIT). Pede-se a adesão, e a assinatura entra no GitHub Actions. O certificado sai em nome da SignPath Foundation |
| Certum Open Source Code Signing | Dezenas de euros por ano | Certificado em nome de uma pessoa da equipe, com verificação de identidade |
| Certificado da instituição | — | Vale perguntar à TI do IFRN se há certificado de assinatura de código |
| Microsoft (Azure Artifact Signing) | Assinatura mensal | Hoje é limitado a alguns países e tipos de organização |

Duas coisas para saber:
- **Assinar não silencia o SmartScreen na hora.** Desde 2024, até um certificado EV precisa juntar
  reputação, com downloads ao longo de semanas. O que muda na hora é o UAC, que passa a mostrar o
  nome do fornecedor.
- **Se o Windows Defender apontar o arquivo como ameaça** (falso positivo), envie o arquivo para
  análise em <https://www.microsoft.com/wdsi/filesubmission>. A Microsoft costuma liberar em poucos
  dias.

Quando houver certificado, o workflow `interface` assina os `.exe` e o Setup antes de publicar. O
passo fica desligado enquanto o segredo não existir.

## Problemas comuns

| Sintoma | O que verificar |
|---|---|
| Máquina não aparece no painel | Atalaia aberto na mesa? Mesma rede (os três primeiros números do IP iguais, no `ipconfig`)? A chave usada é desta mesa? |
| "Não achei a chave de instalação" no Setup do aluno | O `atalaia-chave.atalaia` precisa estar na mesma pasta do Setup. Ou clique em **Cancelar** na mensagem para procurar o arquivo |
| "A chave de instalação foi alterada ou não é do Atalaia" | O arquivo foi editado ou se corrompeu. Salve de novo na mesa (Configurações → Chave de instalação) |
| Depois de "Gerar nova chave", um PC sumiu do painel | Esperado: ele foi instalado com a chave antiga. Rode o Setup nele com a chave nova |
| Janela do aluno não aparece | Ela só abre com a avaliação iniciada e com alguém logado no PC |
| Aparece e some | Dois PCs com o mesmo nome e a mesma imagem clonada: renomeie um deles |

## Versões anteriores (0.3.0)

Na 0.3.0 não havia Setup:
- o painel era um `atalaia.exe` solto, liberado no firewall pelo aviso do Windows;
- o professor gerava o `atalaia-pareamento.txt` nas Configurações e o levava ao `atalaia-instalador.exe`.

Cada professor tinha a própria identidade, guardada no seu perfil do Windows. Por isso, trocar de
professor obrigava a instalar de novo os computadores dos alunos.

O instalador da 0.4.0 ainda aceita o `atalaia-pareamento.txt`. Num computador de aluno da 0.3.0, o
Setup instala por cima, com a chave da mesa nova e o lugar escolhido de novo na planta.
