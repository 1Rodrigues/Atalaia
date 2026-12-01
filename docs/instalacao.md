# Instalação do Atalaia

Guia para **Windows 10/11 e Ubuntu 22.04+ de 64 bits**, mesa e alunos na mesma rede local. Consulte a [versão disponível](../README.md#código-e-versões) antes de baixar. No Windows, o mesmo Setup instala os dois papéis. Para os pacotes `.deb`, consulte [Ubuntu](#ubuntu).

## Preparação

- Usar equipamento próprio ou laboratório autorizado; informar os estudantes antes da avaliação.
- Ter administrador para instalar e conta comum para o aluno usar o computador.
- Levar o Setup normal em um pendrive; guardar as chaves do laboratório com acesso restrito.
- Conferir origem, hash e assinatura do arquivo entregue. O aviso do Windows depende do arquivo e das políticas locais; seguir o procedimento autorizado pela TI.
- Se houver congelamento de imagem, incluir a instalação na imagem persistente. Instalar/atualizar fora da avaliação.

## 1. Mesa do professor

1. Execute o Setup do pendrive e autorize a elevação do Windows.
2. Escolha **PC da mesa do professor do laboratório**.
3. Selecione o laboratório, por exemplo `LAB03`, e instale.
4. Confira a chave `atalaia-chave-LAB03.atalaia` gravada ao lado do Setup e clique em **Concluir**.
5. Entre no Windows com a matrícula do professor (**7 dígitos**) e abra **Atalaia** pelo atalho. O Setup configura o firewall da mesa para **8443/TCP** e **48555/UDP**. A conta do técnico pode preparar a mesa como administrador; o uso do painel, inclusive sem SUAP, exige o login Windows por matrícula de professor.

A central guarda a identidade do laboratório em `%ProgramData%\Atalaia\painel`. Uma mesa representa um laboratório; os alunos devem usar a chave correspondente. A pasta contém registros e segredos: conferir as permissões de acesso, pois o Setup atual usa `users-modify` (ver [privacidade](../README.md#privacidade)).

## 2. Cada PC de aluno

1. Mantenha Setup e chave na mesma pasta do pendrive.
2. Execute o Setup como administrador e escolha **Computador de aluno**.
3. Na planta, selecione laboratório e cadeira, depois **Instalar** e **Concluir**.
4. Abra o painel na mesa e confira o PC no lugar escolhido.
5. Retire o pendrive depois de concluir e entre no Windows com conta comum.

O agente usa os serviços `AtalaiaNucleo` e `AtalaiaVigia`. O app do aluno abre quando a avaliação começa. Se o login do Windows for matrícula, pode ser sugerido; em conta genérica, o aluno informa a matrícula no app. Executar o app sozinho não substitui a instalação do agente.

## 3. Avaliação e conferência

Siga o [passo a passo do README](../README.md#instalação-e-uso): entrada manual ou SUAP, turma, regras, início, identificação e ciência. Execute as [três detecções](../README.md#reproduzir-três-detecções), encerre e [exporte o relatório](../README.md#encerrar-e-exportar).

## Ubuntu


Para laboratórios com Ubuntu 22.04 ou mais novo (64 bits), há dois pacotes `.deb` na release:

| Pacote | Computador | O que traz |
|---|---|---|
| `atalaia-agente_0.5.1_amd64.deb` | Aluno | Agente, app do aluno e o "Instalador do Atalaia" |
| `atalaia-painel_0.5.1_amd64.deb` | Mesa do professor | O painel (o mesmo do Windows), com a central que recebe os agentes |

A ideia é a mesma do Windows: a mesa do professor cria a chave do laboratório
(`atalaia-chave-LAB03.atalaia`), e cada computador de aluno é ligado a uma sala e a uma cadeira.
Mesa e alunos podem até ser de sistemas diferentes: o protocolo é o mesmo.

### Mesa do professor

```
sudo apt install ./atalaia-painel_0.5.1_amd64.deb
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

1. `sudo apt install ./atalaia-agente_0.5.1_amd64.deb` (ou dois cliques no arquivo).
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

Os alunos entram com uma conta comum e informam a matrícula no app. No ensaio Ubuntu 24.04, uma conta de nome apenas numérico não abriu sessão gráfica, então foi usada a conta `aluno`. As contas dos alunos **não** podem ter `sudo`: com ele, a
conta pode parar os serviços (o painel registra a parada).

Conferir: `atalaia-agente estado` e `journalctl -u atalaia-agente`.

## Atualização e remoção

Para atualizar, encerre a avaliação e execute o novo Setup em cada máquina. Confira novamente chave, laboratório, cadeira e comunicação.

Para remover, use **Configurações do Windows → Aplicativos → Atalaia → Desinstalar**, como administrador. No aluno, conferir remoção dos serviços/arquivos e restauração das políticas de navegador. Se a restauração falhar, o desinstalador interrompe a preparação da remoção e preserva os arquivos de recuperação. Como administrador, execute `atalaia-agente.exe preparar-desinstalacao` para consultar o erro; corrija a causa e tente novamente.

Na mesa, o desinstalador preserva `%ProgramData%\Atalaia\painel` para manter identidade/histórico. A edição de depuração também preserva registros de diagnóstico. A destinação desses dados deve ser definida pelo responsável; desinstalar não significa apagar todo o histórico da mesa.

## Problemas comuns

| Problema | Conferir |
|---|---|
| PC não aparece | Painel aberto na mesa, laboratório/chave corretos, IP/máscara/sub-rede e comunicação em 8443/TCP e 48555/UDP. |
| Chave não encontrada | Arquivo `atalaia-chave-<LAB>.atalaia` na mesma pasta do Setup; usar a opção de procurar arquivo quando oferecida. |
| Aluno não abre | Avaliação iniciada, usuário logado, serviços ativos e app instalado ao lado do agente. |
| Matrícula já em uso ou retorno bloqueado | Conferir o outro PC e a participação; professor autoriza a volta quando cabível. Entrega é final para a participação. |
| Acesso restrito ao abrir o painel no Windows | Entrar no Windows com a matrícula de professor de 7 dígitos. A checagem usa a conta do sistema; mudar `USERNAME` ou digitar outro nome no app não libera acesso. |
| SUAP indisponível | **Entrar sem o SUAP** e criar turma à mão. |
| Instalador bloqueado | Conferir origem/assinatura e procedimento com a TI; não desabilitar proteções indiscriminadamente. |

Arquivos do programa: `%ProgramFiles%\Atalaia`. Dados do agente: `%ProgramData%\Atalaia\agente`. Para diagnóstico, o executável oferece `atalaia-agente.exe estado`. O pacote de depuração é destinado à investigação técnica, não ao uso normal da avaliação.
