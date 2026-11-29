# Instalação do Atalaia nos computadores do IFRN

Existe **um arquivo só**: o `Atalaia-Setup-0.4.2.exe`. É o mesmo Setup nos dois tipos de
computador. Na segunda tela, ele pergunta qual dos dois é:

- **Computador de aluno** (o padrão): instala o agente e o app do aluno. O técnico escolhe a **sala**
  e a **cadeira** deste computador. Usa a chave do laboratório, que ele acha sozinho ao lado do Setup.
- **PC da mesa do professor**: escolhe o **laboratório** desta mesa e instala o painel (`atalaia.exe`),
  com a central que recebe os agentes (não há servidor à parte). Cria a **chave do laboratório**
  (`atalaia-chave-LAB03.atalaia`).

Também existe o `Atalaia-Setup-0.4.2-depuracao.exe`, igual ao normal mais os registros de tudo, para
os testes (veja [Modo de depuração](#modo-de-depuração)).

## A ideia: instala-se o laboratório, não o professor

| Regra | O que significa |
|---|---|
| A unidade de instalação é o laboratório | O PC da mesa guarda a identidade do laboratório na pasta do computador (`C:\ProgramData\Atalaia\painel`), não no perfil de quem entrou no Windows |
| O professor não instala nada | Senta na mesa, abre o Atalaia pelo atalho e entra com o SUAP. Qualquer professor, em qualquer dia |
| Trocar de professor não exige nada | Os computadores dos alunos não são tocados |
| O técnico só volta quando muda o hardware | Laboratório novo, PC novo ou PC formatado |
| Um laboratório = uma mesa = uma chave | Na instalação, o PC da mesa escolhe o laboratório dele (LAB03, por exemplo) e cria a chave desse laboratório |
| Laboratórios não se misturam | Cada PC de aluno é instalado numa sala e numa cadeira, e só fala com a mesa daquela sala. A mesa recusa um PC instalado em outro laboratório |
| Um pendrive para o campus todo | As chaves de vários laboratórios cabem no mesmo pendrive, ao lado do Setup. No PC do aluno, aparecem como as salas que dá para escolher |

## Antes de começar

| Item | Requisito |
|---|---|
| Sistema | Windows 10 ou 11, 64 bits. Nada mais para instalar (nem Python, nem Visual C++ Redistributable). Para Ubuntu, veja [Ubuntu](#ubuntu) |
| Rede | Mesa do professor e computadores dos alunos **na mesma rede local** (a mesma faixa de IP). Não precisa ser cabo, mas o Wi-Fi do campus costuma ser outra rede |
| Administrador | O técnico, uma vez em cada computador (o Setup pede o UAC no início) |
| Pendrive | Com o `Atalaia-Setup-0.4.2.exe`. As chaves dos laboratórios vão para a mesma pasta |
| Contas dos alunos | Conta comum; o nome de usuário do Windows é a matrícula |

> **Congelamento de imagem.** Se os computadores do laboratório voltam a uma imagem a cada
> reinício (Deep Freeze ou parecido), o Atalaia precisa estar na imagem, ou `C:\Program Files\Atalaia`
> e `C:\ProgramData\Atalaia` precisam ficar fora do congelamento. Senão, a instalação some no
> próximo reinício.

## 1. PC da mesa do professor (uma vez por laboratório)

1. Copie o `Atalaia-Setup-0.4.2.exe` para o pendrive e rode o Setup **do pendrive**. Assim a chave
   do laboratório já fica no pendrive, ao lado dele.
2. O Windows pergunta se o Setup pode fazer alterações (UAC): **Sim**.
3. **Avançar** na tela de boas-vindas.
4. Em **O que é este computador?**, escolha **PC da mesa do professor do laboratório** (o padrão é
   computador de aluno) → **Avançar**.
5. Em **Qual é o laboratório desta mesa?**, escolha o laboratório (ou **Outro laboratório** e digite
   o prefixo, como `LAB07`) → **Avançar** → **Instalar**.
6. Na tela final, o Setup mostra onde gravou a chave: `atalaia-chave-LAB03.atalaia`, no pendrive.
   Deixe marcado **Abrir o Atalaia agora** e clique em **Concluir**.

O laboratório fica fixo nesta mesa: no painel, **Preparar avaliação** → **Laboratório** mostra só ele
(dá para corrigir a planta, mas não criar outro laboratório). Para mudar de laboratório, rode o Setup
de novo e escolha **PC da mesa** com outro laboratório; os PCs do laboratório antigo deixam de entrar.

<p>
  <img src="imagens/instalacao/1-setup-tipo.png" width="420" alt="Setup: O que é este computador? Computador de aluno (padrão) ou PC da mesa do professor">
  <img src="imagens/instalacao/1b-setup-laboratorio-da-mesa.png" width="420" alt="Setup da mesa: qual é o laboratório desta mesa?">
  <img src="imagens/instalacao/2-setup-final-mesa.png" width="420" alt="Setup da mesa concluído, com o caminho da chave do LAB03 no pendrive">
</p>

O Setup também:
- libera o painel no firewall do Windows (8443/TCP e 48555/UDP), sem o aviso de "Permitir acesso";
- cria o atalho **Atalaia** na área de trabalho e no menu Iniciar, para todos os usuários do Windows.

Não precisa de PowerShell.

**Guarde o pendrive com a chave.** Ela serve para instalar todos os computadores dos alunos deste
laboratório, hoje e no futuro. Repita o passo 1 na mesa de cada laboratório com o mesmo pendrive: cada
mesa grava a sua chave ao lado das outras. A chave vai cifrada, mas trate-a como uma senha: com ela, um
computador passa a se ligar a este painel.

## 2. Cada computador de aluno

Com o mesmo pendrive (o `Atalaia-Setup-0.4.2.exe` e as chaves dos laboratórios na mesma pasta):

1. Rode o Setup do pendrive → UAC: **Sim** → **Avançar**.
2. **Computador de aluno** já vem marcado → **Avançar** → **Instalar**.
3. Abre a planta, com **Chave encontrada**. Em **Laboratório** aparecem só as salas que têm chave no
   pendrive. Escolha a **sala** e clique na **cadeira** (o PC). Embaixo aparece "Instalar em LAB03-PC07".
4. Clique em **Instalar** e depois em **Concluir**.
5. Tela final do Setup: "Este computador já aparece no painel do professor" → **Concluir**.

<p>
  <img src="imagens/instalacao/3-setup-resumo-aluno.png" width="420" alt="Resumo do Setup do aluno, com a pasta das chaves no pendrive">
  <img src="imagens/instalacao/4-planta-chave-encontrada.png" width="420" alt="Planta com a chave do LAB03 encontrada e o PC 07 escolhido">
</p>

O painel do professor não precisa estar aberto durante a instalação. A máquina aparece na planta
dele, no lugar escolhido, assim que o Atalaia abrir na mesa.

Antes da prova, **tire o pendrive**: pendrive conectado gera alerta.

### Instalação silenciosa (opcional)

Num terminal de administrador, na pasta do pendrive:

```
Atalaia-Setup-0.4.2.exe /VERYSILENT /TIPO=mesa /LAB=LAB03
Atalaia-Setup-0.4.2.exe /VERYSILENT /TIPO=aluno /LAB=LAB03 /PC=7
```

Na mesa, o `/LAB=` é obrigatório na primeira instalação. No aluno, o Setup usa a chave do `LAB03` que
estiver ao lado dele. `/CHAVE=D:\outra-pasta\atalaia-chave-LAB03.atalaia` indica a chave quando ela
não está ao lado do Setup.

## 3. O professor, no dia a dia

1. Abre o **Atalaia** pelo atalho da área de trabalho da mesa.
2. Entra com a matrícula e a senha do SUAP. Sem internet, usa **Entrar sem o SUAP** e digita o nome.
   O painel é para professores: uma conta do SUAP que não é de servidor é recusada, a não ser as da
   equipe do Atalaia (abaixo).
3. Escolhe a turma (ou **Criar turma**, colando "matrícula nome" por linha), confere o laboratório em
   **Preparar avaliação** e clica em **Abrir o painel**.

Nada de código, arquivo ou configuração por professor.

Outra conta do Windows na mesma mesa vê o mesmo laboratório, com os PCs já conectados. O print
abaixo é do teste de 27/11, com a conta Tecnico depois da conta Professor:

<img src="imagens/instalacao/6-outra-conta-mesmo-laboratorio.png" width="640" alt="Outra conta do Windows na mesma mesa: LAB03-PC07 já conectado">

### Equipe do Atalaia (testes)

Ninguém da equipe tem conta de professor no SUAP. Na versão normal, a conta de aluno é recusada
na entrada; a equipe testa com "Entrar sem o SUAP" e uma turma criada à mão. Na versão de
demonstração ("Atalaia Demo", compilada com `cargo build --release -p atalaia -p atalaia-aluno
--features atalaia/demonstracao,atalaia-aluno/demonstracao`), as matrículas da equipe
(`20251094040011`, `20251094040004` e `20251094040030`) entram com a senha de verdade do SUAP: o
painel mostra o nome real e usa **turmas simuladas**, com a equipe dentro delas (para testar o app
do aluno com a própria matrícula).

Na versão de demonstração em modo de depuração, o arquivo `simulacao.json` (na pasta **Atalaia depuração** da área de trabalho,
criado na primeira vez que o painel abre) muda isso:

| Campo | Para que serve |
|---|---|
| `entrar` | Matrícula e senha do SUAP para o painel entrar sozinho ao abrir. A senha fica em texto puro: apague depois dos testes |
| `equipe` | Outras matrículas que entram com turmas simuladas |
| `turmas` | Troca as turmas de demonstração. Cada turma: `sigla`, `disciplina`, `curso`, `horario`, `duracao_min` e `alunos` (`matricula` e `nome`) |

## 4. O aluno

O aluno entra no Windows com a própria conta (usuário = matrícula). Nada do Atalaia aparece até o
professor clicar em **Iniciar avaliação**. Aí a janela do Atalaia abre sozinha:

1. "Você é Ana Beatriz Lima?" → **Sou eu** (ou **Não sou eu**, que avisa o professor).
2. O aviso do que é acompanhado → **Estou ciente**.
3. Fica só a pílula "Monitorado · POO · 00:02:19" no canto da tela.

<img src="imagens/instalacao/5-painel-em-andamento.png" width="640" alt="Painel da mesa com a avaliação em andamento e Ana Lima no PC 07">

## Ubuntu

Para laboratórios com Ubuntu 22.04 ou mais novo (64 bits), há dois pacotes `.deb` na release:

| Pacote | Computador | O que traz |
|---|---|---|
| `atalaia-agente_<versão>_amd64.deb` | Aluno | Agente, app do aluno e o "Instalador do Atalaia" |
| `atalaia-painel_<versão>_amd64.deb` | Mesa do professor | O painel (o mesmo do Windows), com a central que recebe os agentes |

A ideia é a mesma do Windows: a mesa do professor cria a chave do laboratório
(`atalaia-chave-LAB03.atalaia`), e cada computador de aluno é ligado a uma sala e a uma cadeira.
Mesa e alunos podem até ser de sistemas diferentes: o protocolo é o mesmo.

### Mesa do professor

```
sudo apt install ./atalaia-painel_<versão>_amd64.deb
```

Depois, com o pendrive conectado, prepare a mesa do laboratório (uma vez, como o Setup faz no
Windows). O Ubuntu pede a senha de administrador:

```
pkexec atalaia-painel --preparar-mesa --laboratorio LAB01 --professor professor --chave-em /media/$USER/PENDRIVE
```

Isso cria a central do laboratório em `/var/lib/atalaia-painel` e grava a chave
`atalaia-chave-LAB01.atalaia` no pendrive. A central (segredo de pareamento, certificado e
avaliações) é só do root e do grupo `atalaia` (pasta 2770, arquivos 0660): outra conta do
computador não lê nem troca nada. Entram no grupo as contas de `--professor` (pode repetir ou
separar por vírgula) e quem pediu a preparação; outra conta depois, com
`sudo adduser CONTA atalaia`, vale a partir do próximo login. Desinstalar o pacote não apaga essa
pasta: reinstalar não invalida a chave.

Abra "Atalaia - Painel do Professor" no menu. Se o firewall do Ubuntu (ufw) estiver ligado, o pacote
libera as portas dos agentes (8443/tcp e 48555/udp).

### Cada computador de aluno

1. `sudo apt install ./atalaia-agente_<versão>_amd64.deb` (ou dois cliques no arquivo).
2. Com a chave do laboratório no pendrive, abra **Instalador do Atalaia** no menu. Ele acha a chave no
   pendrive (ou em Downloads), mostra a planta, o técnico escolhe a cadeira, e o Ubuntu pede a senha
   de administrador (`pkexec`), como o Windows pede o UAC.
3. Sem interface, o mesmo pelo terminal:

   ```
   sudo atalaia-agente instalar --codigo ATL1-... --laboratorio LAB3 --pc 12
   ```

O que a instalação faz, e `sudo apt remove atalaia-agente` desfaz:

| O quê | Onde |
|---|---|
| Programa, app do aluno e a página "bloqueado pelo Atalaia" (`bloqueado.html`) | `/opt/atalaia` |
| Serviços `atalaia-agente` e `atalaia-vigia` (root, início automático, reerguidos em 1 s) | `/etc/systemd/system` |
| Dados (só o root lê) | `/var/lib/atalaia-agente` |
| Sessão gráfica em **X11** no GDM (vale a partir do próximo login; o original fica ao lado) | `/etc/gdm3/custom.conf` |
| Durante a avaliação, se ligada: política dos navegadores, apagada no fim | `/etc/opt/chrome`, `/etc/chromium`, `/etc/opt/edge`, `/etc/brave`, `/etc/firefox` |

> **Por que X11.** No Wayland (o padrão do Ubuntu) um programa não vê as janelas dos outros nem
> captura a tela sem perguntar ao usuário. Para manter o Wayland, instale com `--manter-wayland`:
> o resto funciona (programas, sites, dispositivos, mensagens, pausa), e o professor recebe o aviso
> "Sessão gráfica Wayland" na avaliação.

Os alunos entram com a própria conta (usuário = matrícula) e **não** podem ter `sudo`: com ele, a
conta pode parar os serviços (o painel registra a parada).

Conferir: `atalaia-agente estado` e `journalctl -u atalaia-agente`.

## Teste em Windows limpo (27/11/2026)

A 0.4.1 foi testada do mesmo jeito, com a mesa no LAB03: veja o [relatório da 0.4.1](relatorio-testes-0.4.1.md)
e o vídeo `atalaia-instalacao-0.4.1.mp4` da release. O texto abaixo é o teste da 0.4.0.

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

## Modo de depuração

O `Atalaia-Setup-0.4.2-depuracao.exe` instala o mesmo Atalaia e liga os registros. Use nos testes,
não nos laboratórios em uso. Ele cria a pasta **Atalaia depuração** na área de trabalho de todos os
usuários, com um arquivo por parte e por computador (dá para juntar as pastas de vários PCs num
pendrive sem um sobrescrever o outro):

| Arquivo | O que tem |
|---|---|
| `PROFESSOR painel.log` | Partida do painel, entrada no SUAP (cada chamada, com status e tempo, sem senha nem token), avisos da tela, chaves salvas |
| `PROFESSOR central.log` | Portas abertas, cada pergunta da descoberta (de qual IP), cada conexão de agente (aceita, pareamento inválido, de outro laboratório), eventos recebidos, comandos e início/fim da avaliação |
| `LAB1-PC07 instalador.log` | Chaves achadas no pendrive e o resultado da instalação do agente |
| `LAB1-PC07 aluno.log` | Tudo o que o app do aluno recebe do agente e manda para ele |
| `LAB1-PC07 agente.log` | Cópia do registro do próprio agente (partidas, paradas, falhas) |
| `<PC> diagnostico.log` | Retrato da rede, na partida do Windows e a cada 5 minutos (abaixo) |
| `<PC> setup <data>.log` | O registro do próprio Setup |

O diagnóstico (`atalaia.exe --diagnostico` na mesa, `atalaia-instalador.exe --diagnostico` no aluno,
agendado como SYSTEM) anota: `ipconfig /all`, rotas, ARP, Wi-Fi, quem escuta nas portas 8443 e 48555,
o estado do firewall e as regras do Atalaia, os serviços do agente, DNS e conexão com o SUAP e a
descoberta da mesa feita do mesmo jeito que o agente faz (quem respondeu, e se a assinatura é da mesa
deste PC ou de outra). Na mesa, também se o painel está escutando. Nunca entram o segredo do
laboratório, tokens ou senhas.

Desinstalar remove as tarefas agendadas e desliga o modo; a pasta de registros fica.

## Suporte

| Situação | O que fazer |
|---|---|
| Professor novo | Nada |
| Computador de aluno novo ou formatado | Rodar o Setup nele, com a chave do laboratório ao lado (passo 2) |
| Laboratório novo | Rodar o Setup como PC da mesa na mesa dele, com outro laboratório, e depois nos PCs dos alunos |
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
| Máquina não aparece no painel | Atalaia aberto na mesa? Mesma rede (os três primeiros números do IP iguais, no `ipconfig`)? O PC foi instalado na sala desta mesa? Com o Setup de depuração, o `central.log` da mesa diz por que um PC foi recusado |
| "Não achei nenhuma chave de laboratório" no Setup do aluno | A chave (`atalaia-chave-LAB03.atalaia`) precisa estar na mesma pasta do Setup. Ou clique em **Cancelar** na mensagem para procurar o arquivo |
| A sala do PC não aparece na lista | Falta a chave daquele laboratório no pendrive: instale (ou rode o Setup de novo) na mesa dele com o pendrive conectado |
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

Na 0.4.0, a chave (`atalaia-chave.atalaia`) não tinha laboratório e valia para qualquer sala. A 0.4.1
ainda aceita essa chave quando não há nenhuma chave de laboratório no pendrive. Ao atualizar uma mesa da
0.4.0, o Setup pergunta o laboratório dela.

O instalador ainda aceita o `atalaia-pareamento.txt`. Num computador de aluno da 0.3.0, o
Setup instala por cima, com a chave da mesa nova e o lugar escolhido de novo na planta.
