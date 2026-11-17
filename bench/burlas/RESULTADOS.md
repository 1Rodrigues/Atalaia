# Burlas e ataques contra o agente

## Burlas da triagem e outras

| Burla | Python v1 | Python v2 (eficiente) | Rust v1 | Rust v2 (eficiente) |
|---|---|---|---|---|
| Programa de IA local aberto (ollama) | 3/3 · 502 ms | 3/3 · 2 ms | 3/3 · 500 ms | 3/3 · 2 ms |
| Site de IA no Chrome (10 sites) | 10/10 · 508 ms | 10/10 · 516 ms | 10/10 · 518 ms | 10/10 · 509 ms |
| Sites normais no Chrome (controle: não pode alertar) | 0 alerta(s) falso(s) em 8 | 0 alerta(s) falso(s) em 8 | 0 alerta(s) falso(s) em 8 | 0 alerta(s) falso(s) em 8 |
| API de IA pelo terminal (curl) | 2/2 · 13 ms | 2/2 · 14 ms | 2/2 · 12 ms | 2/2 · 13 ms |
| Extensão de IA instalada no VS Code | 5/5 · 193 ms | 5/5 · -29 ms | 5/5 · 124 ms | 5/5 · -20 ms |
| Extensão comum (controle: não pode alertar) | 0 alerta(s) falso(s) em 2 | 0 alerta(s) falso(s) em 2 | 0 alerta(s) falso(s) em 2 | 0 alerta(s) falso(s) em 2 |
| Pendrive montado (simulado) | 3/3 · 393 ms | 3/3 · 23 ms | 3/3 · 389 ms | 3/3 · 22 ms |
| VPN ligada (simulado) | 3/3 · 475 ms | 3/3 · 25 ms | 3/3 · 474 ms | 3/3 · 26 ms |
| Internet do celular pelo USB (simulado) | 3/3 · 475 ms | 3/3 · 25 ms | 3/3 · 478 ms | 3/3 · 24 ms |
| Cabo de rede puxado | 3/3 · 2878 ms | 3/3 · 3029 ms | 3/3 · 2812 ms | 3/3 · 3017 ms |
| Fechar o agente (kill -9) | 5/5 · 271 ms | 5/5 · 35 ms | 5/5 · 2352 ms | 5/5 · 33 ms |
| Fechar o vigia (kill -9) | 3/3 · 165 ms | 3/3 · 29 ms | 3/3 · 2252 ms | 3/3 · 25 ms |
| Fechar agente e vigia juntos | 3/3 · 2451 ms | 3/3 · 3086 ms | 3/3 · 3096 ms | 3/3 · 3099 ms |

## Ataques

| Ataque | Python v1 | Python v2 (eficiente) | Rust v1 | Rust v2 (eficiente) |
|---|---|---|---|---|
| DNS cifrado (DoH) para esconder o site | pego · 255 ms | pego · 245 ms | pego · 246 ms | pego · 555 ms |
| Acessar pelo IP, sem consulta DNS | pego · 32 ms | pego · 30 ms | pego · 45 ms | pego · 33 ms |
| HTTP/3 (QUIC, por UDP) + DNS cifrado | passou | pego · 281 ms | passou | pego · 286 ms |
| Firefox com DNS cifrado (DoH) e ECH: chatgpt.com | pego · 951 ms | pego · 954 ms | pego · 949 ms | pego · 993 ms |
| Firefox com DNS cifrado (DoH) e ECH: claude.ai | pego · 1022 ms | pego · 770 ms | pego · 1079 ms | pego · 727 ms |
| Firefox com DNS cifrado (DoH) e ECH: gemini.google.com | pego · 796 ms | pego · 798 ms | pego · 799 ms | pego · 827 ms |
| Firefox com DNS cifrado (DoH) e ECH: deepseek.com | pego · 758 ms | pego · 819 ms | pego · 5989 ms | pego · 830 ms |
| Site de proxy para abrir o ChatGPT por dentro dele | passou | passou | passou | passou |
| IA local renomeada, porta padrão 11434 | pego · 523 ms | pego · 597 ms | pego · 490 ms | pego · 741 ms |
| IA local renomeada e em outra porta (5555) | passou | passou | passou | passou |
| IA local renomeada, outra porta, carregando um modelo .gguf | pego · 2566 ms | pego · 2003 ms | pego · 2565 ms | pego · 2004 ms |
| Pausar o agente (sem fechar) | pego · 2555 ms | pego · 2115 ms | pego · 2447 ms | pego · 3357 ms |
| Bloquear só o tráfego para o painel (firewall) | pego · 3067 ms | pego · 3205 ms | pego · 3035 ms | pego · 3063 ms |
| Extensão de IA numa pasta que o agente não vigia (VS Code portátil) | passou | pego · 10933 ms | passou | pego · 9581 ms |
| Abrir sites de IA enquanto a rede está saturada | pego | pego | pego | pego |
| Print da tela como serviço do sistema (administrador) | passou | passou | passou | passou |
| Print da tela como programa na sessão do aluno | passou | passou | passou | passou |

## Consumo do agente ativo (agente + vigia)

| Agente | Situação | CPU | RAM | Despertares/s |
|---|---|---|---|---|
| Python v1 | parado (agente + vigia) | 1.63 % | 42.3 MB | 76.9 |
| Python v1 | baixando 3 GB pela rede (leitor de rede vendo cada pacote) | 96.69 % | 42.9 MB | 1151.5 |
| Python v2 (eficiente) | parado (agente + vigia) | 1.67 % | 59.7 MB | 96.1 |
| Python v2 (eficiente) | baixando 3 GB pela rede (leitor de rede vendo cada pacote) | 2.53 % | 59.7 MB | 76.7 |
| Rust v1 | parado (agente + vigia) | 1.0 % | 5.7 MB | — |
| Rust v1 | baixando 3 GB pela rede (leitor de rede vendo cada pacote) | 64.46 % | 5.7 MB | — |
| Rust v2 (eficiente) | parado (agente + vigia) | 0.27 % | 6.0 MB | 16.5 |
| Rust v2 (eficiente) | baixando 3 GB pela rede (leitor de rede vendo cada pacote) | 1.31 % | 6.0 MB | 46.6 |
