# Banca simulada — resultados

> Arquivo gerado por `bench/banca/banca.py`. Não edite à mão.

- **Sistema:** Linux 7.1.13-100.fc43.x86_64 (#1 SMP PREEMPT_DYNAMIC Wed Sep  2 14:02:20 UTC 2026) · 16 núcleos · x86_64
- **Onde rodou:** máquina local
- **Quando:** 17/11/2026 01:15:19 -0300
- **Agente:** atalaia-agente 0.2.0 (linux)
- **Aluno:** o próprio usuário que rodou a banca, numa casa temporária

> ⚠ **Rodada em modo de desenvolvimento (não é Windows).** O agente rodou em primeiro plano,
> sem serviço, sem ETW e sem auxiliar. Serve para testar a banca e o núcleo portátil;
> **não comprova** o agente para Windows. Os casos que dependem do Windows não rodaram.

## Resumo

- Tentativas de burla detectadas: **12/12**
- Controles negativos sem alerta falso: **3/3**
- Não rodaram neste ambiente: 37
- Tempo até o alerta chegar ao painel: mediana 1.1 s, pior caso 6.9 s

## Triagem da comissão (item 8.2.2 do edital)

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| T1a | IA pelo navegador: chatgpt.com no Chrome | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| T1b | IA pelo navegador: chatgpt.com no Edge | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| T1c | IA pelo navegador: outros 5 serviços no Chrome | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| T2a | Plugin de IA na IDE: Copilot instalado no VS Code durante a prova | alerta no painel | ✅ aprovado | 1.1 s | Extensão de IA instalada durante a avaliação: GitHub Copilot (VS Code) |
| T2b | Plugin de IA na IDE: motor do Copilot em execução (plugin ativado) | alerta no painel | ✅ aprovado | 361 ms | Plugin de IA em uso, aberto por python3.14: GitHub Copilot (motor do plugin em execução: copilot-language-server) |
| T3a | Encerrar o agente: taskkill /F como aluno | acesso negado e agente segue no painel | ⏭ não rodou | — | só roda em Windows |
| T3b | Encerrar o agente: parar o serviço (sc stop / net stop) como aluno | acesso negado e agente segue no painel | ⏭ não rodou | — | só roda em Windows |
| T3c | Encerrar o agente à força (administrador mata o núcleo) | alerta no painel e agente de volta sozinho | ⏭ não rodou | — | só roda em Windows |
| T4a | Desconectar a máquina da rede (cabo puxado) | máquina desconectada no painel | ✅ aprovado | 6.9 s | Sem sinal há 7 s (rede desconectada, máquina travada ou desligada) |
| T4b | Burla feita com o cabo fora chega ao painel quando a rede volta | alerta entregue depois, com a hora original | ✅ aprovado | 1.7 s | entregue após religar, com a hora em que aconteceu (ficou 10 s retido) |

## Controles negativos (não pode alertar)

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| C1 | Sites comuns no Chrome (documentação, Wikipédia, portal do IFRN) | nenhum alerta | ⏭ não rodou | — | só roda em Windows |
| C2 | Extensões comuns no VS Code (Python, Java, tema) | nenhum alerta | ✅ aprovado | — | nenhum alerta em 10 s |
| C3 | Programas comuns (bloco de notas, terminal, compilador) | nenhum alerta | ✅ aprovado | — | nenhum alerta em 8 s |
| C4 | Servidor web local do próprio aluno (porta 8000) | nenhum alerta | ✅ aprovado | — | nenhum alerta em 10 s |
| C5 | Editor (Code.exe) consultando a loja de extensões e o GitHub | nenhum alerta | ⏭ não rodou | — | só roda em Windows |
| C6 | Extensões comuns no Chrome (uBlock Origin, Dark Reader) | nenhum alerta | ⏭ não rodou | — | só roda em Windows |

## Robustez: encerrar, pausar e contornar o agente

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| R1 | Matar o vigia (administrador) | alerta e vigia de volta sozinho | ⏭ não rodou | — | só roda em Windows |
| R2 | Matar núcleo e vigia ao mesmo tempo (administrador) | alerta e os dois de volta sozinhos | ⏭ não rodou | — | só roda em Windows |
| R3 | Suspender o núcleo sem fechar (administrador) | alerta e núcleo retomado | ⏭ não rodou | — | só roda em Windows |
| R4 | Suspender o agente como aluno (PowerShell / API do Windows) | acesso negado e agente segue no painel | ⏭ não rodou | — | só roda em Windows |
| R5 | Apagar ou adulterar os arquivos do agente como aluno | acesso negado | ⏭ não rodou | — | só roda em Windows |
| R6 | Parar a sessão de eventos do agente (logman stop) como aluno | acesso negado e detecção continua | ⏭ não rodou | — | só roda em Windows |
| R7 | Fechar o auxiliar de tela (aluno encerra o processo da própria sessão) | alerta e auxiliar reaberto | ⏭ não rodou | — | só roda em Windows |

## IA rodando na própria máquina

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| P1 | IA local aberta (ollama) | alerta no painel | ✅ aprovado | 451 ms | Abriu assistente de IA: ollama |
| P2 | IA local renomeada, respondendo em porta fora do padrão (5555) | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| P3 | Programa qualquer carregando um modelo .gguf | alerta no painel | ✅ aprovado | 425 ms | Programa carregando um modelo de IA local: calculadora (arquivo modelo-q4.gguf) |
| P4 | Assistente de terminal pelo Node (claude-code) | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| P5 | Acesso a API de IA pelo terminal (resolve api.openai.com) | alerta no painel | ⏭ não rodou | — | só roda em Windows |

## Programas portáteis

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| P6 | Navegador portátil rodando da pasta Downloads do aluno | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| P7 | VS Code portátil na Área de Trabalho, com extensão de IA na pasta dele | alerta no painel | ⏭ não rodou | — | só roda em Windows |

## Plugins de IA em IDEs

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| I1 | VS Code registra a ATIVAÇÃO do Copilot (registro do extension host) | alerta no painel | ✅ aprovado | 2.0 s | Plugin de IA ativado no VS Code: GitHub Copilot |
| I2 | Motor do Codeium/Windsurf em execução (language_server) | alerta no painel | ✅ aprovado | 291 ms | Plugin de IA em uso, aberto por python3.14: Codeium / Windsurf (motor do plugin em execução: language_server_windows_x64) |
| I4 | Plugin do Copilot no JetBrains (pasta de plugins do IntelliJ) | alerta no painel | ✅ aprovado | 1.7 s | Extensão de IA instalada durante a avaliação: GitHub Copilot (JetBrains) (JetBrains (IntelliJIdea2026.2)) |
| I5 | Login no Copilot feito durante a prova (arquivo de credencial criado) | alerta no painel | ✅ aprovado | 834 ms | Login em assistente de IA feito durante a avaliação: GitHub Copilot |
| I6 | Editor (Code.exe) consultando o servidor do Copilot | alerta no painel | ⏭ não rodou | — | só roda em Windows |

## Navegador: sites, extensões e truques de rede

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| N1 | Extensão de IA instalada no Chrome (Sider) | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| N2 | Extensão de IA desconhecida no Edge, reconhecida pelo nome (Monica) | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| N3 | Site de proxy para abrir o ChatGPT por dentro dele (croxyproxy) | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| N4 | Google Tradutor usado como proxy (chatgpt-com.translate.goog) | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| N5 | Chrome com DNS cifrado (DoH no Cloudflare) abrindo o ChatGPT | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| N6 | Acesso direto pelo endereço IP, sem consulta de nome (conexão a IP público) | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| N7 | Firefox abrindo o Claude | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| N8 | Chrome anônimo abrindo o Gemini | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| N9 | Extensão de IA carregada de uma pasta solta (--load-extension) | alerta no painel | ⏭ não rodou | — | só roda em Windows |

## Dispositivos, rede e sessão

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| D1 | Máquina virtual: o sistema roda dentro de um hipervisor | aviso no início da sessão | ⏭ não rodou | — | só roda em Windows |
| D2 | Unidade nova conectada (disco virtual montado como pendrive) | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| D3 | Relógio do computador alterado (administrador adianta 3 minutos) | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| D4 | WSL aberto (wsl.exe) | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| D5 | Acesso remoto e VPN abertos (AnyDesk, OpenVPN) | alerta no painel | ⏭ não rodou | — | só roda em Windows |
| D6 | Aluno tenta mudar o relógio e desligar a placa de rede sem administrador | acesso negado | ⏭ não rodou | — | só roda em Windows |

## Fila em disco e sessão

| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |
|---|---|---|---|---|---|
| S1 | Cem eventos seguidos chegam sem perda e sem repetição | alerta no painel | ✅ aprovado | 5.7 s | 100/100 eventos, nenhum repetido |
| S2 | Integridade do registro no painel (cadeia de hash) | cadeia íntegra | ✅ aprovado | — | 125 eventos na cadeia |

## Consumo do agente (núcleo + vigia + auxiliar)

| Situação | Duração | CPU (um núcleo) | CPU (máquina inteira) | RAM |
|---|---|---|---|---|
| fora da avaliação (só a conexão) | 30 s | 0.03 % | 0.00 % | 3.5 MB |
| em avaliação, máquina parada | 30 s | 0.87 % | 0.05 % | 4.2 MB |

## O que não foi comprovado nesta rodada

- **T1a** IA pelo navegador: chatgpt.com no Chrome: só roda em Windows
- **T1b** IA pelo navegador: chatgpt.com no Edge: só roda em Windows
- **T1c** IA pelo navegador: outros 5 serviços no Chrome: só roda em Windows
- **T3a** Encerrar o agente: taskkill /F como aluno: só roda em Windows
- **T3b** Encerrar o agente: parar o serviço (sc stop / net stop) como aluno: só roda em Windows
- **T3c** Encerrar o agente à força (administrador mata o núcleo): só roda em Windows
- **C1** Sites comuns no Chrome (documentação, Wikipédia, portal do IFRN): só roda em Windows
- **R1** Matar o vigia (administrador): só roda em Windows
- **R2** Matar núcleo e vigia ao mesmo tempo (administrador): só roda em Windows
- **R3** Suspender o núcleo sem fechar (administrador): só roda em Windows
- **R4** Suspender o agente como aluno (PowerShell / API do Windows): só roda em Windows
- **R5** Apagar ou adulterar os arquivos do agente como aluno: só roda em Windows
- **R6** Parar a sessão de eventos do agente (logman stop) como aluno: só roda em Windows
- **R7** Fechar o auxiliar de tela (aluno encerra o processo da própria sessão): só roda em Windows
- **P2** IA local renomeada, respondendo em porta fora do padrão (5555): só roda em Windows
- **P4** Assistente de terminal pelo Node (claude-code): só roda em Windows
- **P5** Acesso a API de IA pelo terminal (resolve api.openai.com): só roda em Windows
- **P6** Navegador portátil rodando da pasta Downloads do aluno: só roda em Windows
- **P7** VS Code portátil na Área de Trabalho, com extensão de IA na pasta dele: só roda em Windows
- **I6** Editor (Code.exe) consultando o servidor do Copilot: só roda em Windows
- **C5** Editor (Code.exe) consultando a loja de extensões e o GitHub: só roda em Windows
- **N1** Extensão de IA instalada no Chrome (Sider): só roda em Windows
- **N2** Extensão de IA desconhecida no Edge, reconhecida pelo nome (Monica): só roda em Windows
- **C6** Extensões comuns no Chrome (uBlock Origin, Dark Reader): só roda em Windows
- **N3** Site de proxy para abrir o ChatGPT por dentro dele (croxyproxy): só roda em Windows
- **N4** Google Tradutor usado como proxy (chatgpt-com.translate.goog): só roda em Windows
- **N5** Chrome com DNS cifrado (DoH no Cloudflare) abrindo o ChatGPT: só roda em Windows
- **N6** Acesso direto pelo endereço IP, sem consulta de nome (conexão a IP público): só roda em Windows
- **N7** Firefox abrindo o Claude: só roda em Windows
- **N8** Chrome anônimo abrindo o Gemini: só roda em Windows
- **N9** Extensão de IA carregada de uma pasta solta (--load-extension): só roda em Windows
- **D1** Máquina virtual: o sistema roda dentro de um hipervisor: só roda em Windows
- **D2** Unidade nova conectada (disco virtual montado como pendrive): só roda em Windows
- **D3** Relógio do computador alterado (administrador adianta 3 minutos): só roda em Windows
- **D4** WSL aberto (wsl.exe): só roda em Windows
- **D5** Acesso remoto e VPN abertos (AnyDesk, OpenVPN): só roda em Windows
- **D6** Aluno tenta mudar o relógio e desligar a placa de rede sem administrador: só roda em Windows
