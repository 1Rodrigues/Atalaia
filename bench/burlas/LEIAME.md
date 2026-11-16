# Burlas, ataques e consumo do agente

Testes de ponta a ponta (agente → painel) com burlas de verdade: Chrome e Firefox abrindo sites de
IA, extensões instaladas no VS Code, `kill -9`, cabo puxado e tentativas de enganar o detector.
Os resultados ficam em `RESULTADOS.md` (gerado por `resumo.py`).

## Como funciona o teste

- O **painel de teste** (`painel_teste.py`) fica numa rede isolada (namespace `atalaia-lab`), ligado ao
  PC por um cabo virtual (`veth`). Puxar o cabo é `ip link set at-lab0 down`.
- O **agente** roda como administrador, como um serviço, e sobe o **vigia**; um reinicia o outro.
- Cada burla é cronometrada da ação até o alerta **chegar ao painel**.

Precisa de `sudo` sem senha, Chrome, Firefox, VS Code (`code`) e internet.

```sh
python bench/burlas/rodar.py   --agente rust2      # bateria: navegador, extensão, cabo, matar, USB…
python bench/burlas/ataques.py --agente rust2      # tentativas de enganar o detector
python bench/burlas/longo.py   --minutos 20        # memória e CPU numa prova longa
python bench/burlas/resumo.py                      # junta tudo em RESULTADOS.md
```

Agentes: `rust` e `python` (v1, varrem em laço) e `rust2` e `python2` (v2, dormem até o sistema avisar).

## As quatro versões do agente

| | v1 (varredura) | v2 (eventos) |
|---|---|---|
| Processo novo | lê `/proc` a cada 1 s | conector de processos do kernel (`CN_PROC`) |
| Extensão nova | lista a pasta a cada 0,5 s | `inotify`, inclusive na pasta de um editor aberto com `--extensions-dir` ou portátil |
| Interface nova (VPN, celular) | lista a cada 0,5 s | netlink de rotas |
| Pendrive | lê `/proc/mounts` a cada 0,5 s | `poll()` em `/proc/self/mounts` |
| Vigia | pergunta a cada 250 ms | `pidfd`: dorme até o outro morrer; batimento a cada 1 s |
| Rede | recebe todos os pacotes | filtro BPF no kernel: só DNS, UDP 443 e o início do HTTPS |
| HTTP/3 | não lê | lê o SNI do primeiro pacote QUIC |
| Painel | envia e esquece | cada linha é confirmada; o que não foi confirmado é reenviado |

## Resultado (13/11/2026)

Detalhes em `RESULTADOS.md`. Versões eficientes (v2):

| | Rust v2 | Python v2 |
|---|---|---|
| Burlas pegas (navegador, extensão, cabo, matar, USB, VPN…) | 43/43, 0 alertas falsos | 43/43, 0 alertas falsos |
| Ataques pegos | 13/15 | 13/15 |
| Esperando a prova (só o socket) | 0 % CPU, 2,4 MB | 0 % CPU, 14,5 MB |
| Durante a prova, parado (agente + vigia) | 0,34 % de um núcleo, 6 MB | 0,63 %, 60 MB |
| Baixando 3 GB | 1,3 % | 2,5 % (v1: 97 %) |
| 20 min com burlas a cada 10 s | 0,39 %, 6,0 → 6,1 MB | 0,63 %, 59,5 → 62,4 MB |

Lacunas: site de proxy, IA renomeada em outra porta sem modelo carregado e print da tela
(o serviço não vê a sessão do aluno).

No Python, o caminho quente lê `/proc` direto: `psutil.memory_maps()` lê o `smaps`, que é
caro, e sozinho triplicava a CPU parada.

## No Windows (o laboratório)

As mesmas ideias, com as APIs do Windows. Nada disto foi medido ainda: é o roteiro.

| Necessidade | Linux (testado aqui) | Windows |
|---|---|---|
| Rodar sempre, ligado com o PC | serviço como root | Serviço do Windows (conta SYSTEM), início automático |
| Dormir esperando a prova | socket bloqueado (0 despertares) | o mesmo: socket bloqueado ou `WaitForMultipleObjects` |
| Processo novo, sem varrer | `CN_PROC` | ETW `Microsoft-Windows-Kernel-Process` (evento de início de processo) |
| Pasta de extensões | `inotify` | `ReadDirectoryChangesW` em `C:\Users\*\.vscode\extensions` |
| Interface nova (VPN, celular) | netlink | `NotifyIpInterfaceChange` |
| Pendrive | `/proc/self/mounts` | `RegisterDeviceNotification` / `WM_DEVICECHANGE` |
| Vigia sabe que o agente morreu | `pidfd` | `WaitForSingleObject` no handle do processo |
| Nome do site | DNS + SNI + QUIC por socket bruto | ETW `Microsoft-Windows-DNS-Client` (nomes consultados) + WinDivert/Npcap para SNI |
| Print da tela | só um programa na sessão do usuário | o serviço (sessão 0) não vê a tela: precisa de um ajudante na sessão do aluno |
| Aluno fechar o agente | `kill -9` (root) | aluno sem administrador não consegue parar um serviço SYSTEM |

Políticas que ajudam (pedir à TI): desligar o DNS cifrado no Chrome e no Edge
(`DnsOverHttpsMode = off`) e no Windows; impedir instalar extensões fora da lista (política do VS Code).
