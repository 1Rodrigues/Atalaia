# Teste no laboratório

Roteiro para testar o Atalaia em computadores de verdade, com o professor presente, e guardar o
que precisamos saber para a adoção. Tudo foi ensaiado antes em máquinas virtuais com Windows 10
(um computador de professor e dois de aluno, na mesma rede).

## Antes de ir

- **Autorização:** o teste e a coleta são combinados com o professor e a coordenação do
  laboratório. A coleta não lê arquivos pessoais, histórico de navegação, senhas nem a tela; o que
  ela lê está no começo do `coletar-dados.ps1`.
- **Pendrive** com a pasta do pacote (o artefato `atalaia-windows-*` do CI, ou `cargo build` para
  `x86_64-pc-windows-gnu`), mais os scripts de `instalacao/windows`:

  | Arquivo | Para quê |
  |---|---|
  | `atalaia.exe` | painel do professor |
  | `atalaia-agente.exe`, `atalaia-aluno.exe`, `bloqueado.html` | agente e app do aluno (vão juntos) |
  | `atalaia-instalador.exe` | instalação com a planta, na tela (opcional) |
  | `preparar-professor.ps1` | painel, atalho e firewall no computador do professor |
  | `instalar-agente.ps1`, `desinstalar-agente.ps1` | agente nos computadores dos alunos |
  | `coletar-dados.ps1`, `resumir-coleta.ps1` | coleta para a adoção e a planilha final |

- **Senha de administrador** dos computadores (instalar o agente e liberar o firewall pedem).
- Saber **em qual laboratório** (LAB01 a LAB04 ou REDES) e o **número de cada PC** na planta.

## 1. Coleta antes de instalar (todos os computadores)

Em cada computador, num PowerShell de administrador, na pasta do pendrive:

```powershell
powershell -ExecutionPolicy Bypass -File .\coletar-dados.ps1
```

Grava `coleta\<COMPUTADOR>-<data>.json` e `.txt`. Leva uns 20 segundos. Vale fazer **antes** de
instalar, para registrar o estado original da máquina.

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
