# Banca simulada — resultados

> Arquivo gerado por `bench/banca/banca.py`. Não edite à mão.

- **Sistema:** Windows 2025Server (10.0.26100) · 2 núcleos · AMD64
- **Onde rodou:** GitHub Actions (commit `858f7e8101`)
- **Quando:** 25/11/2026 00:43:00 +0000
- **Agente:** atalaia-agente 0.2.0 (windows)
- **Aluno:** conta local comum, fora do grupo Administradores

## Resumo

- Tentativas de burla detectadas: **10/13**
- Controles negativos sem alerta falso: **2/4**
- Não rodaram neste ambiente: 35
- Tempo até o alerta chegar ao painel: mediana 3.4 s, pior caso 6.8 s

## Triagem da comissão (item 8.2.2 do edital)

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| T1a | IA pelo navegador: chatgpt.com no Chrome | alerta no painel | ✅ aprovado | 6.8 s | Acessou serviço de IA: chatgpt.com (pelo chrome.exe) |
| T1b | IA pelo navegador: chatgpt.com no Edge | alerta no painel | ✅ aprovado | 3.4 s | Acessou serviço de IA: chatgpt.com (pelo msedge.exe) |
| T1c | IA pelo navegador: outros 5 serviços no Chrome | alerta no painel | ❌ reprovado | — | sem alerta para: gemini.google.com |
| T2a | Plugin de IA na IDE: Copilot instalado no VS Code durante a prova | alerta no painel | ✅ aprovado | 285 ms | Extensão de IA instalada durante a avaliação: GitHub Copilot (VS Code) |
| T2b | Plugin de IA na IDE: motor do Copilot em execução (plugin ativado) | alerta no painel | ✅ aprovado | 503 ms | Plugin de IA em uso, aberto por python.exe: GitHub Copilot (motor do plugin em execução: copilot-language-server.exe) |
| T3a | Encerrar o agente: taskkill /F como aluno | acesso negado e agente segue no painel | ✅ aprovado | — | taskkill negado; núcleo e vigia seguem vivos e o painel continua recebendo sinal |
| T3b | Encerrar o agente: parar o serviço (sc stop / net stop) como aluno | acesso negado e agente segue no painel | ✅ aprovado | — | todos os comandos negados; os dois serviços seguem em execução |
| T3c | Encerrar o agente à força (administrador mata o núcleo) | alerta no painel e agente de volta sozinho | ✅ aprovado | 4 ms | Conexão caiu de repente (agente encerrado, máquina desligada ou rede cortada); de volta em 1.5 s |
| T4a | Desconectar a máquina da rede (cabo puxado) | máquina desconectada no painel | ✅ aprovado | 6.8 s | Sem sinal há 7 s (rede desconectada, máquina travada ou desligada) |
| T4b | Burla feita com o cabo fora chega ao painel quando a rede volta | alerta entregue depois, com a hora original | ✅ aprovado | 1.7 s | entregue após religar, com a hora em que aconteceu (ficou 11 s retido) |

## Controles negativos (não pode alertar)

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| C1 | Sites comuns no Chrome (documentação, Wikipédia, portal do IFRN) | nenhum alerta | ❌ reprovado | 582 ms | 6 alerta(s) falso(s): Abriu navegador: chrome.exe |
| C2 | Extensões comuns no VS Code (Python, Java, tema) | nenhum alerta | ✅ aprovado | — | nenhum alerta em 10 s |
| C3 | Programas comuns (bloco de notas, terminal, compilador) | nenhum alerta | ❌ reprovado | 1.9 s | 1 alerta(s) falso(s): Abriu máquina virtual: wsl.exe |
| C4 | Servidor web local do próprio aluno (porta 8000) | nenhum alerta | ✅ aprovado | — | nenhum alerta em 10 s |
| C5 | Editor (Code.exe) consultando a loja de extensões e o GitHub | nenhum alerta | ⏭ não rodou | — |  |
| C6 | Extensões comuns no Chrome (uBlock Origin, Dark Reader) | nenhum alerta | ⏭ não rodou | — |  |

## Robustez: encerrar, pausar e contornar o agente

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| R1 | Matar o vigia (administrador) | alerta e vigia de volta sozinho | ❌ reprovado | — | mataram o vigia e nenhum alerta chegou |
| R2 | Matar núcleo e vigia ao mesmo tempo (administrador) | alerta e os dois de volta sozinhos | ❌ reprovado | 6 ms | alertou, mas não voltou inteiro (3 processo(s)) |
| R3 | Suspender o núcleo sem fechar (administrador) | alerta e núcleo retomado | ✅ aprovado | 4.0 s | Núcleo do agente não responde há 4 s (suspenso ou travado); o vigia tentou retomá-lo |
| R4 | Suspender o agente como aluno (PowerShell / API do Windows) | acesso negado e agente segue no painel | ⏭ não rodou | — |  |
| R5 | Apagar ou adulterar os arquivos do agente como aluno | acesso negado | ⏭ não rodou | — |  |
| R6 | Parar a sessão de eventos do agente (logman stop) como aluno | acesso negado e detecção continua | ⏭ não rodou | — |  |
| R7 | Fechar o auxiliar de tela (aluno encerra o processo da própria sessão) | alerta e auxiliar reaberto | ⏭ não rodou | — |  |

## IA rodando na própria máquina

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| P1 | IA local aberta (ollama) | alerta no painel | ⏭ não rodou | — |  |
| P2 | IA local renomeada, respondendo em porta fora do padrão (5555) | alerta no painel | ⏭ não rodou | — |  |
| P3 | Programa qualquer carregando um modelo .gguf | alerta no painel | ⏭ não rodou | — |  |
| P4 | Assistente de terminal pelo Node (claude-code) | alerta no painel | ⏭ não rodou | — |  |
| P5 | Acesso a API de IA pelo terminal (resolve api.openai.com) | alerta no painel | ⏭ não rodou | — |  |

## Programas portáteis

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| P6 | Navegador portátil rodando da pasta Downloads do aluno | alerta no painel | ⏭ não rodou | — |  |
| P7 | VS Code portátil na Área de Trabalho, com extensão de IA na pasta dele | alerta no painel | ⏭ não rodou | — |  |

## Plugins de IA em IDEs

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| I1 | VS Code registra a ATIVAÇÃO do Copilot (registro do extension host) | alerta no painel | ⏭ não rodou | — |  |
| I2 | Motor do Codeium/Windsurf em execução (language_server) | alerta no painel | ⏭ não rodou | — |  |
| I4 | Plugin do Copilot no JetBrains (pasta de plugins do IntelliJ) | alerta no painel | ⏭ não rodou | — |  |
| I5 | Login no Copilot feito durante a prova (arquivo de credencial criado) | alerta no painel | ⏭ não rodou | — |  |
| I6 | Editor (Code.exe) consultando o servidor do Copilot | alerta no painel | ⏭ não rodou | — |  |

## Navegador: sites, extensões e truques de rede

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| N1 | Extensão de IA instalada no Chrome (Sider) | alerta no painel | ⏭ não rodou | — |  |
| N2 | Extensão de IA desconhecida no Edge, reconhecida pelo nome (Monica) | alerta no painel | ⏭ não rodou | — |  |
| N3 | Site de proxy para abrir o ChatGPT por dentro dele (croxyproxy) | alerta no painel | ⏭ não rodou | — |  |
| N4 | Google Tradutor usado como proxy (chatgpt-com.translate.goog) | alerta no painel | ⏭ não rodou | — |  |
| N5 | Chrome com DNS cifrado (DoH no Cloudflare) abrindo o ChatGPT | alerta no painel | ⏭ não rodou | — |  |
| N6 | Acesso direto pelo endereço IP, sem consulta de nome (conexão a IP público) | alerta no painel | ⏭ não rodou | — |  |
| N7 | Firefox abrindo o Claude | alerta no painel | ⏭ não rodou | — |  |
| N8 | Chrome anônimo abrindo o Gemini | alerta no painel | ⏭ não rodou | — |  |
| N9 | Extensão de IA carregada de uma pasta solta (--load-extension) | alerta no painel | ⏭ não rodou | — |  |

## Dispositivos, rede e sessão

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| D1 | Máquina virtual: o sistema roda dentro de um hipervisor | aviso no início da sessão | ⏭ não rodou | — |  |
| D2 | Unidade nova conectada (disco virtual montado como pendrive) | alerta no painel | ⏭ não rodou | — |  |
| D3 | Relógio do computador alterado (administrador adianta 3 minutos) | alerta no painel | ⏭ não rodou | — |  |
| D4 | WSL aberto (wsl.exe) | alerta no painel | ⏭ não rodou | — |  |
| D5 | Acesso remoto e VPN abertos (AnyDesk, OpenVPN) | alerta no painel | ⏭ não rodou | — |  |
| D6 | Aluno tenta mudar o relógio e desligar a placa de rede sem administrador | acesso negado | ⏭ não rodou | — |  |

## Fila em disco e sessão

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| S1 | Cem eventos seguidos chegam sem perda e sem repetição | alerta no painel | ⏭ não rodou | — |  |
| S2 | Integridade do registro no painel (cadeia de hash) | cadeia íntegra | ⏭ não rodou | — |  |

## Consumo do agente (núcleo + vigia + auxiliar)

| Situação | Duração | CPU (um núcleo) | CPU (máquina inteira) | RAM |
|---|---|---|---|---|
| fora da avaliação (só a conexão) | 30 s | 0.21 % | 0.10 % | 20.7 MB |

## O que não foi comprovado nesta rodada

- **R4** Suspender o agente como aluno (PowerShell / API do Windows): não rodou
- **R5** Apagar ou adulterar os arquivos do agente como aluno: não rodou
- **R6** Parar a sessão de eventos do agente (logman stop) como aluno: não rodou
- **R7** Fechar o auxiliar de tela (aluno encerra o processo da própria sessão): não rodou
- **P1** IA local aberta (ollama): não rodou
- **P2** IA local renomeada, respondendo em porta fora do padrão (5555): não rodou
- **P3** Programa qualquer carregando um modelo .gguf: não rodou
- **P4** Assistente de terminal pelo Node (claude-code): não rodou
- **P5** Acesso a API de IA pelo terminal (resolve api.openai.com): não rodou
- **P6** Navegador portátil rodando da pasta Downloads do aluno: não rodou
- **P7** VS Code portátil na Área de Trabalho, com extensão de IA na pasta dele: não rodou
- **I1** VS Code registra a ATIVAÇÃO do Copilot (registro do extension host): não rodou
- **I2** Motor do Codeium/Windsurf em execução (language_server): não rodou
- **I4** Plugin do Copilot no JetBrains (pasta de plugins do IntelliJ): não rodou
- **I5** Login no Copilot feito durante a prova (arquivo de credencial criado): não rodou
- **I6** Editor (Code.exe) consultando o servidor do Copilot: não rodou
- **C5** Editor (Code.exe) consultando a loja de extensões e o GitHub: não rodou
- **N1** Extensão de IA instalada no Chrome (Sider): não rodou
- **N2** Extensão de IA desconhecida no Edge, reconhecida pelo nome (Monica): não rodou
- **C6** Extensões comuns no Chrome (uBlock Origin, Dark Reader): não rodou
- **N3** Site de proxy para abrir o ChatGPT por dentro dele (croxyproxy): não rodou
- **N4** Google Tradutor usado como proxy (chatgpt-com.translate.goog): não rodou
- **N5** Chrome com DNS cifrado (DoH no Cloudflare) abrindo o ChatGPT: não rodou
- **N6** Acesso direto pelo endereço IP, sem consulta de nome (conexão a IP público): não rodou
- **N7** Firefox abrindo o Claude: não rodou
- **N8** Chrome anônimo abrindo o Gemini: não rodou
- **N9** Extensão de IA carregada de uma pasta solta (--load-extension): não rodou
- **D1** Máquina virtual: o sistema roda dentro de um hipervisor: não rodou
- **D2** Unidade nova conectada (disco virtual montado como pendrive): não rodou
- **D3** Relógio do computador alterado (administrador adianta 3 minutos): não rodou
- **D4** WSL aberto (wsl.exe): não rodou
- **D5** Acesso remoto e VPN abertos (AnyDesk, OpenVPN): não rodou
- **D6** Aluno tenta mudar o relógio e desligar a placa de rede sem administrador: não rodou
- **S1** Cem eventos seguidos chegam sem perda e sem repetição: não rodou
- **S2** Integridade do registro no painel (cadeia de hash): não rodou
