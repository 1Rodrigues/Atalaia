# Relatório: agente para Windows (estado em 17/11/2026)

## Em uma frase

O agente para Windows está **escrito, compila e foi exercitado no Wine e em Linux; ainda não foi
comprovado num Windows de verdade**. A banca que faz essa comprovação está pronta, mas não rodou:
falta enviar o workflow ao GitHub (o token usado não tem o escopo `workflow`) ou uma máquina
Windows.

## O que foi verificado, e onde

| Verificação | Onde | Resultado |
|---|---|---|
| Testes de unidade do agente (classificação, fila, pareamento, extensões) | Linux | 20/20 |
| Agente contra o painel real: sessão, fila, retomada, prazo máximo, certificado errado | Linux (`tests/test_agente_rust.py`) | 6/6 |
| Banca em modo de desenvolvimento (`bench/banca/RESULTADOS.md`) | Linux | 12/12 detecções, 3/3 controles; 37 casos só rodam em Windows |
| Compilação para Windows (`x86_64-pc-windows-gnu`) | compilação cruzada | sem erros nem avisos |
| Instalar como serviço, iniciar sessão com todos os detectores, matar o núcleo, desinstalar | Wine 11 | conectou; ao matar o núcleo o painel acusou e o vigia o reergueu, com alerta `agente_caiu`; a remoção não deixou arquivos |
| ETW (processos, DNS, conexões), auxiliar na sessão, descritor de segurança, dispositivos | **nenhum lugar** | o Wine não tem ETW nem sessões de usuário; depende da banca em Windows |

## O que detecta e em quanto tempo

Tempos medidos na banca em modo de desenvolvimento (Linux), do instante da ação até a chegada ao
painel. No Windows a descoberta de processos e de rede é por evento (ETW), não por varredura; os
tempos de lá **ainda não foram medidos**.

| O quê | Tempo (Linux, desenvolvimento) |
|---|---|
| Programa da lista aberto (ex.: Ollama) | 0,45 s |
| Motor de plugin de IA em execução (Copilot, Codeium) | 0,3 s |
| Extensão de IA instalada durante a prova | 1,2 s |
| Plugin ativado no VS Code (registro do extension host) | 2,0 s |
| Login no Copilot | 0,8 s |
| Plugin na pasta do JetBrains | 1,7 s |
| Modelo `.gguf` carregado | 0,4 s |
| Cabo puxado (painel acusa) | 6,9 s (limite do painel: 7 s) |
| Burla feita sem rede, entregue ao religar | 1,7 s após a volta, com a hora original |
| 100 eventos em rajada | todos entregues, nenhum repetido |

Implementado e aguardando a banca em Windows: sites de IA por navegador (DNS com PID), DNS cifrado
e acesso pelo IP (endereços dos domínios bloqueados), sites de proxy, IA local renomeada em outra
porta (sondagem), navegador e editor portáteis, extensões de navegador, títulos de janela, pendrive
e USB, rede nova e troca de rede, troca de usuário e RDP, máquina virtual, WSL, relógio alterado,
e toda a parte de robustez (serviço protegido, vigia, suspensão, auxiliar). A lista completa, com
a situação de cada item, está em [`burlas.md`](burlas.md).

## Consumo

| Situação | CPU (um núcleo) | RAM | Onde |
|---|---|---|---|
| Fora da avaliação (só a conexão) | 0,03 % | 3,5 MB | Linux |
| Em avaliação, máquina parada | 0,87 % | 4,2 MB | Linux, camada de desenvolvimento (varre `/proc` duas vezes por segundo) |

A meta é menos de 1 % de CPU e menos de 20 MB num PC modesto, inclusive com a rede saturada. No
Windows o desenho é outro (eventos em vez de varredura, sem leitura de pacotes), mas **o consumo
no Windows não foi medido**. A banca mede e grava isso em `RESULTADOS.md`.

## Limites conhecidos

1. Celular fora do computador; site, extensão ou plugin que não está em lista nenhuma; modelo
   embutido sem servidor.
2. Com DNS cifrado o agente reconhece o serviço pelo endereço. Em redes de distribuição
   compartilhadas isso vira *aviso*, não alerta.
3. Conta de administrador derruba o agente (com alerta e volta automática, não em silêncio).
4. Sem captura de tela neste agente.
5. O "cabo puxado" da banca é um repetidor que para de repassar; o cabo de verdade, o pendrive, o
   celular por USB e a faixa na tela precisam de uma máquina física.

## O que falta

1. **Rodar a banca em Windows.** Enviar o commit do workflow (`.github/workflows/banca.yml`) com um
   token que tenha o escopo `workflow`, ou rodar `bench/banca/banca.py` num Windows 10/11 como
   administrador. É esperado que a primeira rodada reprove casos: o código de ETW, do auxiliar e
   do serviço nunca executou em Windows.
2. Corrigir o que a banca reprovar e repetir até fechar.
3. Medir o consumo no Windows, com e sem rede saturada.
4. Testar num PC do laboratório com conta de domínio (matrícula) e os casos físicos.
5. Atualizar `docs/instalacao.md` e os scripts de `instalacao/windows` para o agente novo
   (`atalaia-agente.exe instalar --codigo ...`).
6. Um teste antigo do protótipo Python (`test_programa_que_se_passa_pelo_auxiliar_e_recusado`) já
   falhava na `develop` antes deste trabalho, neste ambiente (Python 3.14).
