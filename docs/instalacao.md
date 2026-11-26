# Instalação do Atalaia nos computadores do IFRN

Há dois lados:

- **Painel do professor** (`atalaia.exe`), no computador da mesa do professor. A central que recebe os
  agentes roda dentro dele: não há servidor à parte.
- **Agente** (`atalaia-agente.exe` + `atalaia-aluno.exe`), em cada computador do laboratório. Quem
  instala é o `atalaia-instalador.exe`, escolhendo o PC na planta.

Este roteiro foi seguido do zero em duas máquinas Windows 10 Enterprise 22H2 recém-instaladas
(PROFESSOR e LAB1-PC07, numa rede local só entre as duas), em 26/11/2026. O vídeo desse teste
mostra cada passo.

## O pacote

O artefato `atalaia-windows-<commit>` do workflow **interface** (Actions do GitHub), ou o zip da
versão publicada, traz:

| Arquivo | Para quê | Onde vai |
|---|---|---|
| `atalaia.exe` | Painel do professor (com a central) | PC do professor |
| `atalaia-instalador.exe` | Instala o agente escolhendo o PC na planta | Pendrive do técnico |
| `atalaia-agente.exe` | Agente (serviços do Windows) | Pendrive → `C:\Program Files\Atalaia` |
| `atalaia-aluno.exe` | Janela do aluno durante a avaliação | Pendrive → `C:\Program Files\Atalaia` |
| `bloqueado.html` | Página "Este site é bloqueado pelo Atalaia" | (o agente grava a sua cópia) |
| `atalaia-suap.exe` | Opcional: testa a conta do SUAP (`docs/suap.md`) | — |

Nada mais precisa ser instalado: nem Python, nem o Visual C++ Redistributable (desde `9a490dd` os
executáveis levam o runtime dentro).

## Antes de começar

| Item | Requisito |
|---|---|
| Sistema | Windows 10 ou 11, 64 bits |
| Rede | Professor e laboratório na mesma rede local |
| Portas no PC do professor | 8443/TCP (agentes) e 48555/UDP (descoberta), de entrada |
| Portas nos PCs do laboratório | Nenhuma de entrada |
| Administrador | Uma vez no PC do professor (liberar o painel no firewall do Windows) e em cada PC do laboratório (instalar o agente) |
| Contas dos alunos | Conta comum; o nome de usuário do Windows é a matrícula |

> **Firewall e proxy.** O Atalaia não usa firewall nem proxy para bloquear nada: um site proibido é
> registrado e a aba é fechada pelo próprio navegador (UI Automation). O único contato com firewall é
> o **firewall do próprio Windows** no PC do professor, que pergunta uma vez se o painel pode receber
> as conexões dos agentes (passo 1.2). Nos PCs do laboratório não há regra nenhuma.

## 1. No computador do professor

1. Copie `atalaia.exe` para o computador (a área de trabalho serve). **Não rode direto do pendrive:**
   quando o pendrive sai para ir ao laboratório, o Windows fecha o painel, e nenhuma máquina aparece.
   Se o arquivo veio de um zip baixado da internet, o Windows pode avisar "O Windows protegeu o
   computador": clique em **Mais informações → Executar assim mesmo**. Os executáveis ainda não são
   assinados.
2. Abra o `atalaia.exe` (na primeira vez demora uns 30 s: o antivírus do Windows confere o
   arquivo novo). Se a janela passar da tela, maximize com **Win+↑**. Na primeira vez, aparece o **Alerta de Segurança do Windows** (firewall).
   Clique em **Permitir acesso**. Se o professor não for administrador, o Windows pede a senha de um
   administrador (o técnico digita).
   - **Não clique em Cancelar.** Cancelar cria uma regra que *bloqueia* o painel, e nenhuma máquina
     aparece. Para desfazer: Painel de Controle → Firewall do Windows Defender → Permitir um aplicativo
     → marque `atalaia`.
   - Para deixar pronto sem a pergunta, o técnico pode criar a regra antes, num terminal de
     administrador:
     `netsh advfirewall firewall add rule name="Atalaia" dir=in action=allow program="C:\caminho\atalaia.exe"`
3. Entre com a matrícula e a senha do SUAP. Sem internet, use **Entrar sem o SUAP** e digite o nome.
4. Escolha a turma (ou **Criar turma**, colando "matrícula nome" por linha) e clique em
   **Preparar avaliação**. Em **Laboratório**, confira o laboratório da avaliação. Depois, clique em
   **Abrir o painel**.
5. Gere o código de pareamento: **Configurações** (engrenagem) → **Conta e SUAP** → **Laboratório** →
   **Código de pareamento** → **Salvar**. Salve `atalaia-pareamento.txt` **no pendrive, na mesma pasta
   do `atalaia-instalador.exe`**. O código é a chave da sala: trate como senha.

## 2. Em cada computador do laboratório

Com uma conta de administrador (o técnico):

1. Conecte o pendrive com a pasta: `atalaia-instalador.exe`, `atalaia-agente.exe`,
   `atalaia-aluno.exe` e `atalaia-pareamento.txt`.
2. Abra o `atalaia-instalador.exe` (se o botão **Instalar** não aparecer, clique duas vezes no título
   da janela). Ele acha o arquivo de pareamento ao lado e mostra **Código
   conferido** (ou use **Abrir arquivo…**).
3. Escolha o **laboratório** e clique no **PC** na planta. Embaixo aparece "Instalar em LAB03-PC07".
4. Clique em **Instalar**. O Windows pergunta (UAC) se o `atalaia-agente.exe`, de "fornecedor
   desconhecido", pode fazer alterações: **Sim**.
5. Pronto: "Agente instalado em LAB03, PC 7". Com o painel aberto, a máquina aparece na planta do
   professor em poucos segundos, no lugar escolhido.

Repita em cada PC com o mesmo pendrive, trocando só o PC na planta. O instalador não faz outra
pergunta, e o agente acha o painel sozinho na rede (UDP 48555).

Se a rede do laboratório bloquear broadcast, instale pelo terminal de administrador informando o IP
do professor (o comando pronto, com o IP, está no próprio `atalaia-pareamento.txt`):

```
atalaia-agente.exe instalar --codigo ATL1-... --laboratorio LAB03 --pc 7 --painel 10.0.0.5:8443
```

## 3. O aluno

O aluno entra no Windows com a própria conta (usuário = matrícula). Nada do Atalaia aparece até o
professor clicar em **Iniciar avaliação**. Aí a janela do Atalaia abre sozinha:

1. "Você é Ana Beatriz Lima?" → **Sou eu** (ou **Não sou eu**, que avisa o professor).
2. O aviso do que é acompanhado → **Estou ciente**.
3. Fica só a pílula "Monitorado · POO · 00:02:19" no canto da tela.

No painel, a máquina passa a mostrar o nome do aluno, e a linha do tempo registra "Estudante
identificou-se" e "Estudante leu o aviso de monitoramento".

## Conferir e remover

| | |
|---|---|
| Situação do agente | `"C:\Program Files\Atalaia\atalaia-agente.exe" estado` |
| Programa | `C:\Program Files\Atalaia\` (agente, app do aluno, página de bloqueio) |
| Dados | `C:\ProgramData\Atalaia\agente\` (só SYSTEM e Administradores) |
| Serviços | `AtalaiaNucleo` e `AtalaiaVigia` (conta SYSTEM, início automático) |
| Remover | `"C:\Program Files\Atalaia\atalaia-agente.exe" desinstalar` (administrador) |
| Dados do painel | `%LOCALAPPDATA%\Atalaia\painel` (registro das avaliações, certificado, capturas) |

Nenhum driver, nenhuma regra de firewall, nenhuma mudança de DNS, `hosts` ou proxy nos PCs do
laboratório.

## Problemas encontrados no teste em Windows limpo (e já corrigidos)

| Sintoma | Causa | Correção |
|---|---|---|
| "VCRUNTIME140.dll não foi encontrado" ao abrir qualquer `.exe` | Faltava o Visual C++ Redistributable | `9a490dd`: runtime dentro do executável; o CI confere |
| Janela do painel e do instalador maior que a tela (1280x800); "Instalar" e Configurações fora da tela | Tamanho inicial de 1440x900 | **Ainda pendente.** `4e7577c` e `e7a47ba` tentaram abrir maximizado, mas no Windows não funcionou (o painel abre no tamanho antigo; o instalador abre "maximizado" pela metade). Por ora: Win+↑ no painel, clique duplo no título do instalador |
| Painel fechou sozinho depois que o pendrive foi para o laboratório | O `atalaia.exe` estava rodando do pendrive | Orientação: copiar para o computador (passo 1.1) |
| Ao iniciar a avaliação, 23 alertas críticos "Acessou serviço de IA … (pelo svchost.exe)" sem ninguém abrir navegador | O agente consulta os domínios da lista para saber os IPs, e o serviço de DNS do Windows aparecia como quem acessou | `e127e39` e `6b71bf5`: o agente ignora por 60 s os nomes que ele mesmo consultou, quando a consulta aparece como do serviço de DNS |

No teste, depois das correções, a avaliação começou com dois alertas, ambos verdadeiros: o pendrive
ainda estava espetado no PC do laboratório ("Armazenamento removível já conectado") e o PC era uma
máquina virtual. Tire o pendrive antes de começar.

## Problemas comuns

| Sintoma | O que verificar |
|---|---|
| Máquina não aparece no painel | Painel aberto? Firewall do Windows no PC do professor liberado (passo 1.2; Cancelar bloqueia)? Mesma rede? Tente `--painel IP:8443` |
| "Código inválido" no instalador | O `atalaia-pareamento.txt` é de outro painel, ou foi editado. Salve de novo |
| Janela do aluno não aparece | Ela só abre com a avaliação iniciada e com alguém logado no PC |
| Aparece e some | Dois PCs com o mesmo nome e a mesma imagem clonada: renomeie um deles |
