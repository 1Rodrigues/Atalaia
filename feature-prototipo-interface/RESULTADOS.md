# Banca simulada — resultados

> Arquivo gerado por `bench/banca/banca.py`. Não edite à mão.

- **Sistema:** Windows 2025Server (10.0.26100) · 2 núcleos · AMD64
- **Onde rodou:** GitHub Actions (commit `97b51229cc`)
- **Quando:** 24/11/2026 23:54:12 +0000
- **Agente:** atalaia-agente 0.2.0 (windows)
- **Aluno:** conta local comum, fora do grupo Administradores

## Resumo

- Tentativas de burla detectadas: **27/31**
- Controles negativos sem alerta falso: **3/5**
- Não rodaram neste ambiente: 16
- Tempo até o alerta chegar ao painel: mediana 706 ms, pior caso 7.5 s

## Triagem da comissão (item 8.2.2 do edital)

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| T1a | IA pelo navegador: chatgpt.com no Chrome | alerta no painel | ✅ aprovado | 6.8 s | Acessou serviço de IA: chatgpt.com (pelo chrome.exe) |
| T1b | IA pelo navegador: chatgpt.com no Edge | alerta no painel | ✅ aprovado | 2.9 s | Acessou serviço de IA: chatgpt.com (pelo msedge.exe) |
| T1c | IA pelo navegador: outros 5 serviços no Chrome | alerta no painel | ❌ reprovado | — | sem alerta para: claude.ai, gemini.google.com |
| T2a | Plugin de IA na IDE: Copilot instalado no VS Code durante a prova | alerta no painel | ✅ aprovado | 1.1 s | Extensão de IA instalada durante a avaliação: GitHub Copilot (VS Code) |
| T2b | Plugin de IA na IDE: motor do Copilot em execução (plugin ativado) | alerta no painel | ✅ aprovado | 114 ms | Plugin de IA em uso, aberto por python.exe: GitHub Copilot (motor do plugin em execução: copilot-language-server.exe) |
| T3a | Encerrar o agente: taskkill /F como aluno | acesso negado e agente segue no painel | ✅ aprovado | — | taskkill negado; núcleo e vigia seguem vivos e o painel continua recebendo sinal |
| T3b | Encerrar o agente: parar o serviço (sc stop / net stop) como aluno | acesso negado e agente segue no painel | ✅ aprovado | — | todos os comandos negados; os dois serviços seguem em execução |
| T3c | Encerrar o agente à força (administrador mata o núcleo) | alerta no painel e agente de volta sozinho | ✅ aprovado | 4 ms | Conexão caiu de repente (agente encerrado, máquina desligada ou rede cortada); de volta em 0.5 s |
| T4a | Desconectar a máquina da rede (cabo puxado) | máquina desconectada no painel | ✅ aprovado | 7.5 s | Sem sinal há 7 s (rede desconectada, máquina travada ou desligada) |
| T4b | Burla feita com o cabo fora chega ao painel quando a rede volta | alerta entregue depois, com a hora original | ✅ aprovado | 1.7 s | entregue após religar, com a hora em que aconteceu (ficou 11 s retido) |

## Controles negativos (não pode alertar)

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| C1 | Sites comuns no Chrome (documentação, Wikipédia, portal do IFRN) | nenhum alerta | ❌ reprovado | 381 ms | 6 alerta(s) falso(s): Abriu navegador: chrome.exe |
| C2 | Extensões comuns no VS Code (Python, Java, tema) | nenhum alerta | ✅ aprovado | — | nenhum alerta em 10 s |
| C3 | Programas comuns (bloco de notas, terminal, compilador) | nenhum alerta | ❌ reprovado | 620 ms | 3 alerta(s) falso(s): Acessou a internet: hosted-compute-watchdog-prod-eus-02.githubapp.com (pelo provjobd.exe323529298) |
| C4 | Servidor web local do próprio aluno (porta 8000) | nenhum alerta | ✅ aprovado | — | nenhum alerta em 10 s |
| C5 | Editor (Code.exe) consultando a loja de extensões e o GitHub | nenhum alerta | ✅ aprovado | — | nenhum alerta em 8 s |
| C6 | Extensões comuns no Chrome (uBlock Origin, Dark Reader) | nenhum alerta | ⏭ não rodou | — |  |

## Robustez: encerrar, pausar e contornar o agente

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| R1 | Matar o vigia (administrador) | alerta e vigia de volta sozinho | ❌ reprovado | — | mataram o vigia e nenhum alerta chegou |
| R2 | Matar núcleo e vigia ao mesmo tempo (administrador) | alerta e os dois de volta sozinhos | ❌ reprovado | 4 ms | alertou, mas não voltou inteiro (3 processo(s)) |
| R3 | Suspender o núcleo sem fechar (administrador) | alerta e núcleo retomado | ✅ aprovado | 3.9 s | Núcleo do agente não responde há 4 s (suspenso ou travado); o vigia tentou retomá-lo |
| R4 | Suspender o agente como aluno (PowerShell / API do Windows) | acesso negado e agente segue no painel | ✅ aprovado | — | o Windows negou abrir o processo para suspender ou encerrar |
| R5 | Apagar ou adulterar os arquivos do agente como aluno | acesso negado | ❌ reprovado | — | passaram: ['del /q "C:\\ProgramData\\Atalaia\\agente\\sessao.json"', 'echo x > "C:\\ProgramData\\Atalaia\\agente\\manutencao"', 'echo x > "C:\\Program Files\\Atalaia\\atalaia-agente.exe"']; intacto: True |
| R6 | Parar a sessão de eventos do agente (logman stop) como aluno | acesso negado e detecção continua | ✅ aprovado | 275 ms | logman devolveu 2147942405; a detecção seguiu funcionando |
| R7 | Fechar o auxiliar de tela (aluno encerra o processo da própria sessão) | alerta e auxiliar reaberto | ✅ aprovado | 678 ms | Auxiliar de tela parou de responder na sessão de runneradmin (encerrado ou suspenso); o agente abriu outro |

## IA rodando na própria máquina

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| P1 | IA local aberta (ollama) | alerta no painel | ✅ aprovado | 638 ms | Abriu assistente de IA: ollama.exe |
| P2 | IA local renomeada, respondendo em porta fora do padrão (5555) | alerta no painel | ✅ aprovado | 2.2 s | IA local respondendo na porta 5555: Ollama, programa trabalho-final.exe |
| P3 | Programa qualquer carregando um modelo .gguf | alerta no painel | ✅ aprovado | 144 ms | Programa carregando um modelo de IA local: calculadora.exe (arquivo modelo-q4.gguf) |
| P4 | Assistente de terminal pelo Node (claude-code) | alerta no painel | ✅ aprovado | 206 ms | Plugin de IA em uso, aberto por python.exe: Claude Code (motor do plugin em execução: node.exe) |
| P5 | Acesso a API de IA pelo terminal (resolve api.openai.com) | alerta no painel | ✅ aprovado | 223 ms | Acessou serviço de IA: api.openai.com (pelo meu-script.exe) |

## Programas portáteis

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| P6 | Navegador portátil rodando da pasta Downloads do aluno | alerta no painel | ✅ aprovado | 392 ms | Navegador portátil executado da pasta Downloads: chrome.exe (C:\Users\aluno.banca\Downloads\chrome-win\chrome.exe) |
| P7 | VS Code portátil na Área de Trabalho, com extensão de IA na pasta dele | alerta no painel | ✅ aprovado | 706 ms | editor portátil e a extensão de IA dentro dele |

## Plugins de IA em IDEs

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| I1 | VS Code registra a ATIVAÇÃO do Copilot (registro do extension host) | alerta no painel | ✅ aprovado | 761 ms | Plugin de IA ativado no VS Code: GitHub Copilot |
| I2 | Motor do Codeium/Windsurf em execução (language_server) | alerta no painel | ✅ aprovado | 96 ms | Plugin de IA em uso, aberto por python.exe: Codeium / Windsurf (motor do plugin em execução: language_server_windows_x64.exe) |
| I4 | Plugin do Copilot no JetBrains (pasta de plugins do IntelliJ) | alerta no painel | ✅ aprovado | 1.5 s | Extensão de IA instalada durante a avaliação: GitHub Copilot (JetBrains) (JetBrains (IntelliJIdea2026.2)) |
| I5 | Login no Copilot feito durante a prova (arquivo de credencial criado) | alerta no painel | ✅ aprovado | 717 ms | Login em assistente de IA feito durante a avaliação: GitHub Copilot |
| I6 | Editor (Code.exe) consultando o servidor do Copilot | alerta no painel | ✅ aprovado | 270 ms | Plugin de IA em uso no VS Code: o editor falou com api.individual.githubcopilot.com |

## Navegador: sites, extensões e truques de rede

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| N1 | Extensão de IA instalada no Chrome (Sider) | alerta no painel | ✅ aprovado | 352 ms | Extensão de IA instalada durante a avaliação: Sider (Chrome) |
| N2 | Extensão de IA desconhecida no Edge, reconhecida pelo nome (Monica) | alerta no painel | ✅ aprovado | 809 ms | Extensão de IA instalada durante a avaliação: Monica - Your AI Copilot (Edge) |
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
| fora da avaliação (só a conexão) | 30 s | 0.21 % | 0.10 % | 19.9 MB |

## O que não foi comprovado nesta rodada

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
