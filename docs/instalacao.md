# Instalação do Atalaia nos computadores do IFRN

Há dois programas: o **painel** (um, no computador do professor) e o **agente** (um em cada
computador do laboratório). Os pacotes prontos estão na página de *Releases* do repositório:

- `atalaia-windows-amd64.zip` — `atalaia-painel.exe`, `atalaia-agente.exe` e os scripts `.ps1`
- `atalaia-linux-x86_64.tar.gz` — `atalaia-painel`, `atalaia-agente` e os scripts `.sh`

Não é preciso instalar Python nem ter internet em nenhuma das máquinas.

## Antes de começar

| Item | Requisito |
|---|---|
| Sistemas | Windows 10/11 (64 bits) ou Linux com systemd (testado em Ubuntu 22.04/24.04) |
| Rede | Professor e estudantes na mesma rede local |
| Portas no computador do professor | 8443/TCP (agentes) e 48555/UDP (descoberta) — o instalador do painel abre no firewall |
| Portas nos computadores dos estudantes | nenhuma de entrada |
| Permissão | Administrador (Windows) ou root (Linux) para instalar; o uso do painel é com conta comum |
| Contas dos estudantes | Conta comum, sem privilégio de administrador |

## 1. Painel, no computador do professor

**Windows** — PowerShell como administrador, na pasta do pacote:

```powershell
Set-ExecutionPolicy -Scope Process Bypass      # libera scripts só nesta janela
.\instalar-painel.ps1
```

**Linux**:

```sh
sudo ./instalar-painel.sh
```

Abra **Atalaia - Painel do Professor**. O navegador abre em `http://127.0.0.1:8080`
(a interface só responde no próprio computador). Clique em **Instalar agentes** e copie o
**código de pareamento** (`ATL1-...`). Ele é a chave da sala: trate como senha.

> O código também pode ser obtido sem abrir a interface: `atalaia-painel --codigo`.

## 2. Agente, em cada computador do laboratório

**Windows** — PowerShell como administrador:

```powershell
Set-ExecutionPolicy -Scope Process Bypass
.\instalar-agente.ps1 -Codigo "ATL1-..."
```

**Linux**:

```sh
sudo ./instalar-agente.sh --codigo "ATL1-..."
```

O agente procura o painel sozinho na rede local. Se a rede do laboratório bloquear broadcast,
informe o IP do computador do professor (ele aparece na janela **Instalar agentes**):

```powershell
.\instalar-agente.ps1 -Codigo "ATL1-..." -Painel 10.0.0.5
```
```sh
sudo ./instalar-agente.sh --codigo "ATL1-..." --painel 10.0.0.5
```

Ao final o instalador mostra a situação do agente. Com o painel aberto, a máquina aparece na
sala em poucos segundos.

**Laboratórios com imagem clonada**: instale o agente na imagem-mestre normalmente. Cada clone
é identificado pela instalação **mais o nome do computador**, então máquinas com nomes diferentes
aparecem separadas no painel.

**Instalação em lote**: os scripts não fazem perguntas; podem ser disparados por GPO, PDQ,
Ansible ou um laço de `ssh`/`Invoke-Command`.

### O que o instalador do agente cria

| Windows | Linux |
|---|---|
| `C:\Program Files\Atalaia\atalaia-agente.exe` | `/opt/atalaia/atalaia-agente` |
| `C:\ProgramData\Atalaia\agente\` (só SYSTEM e Administradores) | `/var/lib/atalaia-agente/` (só root) |
| Tarefas agendadas `Atalaia Nucleo` e `Atalaia Vigia` (conta SYSTEM, ao ligar) | Serviços `atalaia-agente` e `atalaia-vigia` (systemd) |
| Tarefa agendada `Atalaia Auxiliar` (na sessão do usuário, ao entrar) | `/etc/xdg/autostart/atalaia-auxiliar.desktop` |

Nada além disso: nenhum driver, nenhuma chave de registro, nenhuma regra de firewall, nenhuma
alteração de DNS ou proxy nas máquinas dos estudantes.

## 3. Conferir

No computador do estudante:

```
atalaia-agente estado
```

Mostra se núcleo e vigia estão vivos, se há avaliação em andamento e quantas ocorrências
aguardam entrega. No painel, a máquina deve aparecer como **Normal**.

Teste rápido: inicie uma avaliação de teste no painel, abra um navegador numa máquina de
estudante e veja o alerta chegar.

## 4. Remover

**Agente** (remove programa, serviços/tarefas e dados; não deixa resíduos):

```powershell
.\desinstalar-agente.ps1
```
```sh
sudo ./desinstalar-agente.sh
```

**Painel** (os registros das avaliações são mantidos, a menos que se peça para apagar):

```powershell
.\desinstalar-painel.ps1 [-ApagarDados]
```
```sh
sudo ./desinstalar-painel.sh [--apagar-dados]
```

## Onde ficam os dados do painel

| Sistema | Pasta |
|---|---|
| Windows | `%LOCALAPPDATA%\Atalaia\painel` |
| Linux | `~/.local/share/atalaia-painel` |

Contém `atalaia.db` (registro das avaliações), o certificado do painel e as capturas de tela.
Para levar o painel a outro computador sem refazer o pareamento dos agentes, copie essa pasta.
Para invalidar um código de pareamento que vazou, apague a pasta (ou só o certificado e o banco)
e reinstale os agentes com o novo código.

## Problemas comuns

| Sintoma | O que verificar |
|---|---|
| Máquina não aparece no painel | Painel aberto? Mesma rede? Firewall do professor liberando 8443/TCP e 48555/UDP? Tente instalar com `-Painel IP` |
| Aparece e some | Dois computadores com o mesmo nome e a mesma imagem clonada: renomeie um deles |
| "Leitura de nomes de sites indisponível" no histórico | O agente não está rodando como serviço do sistema (root/SYSTEM); a tabela de conexões continua valendo |
| Captura de tela indisponível | Ninguém logado na máquina, ou o auxiliar ainda não iniciou (vale a partir do próximo login) |
| Aviso de monitoramento não aparece (Linux) | Falta o pacote `python3-tk` na geração do executável, ou sessão sem ambiente gráfico; a identificação pode ser feita pelo professor no painel |
| Porta 8080 ocupada no professor | `atalaia-painel --porta 8090` |

## Gerar os executáveis a partir do código-fonte

```sh
pip install -e ".[dev]"
python empacotamento/construir.py --pacote
```

Gera, em `dist/`, o pacote do sistema em que o comando rodou (rode no Windows para os `.exe`).
A integração contínua faz isso para Windows e Linux a cada versão marcada (`git tag v1.0.0`).
