# Teste no laboratório

Roteiro para testar o Atalaia em computadores de verdade, com o professor presente, e guardar o
que precisamos saber para a adoção. Tudo foi ensaiado antes em máquinas virtuais com Windows 10
(um computador de professor e dois de aluno, na mesma rede).

## Antes de ir

- **Autorização:** o teste e a coleta são combinados com o professor e a coordenação do
  laboratório. A coleta não lê arquivos pessoais, histórico de navegação, senhas nem a tela; o que
  ela lê está no começo do `coletar-dados.ps1` e do `retratar-windows.ps1`. Nomes completos de
  pessoas só entram contados e mascarados ("Fu*** de T**").
- **Pendrive** com a pasta do pacote (o artefato `atalaia-windows-*` do CI, ou `cargo build` para
  `x86_64-pc-windows-gnu`), mais os scripts de `instalacao/windows`:

  | Arquivo | Para quê |
  |---|---|
  | `atalaia.exe` | painel do professor |
  | `atalaia-agente.exe`, `atalaia-aluno.exe`, `bloqueado.html` | agente e app do aluno (vão juntos) |
  | `atalaia-instalador.exe` | instalação com a planta, na tela (opcional) |
  | `preparar-professor.ps1` | painel, atalho e firewall no computador do professor |
  | `instalar-agente.ps1`, `desinstalar-agente.ps1` | agente nos computadores dos alunos |
  | `coletar-dados.ps1`, `retratar-windows.ps1`, `resumir-coleta.ps1` | coleta para a adoção (os dois primeiros vão juntos; o segundo é chamado pelo primeiro) e a planilha final |

- **Senha de administrador** dos computadores (instalar o agente e liberar o firewall pedem).
- Saber **em qual laboratório** (LAB01 a LAB04 ou REDES) e o **número de cada PC** na planta.

## 1. Coleta antes de instalar (todos os computadores)

Em cada computador, num PowerShell de administrador, na pasta do pendrive:

```powershell
powershell -ExecutionPolicy Bypass -File .\coletar-dados.ps1
```

Grava `coleta\<COMPUTADOR>-<data>.json` e `.txt`, mais o `gpresult` cru
(`-gpresult-computador.txt`, `-gpresult-usuario.txt` e, se o aluno estiver logado em outra conta,
`-gpresult-aluno.txt`). Leva menos de um minuto. Vale fazer **antes** de instalar, para
registrar o estado original da máquina.

As configurações de cada conta (Visão de Tarefas, teclas do Windows, Gerenciador de Tarefas,
navegador padrão) só são lidas de contas com sessão aberta. Por isso, rode **com o aluno logado**:
na sessão da conta de aluno, abra o PowerShell "como administrador" com a senha do técnico. A
coleta avalia a sessão aberta que não é de administrador (`conta_avaliada`). Sem administrador
ela também roda, mas lê só a conta atual e deixa vazio o que pede permissão.

## 2. Computador do professor

1. PowerShell de administrador, na pasta do pendrive:
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\preparar-professor.ps1
   ```
   Anote o **IP** que ele mostra.
2. **Na conta do professor** (a que vai abrir o painel, não a do administrador), num PowerShell
   comum:
   ```powershell
   & "C:\Program Files\Atalaia\atalaia.exe" --pareamento "$env:USERPROFILE\Desktop\atalaia-pareamento.txt" --laboratorio LAB03
   ```
   Troque `LAB03` pelo laboratório. Copie o `atalaia-pareamento.txt` para o pendrive.
   O código fica na pasta da conta que abriu o painel: gerado em outra conta, os agentes não
   reconhecem o painel.
3. Abra **Atalaia - Painel do Professor** na área de trabalho, entre (SUAP simulado: qualquer
   matrícula só com números e uma senha de 4+ caracteres) e escolha a turma.

## 3. Computadores dos alunos

PowerShell de administrador, na pasta do pendrive (com o `atalaia-pareamento.txt`):

```powershell
powershell -ExecutionPolicy Bypass -File .\instalar-agente.ps1 -Pc 12
```

`-Pc` é o número do computador na planta. Se a máquina não aparecer no painel em 15 segundos,
reinstale informando o IP do professor: `-Painel 10.x.x.x` (a rede pode bloquear a descoberta).

## 4. Roteiro do teste

Anote o resultado e a hora de cada item. Marque o que falhar e tire uma foto da tela.
Encerrar pede dois cliques seguidos: o primeiro arma ("Confirmar encerramento") e se desfaz
sozinho depois de alguns segundos.

| # | Ação | Esperado |
|---|---|---|
| 1 | Painel aberto na turma, antes de iniciar | cada PC instalado aparece no seu lugar da planta |
| 2 | Iniciar avaliação | o app do aluno abre em cada PC |
| 3 | Aluno com conta = matrícula | "Você é Fulano?" com o nome da turma |
| 4 | Aluno com conta genérica do laboratório | o app pede a matrícula; Enter mostra "Você é Fulano?" |
| 5 | "Sou eu" e "Estou ciente" | pílula "Monitorado" no topo; nome do aluno no cartão do painel |
| 6 | Aluno abre chatgpt.com no navegador | alerta crítico no painel; a aba fecha e abre a página "bloqueado pelo Atalaia" |
| 7 | Aluno abre um programa da lista (ex.: um assistente de IA) | alerta no painel |
| 8 | Aluno clica em "Chamar professor" | chamado no painel; "Atender" avisa o aluno |
| 9 | Professor manda mensagem | a mensagem aparece na pílula |
| 10 | Detalhes do aluno → processos, abas e "Capturar tela" | lista e imagem chegam |
| 11 | Pausar e retomar | telas cobertas com "Avaliação pausada" e liberadas |
| 12 | Aluno tenta fechar o app ou o agente (Gerenciador de Tarefas) | não consegue ou o painel acusa |
| 13 | Cabo de rede de um aluno desconectado por 30 s | "sem conexão" no painel; volta sozinho |
| 14 | Aluno clica em "Terminei" | sai do monitoramento no painel |
| 15 | Fechar o painel no meio e abrir de novo na mesma turma | volta direto à avaliação em andamento, com os alunos e o que já aconteceu |
| 16 | Encerrar avaliação | resumo; relatório exporta e "Conferir registro" diz íntegro |

## 5. Ao terminar

1. No computador do professor, **na conta do professor**:
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\coletar-dados.ps1 -Professor
   ```
   Copia os registros do painel para o pendrive. O banco guarda o token do pareamento: trate a
   pasta `coleta` como a senha do laboratório.
2. Em um computador de aluno, rode a coleta de novo com `-Painel <IP do professor>` para registrar
   o estado do agente e o alcance até o painel.
3. Desinstale os agentes (`desinstalar-agente.ps1`) se o laboratório não for ficar com eles.
4. Junte tudo numa planilha:
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\resumir-coleta.ps1
   ```
   Abre-se `coleta\resumo.csv` no Excel ou no Calc.

## O que procurar na coleta

| Campo | Por que importa |
|---|---|
| `usuario_e_matricula` | conta = matrícula identifica sozinho; conta genérica faz o aluno digitar |
| `usuario_admin` | aluno administrador pode desligar o agente: as contas de aluno precisam ser comuns |
| `congelamento` | Deep Freeze e similares apagam o agente a cada reinício: instalar na imagem "descongelada" |
| `painel_8443`, `perfil_rede` | rede que bloqueia a porta ou o broadcast pede `-Painel` |
| `proxy` | proxy no navegador muda o que o agente vê da rede |
| `video`, `telas` | o painel e o app desenham sem placa de vídeo dedicada; telas de 1024×768 abrem o painel maximizado |
| `antivirus`, `applocker` | podem barrar programas não assinados (o agente e o app) |
| `chrome`, `edge`, `firefox` | fechar abas foi testado com o Edge; os outros precisam ser conferidos |
| `conta_avaliada` | conta cujas configurações foram lidas; se for a do técnico, o aluno não estava logado e as colunas por conta não valem para ele |
| `gpu`, `opengl`, `opengl_icd`, `direct3d11` | o painel e o app desenham com OpenGL (femtovg); "só software (GDI Generic 1.1)" ou nenhum ICD significa driver genérico, sem o OpenGL 2.0+ de que o femtovg precisa: a interface pode não abrir ou depender do desenho por software |
| `monitores` | resolução, frequência e escala de cada tela; escala acima de 100% muda o tamanho da pílula e das coberturas |
| `visao_de_tarefas`, `areas_de_trabalho` | Win+Tab e Win+Ctrl+D abrem outra área de trabalho, onde a pílula e as coberturas não aparecem; se ficam liberados, o agente precisa vigiar as áreas virtuais |
| `teclas_windows` | NoWinKeys desliga os atalhos do Windows (Win+Tab inclusive), mas não o botão da Visão de Tarefas nem os gestos do touchpad |
| `gerenciador_tarefas`, `cmd`, `powershell_modo` | se o laboratório já bloqueia o Gerenciador de Tarefas e o CMD, fechar o agente fica mais difícil; o modo de linguagem restrito do PowerShell indica AppLocker ou WDAC para scripts |
| `applocker_regras`, `wdac`, `srp` | regras de execução podem barrar o agente e o app (não assinados) e, do outro lado, já impedir o aluno de abrir programas trazidos no pendrive |
| `uac` | "nunca notificar" ou UAC desligado deixa programas subirem a administrador sem aviso |
| `congelamento_quais` | qual congelador (Deep Freeze, Reboot Restore, UWF...) e se está congelado: o agente tem de ir para a imagem descongelada ou para a área excluída |
| `shell` | Explorer trocado, quiosque ou Shell Launcher mudam onde a pílula aparece e o que o aluno consegue abrir |
| `navegadores`, `navegador_padrao` | cada navegador instalado é um caminho para sites de IA; os que não são o Edge precisam ser testados |
| `modo_anonimo` | janela anônima ou InPrivate liberada esconde abas e extensões; a política do navegador pode desligá-la |
| `alunos_admin`, `administradores` | conta de aluno administradora (ou grupo amplo como INTERATIVO no Administradores) consegue parar os serviços do Atalaia |
| `nomes_completos` | se o nome completo da conta guarda o nome do aluno, a identificação pode usá-lo em vez da matrícula digitada |
| `acesso_remoto`, `rdp` | Veyon, NetSupport e similares já vigiam a tela e podem disputar com o Atalaia; TeamViewer, AnyDesk e RDP ligados deixam outra pessoa resolver a prova de fora |
| `virtualizacao` | Hyper-V, WSL ou Sandbox ligados permitem rodar outro sistema dentro do PC, fora da vista do agente |
| `ferramentas_ia` | extensões e programas de IA (Copilot, Codeium, Ollama...) que o agente precisa listar como proibidos nos editores |
| `usb`, `wifi` | pendrive liberado e Wi-Fi ligado são saídas para outra rede ou para arquivos de fora |
| `energia`, `hora` | suspensão no meio da prova derruba a conexão; relógio sem sincronismo desalinha os horários do registro |
| `erros` | seções que falharam naquela máquina (o resto da coleta continua valendo) |

O `.json` traz o detalhe de tudo isso em `windows` (políticas cruas por conta, serviços e tarefas que
não são da Microsoft, extensões por perfil de navegador, sub-rede e broadcast, firewall, filtros
de arquivo do congelamento). O `.txt` mostra os destaques numa tela.
