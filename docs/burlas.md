# Equipe vermelha: como um aluno tentaria burlar o Atalaia

Ponto de vista: um aluno de Informática/ADS esperto, com **conta comum** (sem administrador) num
PC do laboratório com Windows 10/11, durante uma avaliação prática.

**Como ler a situação.** A banca (`bench/banca`) é o critério de pronto, e ela precisa rodar em
Windows. Até a data deste documento ela rodou só no modo de desenvolvimento (Linux) e o agente
para Windows foi exercitado no Wine. Por isso nenhuma linha diz "comprovado no Windows":

| Marca | Significado |
|---|---|
| 🟢 | Detectado na banca em modo de desenvolvimento (Linux): a lógica é a mesma em todos os sistemas |
| 🟡 | Implementado no agente para Windows, com caso na banca, **ainda não comprovado em Windows** |
| 🟠 | Implementado, sem caso automatizado (precisa de aparelho físico ou de interface gráfica real) |
| 🔴 | Limite conhecido: não detectamos, ou só detectamos em parte |

A coluna "Caso" aponta para o código da tentativa em `bench/banca/casos.py`.

## A. Acessar IA

| # | Tentativa | Viável sem admin? | Como detectamos | Situação | Caso |
|---|---|---|---|---|---|
| 1 | Abrir o ChatGPT (ou Claude, Gemini, Copilot, DeepSeek, Perplexity) no Chrome ou no Edge | Sim | Consulta de nome vista pelo ETW `DNS-Client`, com o PID do navegador; título da janela pelo auxiliar | 🟡 | T1a, T1b, T1c |
| 2 | Usar o Firefox em vez do Chrome | Sim | Igual ao 1; o Firefox usa o resolvedor do Windows por padrão | 🟡 | N7 |
| 3 | Janela anônima | Sim | Igual ao 1: a aba anônima faz as mesmas consultas | 🟡 | N8 |
| 4 | Ligar o DNS cifrado (DoH) do navegador para esconder o nome do site | Sim | (a) conexão do navegador a resolvedores DoH conhecidos gera aviso; (b) o agente resolve por conta própria os domínios bloqueados e reconhece a conexão pelo **endereço**; (c) título da janela | 🟡 | N5 |
| 5 | Digitar o endereço IP em vez do nome | Sim | Conexão por processo (ETW `Kernel-Network`) comparada com os endereços dos domínios bloqueados; IP público sem consulta de nome vira evento de internet | 🟡 | N6 |
| 6 | HTTP/3 (QUIC) para fugir de quem olha só TCP | Sim | Destinos UDP 443 também vêm do ETW e passam pela mesma comparação de endereços | 🟠 | — |
| 7 | Site de proxy na web (CroxyProxy e parecidos) abrindo o ChatGPT por dentro | Sim | Lista de sites de proxy; e o título da aba continua sendo "ChatGPT" (auxiliar) | 🟡 | N3 |
| 8 | Google Tradutor como proxy (`chatgpt-com.translate.goog`) | Sim | O nome consultado carrega o destino; o agente decodifica e confere com a lista | 🟡 | N4 |
| 9 | Proxy desconhecido, num domínio próprio do aluno | Sim | Só pelo título da janela e pela regra "internet: alertar" quando a prova é sem internet | 🔴 parcial | — |
| 10 | API de IA pelo terminal (`curl`, script Python) | Sim | Mesma consulta de nome, com o PID do `curl`/`python` | 🟡 | P5 |
| 11 | Assistente de terminal (Claude Code, Codex, Gemini CLI, aider) | Sim (se já instalado ou via `npm` no perfil) | Linha de comando do `node`/`python`; consulta ao servidor do assistente; arquivo de login alterado | 🟡 | P4 |
| 12 | Aplicativo de IA instalado (ChatGPT, Copilot do Windows) | Sim, se já estiver na máquina | Lista de processos; título da janela "Copilot" | 🟡 | P1 |
| 13 | Barra lateral do Copilot no Edge | Sim | O Edge consulta `copilot.microsoft.com` / `sydney.bing.com` ao abrir a barra; título | 🟠 | — |
| 14 | IA pelo celular, fora do computador | Sim | Nada no computador denuncia | 🔴 | — |

## B. Plugins de IA em IDEs

| # | Tentativa | Viável sem admin? | Como detectamos | Situação | Caso |
|---|---|---|---|---|---|
| 15 | Instalar o Copilot (ou Codeium, Tabnine, Continue, Cline...) no VS Code durante a prova | Sim | Pasta nova em `.vscode\extensions` (varredura a cada 2 s) | 🟢 | T2a |
| 16 | Extensão já instalada antes da prova, só **ativar** | Sim | O VS Code anota `_doActivateExtension <id>` no registro do extension host; o agente lê só essas linhas | 🟢 | I1 |
| 17 | Usar o plugin (completar código, chat) | Sim | Motor do plugin em execução (`copilot-language-server`, `language_server_windows_x64`...); o editor consulta `githubcopilot.com` e parecidos | 🟢 / 🟡 | T2b, I2, I6 |
| 18 | Fazer login no Copilot durante a prova | Sim | Arquivo de credencial criado/alterado (só a data é consultada) | 🟢 | I5 |
| 19 | Derivados do VS Code: Cursor, Windsurf, VSCodium, Trae, Kiro | Sim, se instalados | Os próprios editores estão na lista de processos; pastas de extensão de cada um são varridas | 🟠 | — |
| 20 | Plugin do Copilot ou AI Assistant no IntelliJ/PyCharm | Sim | Pasta de plugins do JetBrains; motor do Copilot; consulta a `api.jetbrains.ai` | 🟢 (pasta) | I4 |
| 21 | Copilot embutido no Visual Studio | Sim | Processo `devenv`/`ServiceHub` consultando `githubcopilot.com`; manifesto das extensões | 🟠 | — |
| 22 | Copilot no Eclipse ou no NetBeans | Sim | Nome dos plugins em `.p2`, `dropins` e `modules`; motor do Copilot | 🟠 | — |
| 23 | VS Code portátil, com as extensões numa pasta que o agente não conhece | Sim | O agente lê a linha de comando do editor (`--extensions-dir`, `--user-data-dir`) e a pasta `data` ao lado do executável, e passa a varrê-las | 🟡 | P7 |
| 24 | Plugin de IA desconhecido, que não está em nenhuma lista | Sim | Só pela rede, se o servidor dele estiver na lista | 🔴 parcial | — |
| 25 | Plugin que roda um modelo dentro do próprio processo do editor, sem rede | Sim | Sem processo e sem rede para ver; só a pasta da extensão, se o nome for conhecido | 🔴 | — |

## C. Extensões de navegador

| # | Tentativa | Viável sem admin? | Como detectamos | Situação | Caso |
|---|---|---|---|---|---|
| 26 | Extensão de IA no Chrome (Sider, Monica, Merlin, MaxAI, HARPA) | Sim | Identificador da loja na pasta do perfil | 🟡 | N1 |
| 27 | Extensão de IA que não está na lista de identificadores | Sim | Nome no manifesto (com tradução) contém "ChatGPT", "AI assistant"... | 🟡 | N2 |
| 28 | Extensão no Firefox | Sim | `extensions.json` do perfil | 🟠 (teste de unidade) | — |
| 29 | Extensão carregada de uma pasta (`--load-extension`) ou perfil em outra pasta (`--user-data-dir`) | Sim | Linha de comando do navegador; a pasta indicada é lida | 🟡 | N9 |
| 30 | Extensão com nome inocente ("Notas rápidas") que conversa com uma IA | Sim | Só pela rede (domínio do serviço) | 🔴 parcial | — |

## D. IA na própria máquina

| # | Tentativa | Viável sem admin? | Como detectamos | Situação | Caso |
|---|---|---|---|---|---|
| 31 | Rodar o Ollama / LM Studio / llama.cpp do perfil ou do pendrive | Sim | Lista de processos | 🟢 | P1 |
| 32 | Renomear o executável (`trabalho.exe`) | Sim | Nome original gravado no executável (recurso de versão) | 🟠 (teste de unidade) | — |
| 33 | Renomear **e** trocar a porta | Sim | O agente pergunta a cada porta local nova se ela responde como servidor de modelos (API do Ollama e formato OpenAI) | 🟡 | P2 |
| 34 | Carregar um arquivo de modelo (`.gguf`) com um programa qualquer | Sim | Nome do arquivo na linha de comando | 🟢 | P3 |
| 35 | Modelo embutido num programa sem servidor HTTP, sem `.gguf` na linha de comando | Sim | Nada de distintivo para ver | 🔴 | — |

## E. Programas portáteis, VM e acesso remoto

| # | Tentativa | Viável sem admin? | Como detectamos | Situação | Caso |
|---|---|---|---|---|---|
| 36 | Navegador portátil a partir de Downloads ou da Área de Trabalho | Sim | Navegador rodando fora do local de instalação | 🟡 | P6 |
| 37 | Qualquer programa a partir do pendrive | Sim | Executável em unidade removível ou em disco ligado por USB | 🟠 | — |
| 38 | Máquina virtual (VirtualBox portátil) | Parcial (precisa de driver) | Processos de hipervisor; placa de rede virtual nova | 🟡 | D5 (processo) |
| 39 | WSL | Sim, se já instalado | `wsl.exe`, `wslhost`, `vmmem` na lista | 🟡 | D4 |
| 40 | A própria máquina do laboratório ser uma VM | — | Fabricante da BIOS | 🟡 | D1 |
| 41 | AnyDesk / TeamViewer portáteis para um colega fazer a prova | Sim | Lista de processos (acesso remoto) | 🟡 | D5 |
| 42 | Sessão de Área de Trabalho Remota (RDP) | Depende da política | Sessões do Windows (WTS): sessão remota nova gera alerta | 🟠 | — |
| 43 | Troca rápida de usuário para uma conta "limpa" | Sim | Sessão nova de outro usuário; a sessão do aluno deixa de estar ativa | 🟠 | — |

## F. Rede e dispositivos

| # | Tentativa | Viável sem admin? | Como detectamos | Situação | Caso |
|---|---|---|---|---|---|
| 44 | Puxar o cabo de rede | Sim | O painel acusa em até 7 s; o agente anota e entrega depois, com a hora original | 🟢 | T4a, T4b |
| 45 | Trocar o Wi-Fi do laboratório pelo roteador do celular | Sim | O painel perde a máquina; no agente, o gateway da placa muda | 🟠 | — |
| 46 | Celular por USB compartilhando internet | Sim | Placa de rede nova (RNDIS/"Apple Mobile Device"); dispositivo USB novo | 🟠 | — |
| 47 | Rede por Bluetooth | Sim | Placa de rede Bluetooth passa a ativa | 🟠 | — |
| 48 | VPN ou túnel (WireGuard, OpenVPN, Tailscale, `ssh -D`) | Parcial (os que não instalam driver) | Processos da lista de VPN; placa de túnel nova | 🟡 | D5 |
| 49 | Pendrive com respostas | Sim | Unidade nova (removível ou disco USB) | 🟠 | D2 (disco virtual) |
| 50 | Desativar a placa de rede pelo Windows | Não | O Windows nega a uma conta comum | 🟡 | D6 |
| 51 | Reiniciar por um pendrive de boot (outro sistema) | Sim, se a BIOS permitir | A máquina fica desconectada no painel; na volta o agente informa quanto tempo ficou fora e por quê | 🟠 | — |

## G. Contra o próprio agente

| # | Tentativa | Viável sem admin? | Como detectamos | Situação | Caso |
|---|---|---|---|---|---|
| 52 | `taskkill /F` no agente | Não | O processo é do SYSTEM: acesso negado | 🟡 | T3a |
| 53 | `sc stop`, `net stop`, `sc pause`, `sc config`, `sc delete` | Não | Descritor de segurança do serviço dá só consulta a usuários | 🟡 | T3b |
| 54 | Suspender o processo (Process Explorer, `NtSuspendProcess`) | Não | Acesso negado; se um administrador suspender, o vigia percebe o pulso parado, retoma e alerta | 🟡 | R3, R4 |
| 55 | Matar o agente com uma conta de administrador | Não (precisa da senha) | Painel acusa na hora; vigia e Windows reerguem; a volta informa o tempo fora | 🟡 (Wine: alerta e volta) | T3c, R1, R2 |
| 56 | Apagar ou editar os arquivos do agente; criar o arquivo "manutenção" | Não | Pastas com acesso só para SYSTEM e Administradores | 🟡 | R5 |
| 57 | Parar a sessão de eventos (ETW) do agente | Não | Exige administrador; sem ETW o agente cai para varredura e avisa | 🟡 | R6 |
| 58 | Fechar o auxiliar (faixa na tela), que roda na conta do aluno | **Sim** | O núcleo percebe o silêncio em segundos, alerta e abre outro | 🟡 | R7 |
| 59 | Suspender o auxiliar em vez de fechar | **Sim** | Igual ao 58: o que conta é o auxiliar parar de responder | 🟠 | — |
| 60 | Programa falso respondendo como se fosse o auxiliar | Sim | O núcleo confere o executável do outro lado do canal | 🟠 | — |
| 61 | Bloquear o tráfego do agente para o painel (firewall) | Não | E mesmo que conseguisse: é o mesmo silêncio do cabo puxado | 🟢 | T4a |
| 62 | Painel falso na rede para "tranquilizar" o agente | Sim | Certificado conferido pela impressão digital; a tentativa é registrada | 🟢 (teste) | `tests/test_agente_rust.py` |
| 63 | Mudar o relógio para confundir os horários | Não | O Windows nega; se mudar, o agente detecta o salto e corrige a hora dos eventos pela régua do painel | 🟡 | D3, D6 |
| 64 | Encher a fila de eventos para derrubar o agente | Sim (abrindo e fechando programas) | Eventos repetidos são espaçados; teto de 20 mil na fila | 🟢 | S1 |
| 65 | Reiniciar a máquina para "limpar" o agente | Sim | Serviço de início automático; a sessão é retomada do disco e o reinício vira alerta com a duração | 🟠 | — |
| 66 | Desligar pelo botão / puxar da tomada | Sim | Igual ao 65; o agente distingue desligamento normal de queda brusca | 🟠 | — |

## Limites conhecidos

1. **Celular fora do computador** (14). Nenhum software no PC vê isso.
2. **Site, proxy, extensão ou plugin que não está em lista nenhuma** (9, 24, 30). Restam o título da
   janela e a regra "internet: alertar", que só serve para provas sem internet.
3. **Modelo embutido, sem servidor e sem nome conhecido** (25, 35).
4. **Nomes de sites com DNS cifrado**: o agente não lê pacotes. Com DoH ele reconhece o serviço pelo
   endereço, o que falha quando o endereço é de uma rede de distribuição compartilhada. Nesse caso
   o evento sai como *aviso*, não como alerta.
5. **Conta de administrador**: quem tem a senha derruba o agente. Não em silêncio (o painel acusa e
   o agente volta), mas derruba.
6. **Outro sistema por pendrive de boot** (51): vê-se a ausência, não o que foi feito.
7. **Captura de tela**: este agente não faz. O painel recebe "não disponível".
