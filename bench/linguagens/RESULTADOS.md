# O mesmo detector em 9 linguagens, medido

Mesmo detector em todas as versões (código em `python/`, `node/`, `java/`, `csharp/`, `go/`, `c/` e
`rust/`): a cada ronda lê nome, executável e linha de comando dos processos em `/proc`, confere
com a lista, calcula o SHA-256 do executável de processo novo (com cache) e procura portas de
IA local em escuta.

As versões **só processo novo** só abrem os detalhes de PIDs que apareceram desde a ronda
anterior. No Linux elas não percebem um processo que troca de programa sem trocar de PID (`exec`);
no Windows esse caso não existe, porque todo programa novo ganha PID novo.

Para refazer: `python bench/linguagens/rodar.py` e depois `python bench/linguagens/relatorio.py`.

**Máquina:** 11th Gen Intel(R) Core(TM) i7-1165G7 @ 2.80GHz, 8 núcleos, Linux 7.3.0-4-cachyos, 425 processos (com carga: 917). Python 3.13.15, Go go1.27.1-X:nodwarf5, Rust 1.99.1.

## CPU, memória e o que precisa instalar

| Versão | CPU, ronda a cada 1 s | CPU, ronda a cada 100 ms | CPU 1 s com +500 processos | Memória (RSS) | Programa | Precisa instalar |
|---|---|---|---|---|---|---|
| Python puro (lê /proc) | 0,60 % | 5,2 % | 1,25 % | 18,3 MB | 0,02 MB | Python (agente empacotado hoje: 47 MB) |
| Python + psutil (como o protótipo) | 5,15 % | 34,6 % | 8,95 % | 22,4 MB | 0,02 MB | Python (agente empacotado hoje: 47 MB) |
| Python + psutil, só processo novo | 0,20 % | 2,4 % | 0,25 % | 20,0 MB | 0,02 MB | Python (agente empacotado hoje: 47 MB) |
| JavaScript (Node.js) | 0,60 % | 5,2 % | 1,05 % | 60,4 MB | 0,01 MB | Node.js (55 MB) |
| Java | 3,35 % | 10,8 % | 4,00 % | 76,7 MB | 0,01 MB | Java (JRE mínimo ~50 MB; JDK 607 MB) |
| C# (.NET, com runtime) | 1,00 % | 6,8 % | 1,45 % | 50,7 MB | 0,12 MB | .NET (74 MB) |
| C# (.NET AOT, nativo) | 0,55 % | 5,9 % | 1,00 % | 14,9 MB | 1,69 MB | nada |
| Go | 0,55 % | 4,7 % | 1,00 % | 12,1 MB | 2,95 MB | nada |
| C | 0,50 % | 4,2 % | 0,60 % | 6,7 MB | 0,03 MB | libcrypto (OpenSSL) |
| Rust | 0,45 % | 3,7 % | 0,70 % | 2,8 MB | 0,40 MB | nada |
| Rust, só processo novo | 0,15 % | 1,7 % | 0,20 % | 2,8 MB | 0,40 MB | nada |

CPU em % de **um** núcleo. "Programa" é só o código do projeto (script ou executável).

## Custo de cada ronda

| Versão | Ronda normal (mediana) | p95 | Com +500 processos | Primeira ronda (hash de tudo) |
|---|---|---|---|---|
| Python puro (lê /proc) | 6,5 ms | 7,9 ms | 10,5 ms | 2821 ms |
| Python + psutil (como o protótipo) | 56,5 ms | 65,0 ms | 99,3 ms | 1623 ms |
| Python + psutil, só processo novo | 1,9 ms | 2,3 ms | 2,2 ms | 1906 ms |
| JavaScript (Node.js) | 5,6 ms | 6,6 ms | 8,6 ms | 1691 ms |
| Java | 6,0 ms | 11,3 ms | 10,8 ms | 2043 ms |
| C# (.NET, com runtime) | 7,1 ms | 11,7 ms | 11,4 ms | 2217 ms |
| C# (.NET AOT, nativo) | 6,2 ms | 7,4 ms | 9,8 ms | 2007 ms |
| Go | 4,3 ms | 6,0 ms | 9,5 ms | 1677 ms |
| C | 2,7 ms | 3,4 ms | 6,7 ms | 1679 ms |
| Rust | 4,0 ms | 6,0 ms | 6,9 ms | 2333 ms |
| Rust, só processo novo | 1,6 ms | 1,8 ms | 1,8 ms | 1741 ms |

## Ronda mais rápida = alerta mais rápido, mas quanto custa?

| Versão | 100 ms | 250 ms | 500 ms | 1 s | 2 s |
|---|---|---|---|---|---|
| Python puro (lê /proc) | 5,2 % | 2,3 % | 1,2 % | 0,60 % | 0,30 % |
| Python + psutil, só processo novo | 2,4 % | 0,8 % | 0,4 % | 0,20 % | 0,00 % |
| Rust | 3,7 % | 1,6 % | 0,9 % | 0,45 % | 0,10 % |
| Rust, só processo novo | 1,7 % | 0,7 % | 0,4 % | 0,15 % | 0,10 % |

Pior caso do alerta ≈ o intervalo da ronda; mediana ≈ metade dele.

## Tempo até o alerta (ronda a cada 1 s)

| Versão | Programa da lista | Programa renomeado (hash) | Porta de IA local |
|---|---|---|---|
| Python puro (lê /proc) | 418 ms (máx. 1069) · 10/10 | 613 ms (máx. 882) · 10/10 | 669 ms (máx. 974) · 10/10 |
| Python + psutil (como o protótipo) | 1053 ms (máx. 1289) · 10/10 | 698 ms (máx. 981) · 10/10 | 390 ms (máx. 1070) · 10/10 |
| Python + psutil, só processo novo | 601 ms (máx. 887) · 10/10 | 380 ms (máx. 876) · 10/10 | 377 ms (máx. 990) · 10/10 |
| JavaScript (Node.js) | 525 ms (máx. 1002) · 10/10 | 728 ms (máx. 1112) · 10/10 | 596 ms (máx. 937) · 10/10 |
| Java | 359 ms (máx. 875) · 10/10 | 788 ms (máx. 1002) · 10/10 | 371 ms (máx. 962) · 10/10 |
| C# (.NET, com runtime) | 653 ms (máx. 966) · 10/10 | 489 ms (máx. 992) · 10/10 | 781 ms (máx. 1007) · 10/10 |
| C# (.NET AOT, nativo) | 338 ms (máx. 926) · 10/10 | 214 ms (máx. 902) · 10/10 | 431 ms (máx. 822) · 10/10 |
| Go | 512 ms (máx. 833) · 10/10 | 493 ms (máx. 881) · 10/10 | 471 ms (máx. 839) · 10/10 |
| C | 361 ms (máx. 866) · 10/10 | 586 ms (máx. 1003) · 10/10 | 305 ms (máx. 956) · 10/10 |
| Rust | 431 ms (máx. 824) · 10/10 | 760 ms (máx. 974) · 10/10 | 467 ms (máx. 938) · 10/10 |
| Rust, só processo novo | 346 ms (máx. 946) · 10/10 | 676 ms (máx. 938) · 10/10 | 563 ms (máx. 958) · 10/10 |

Mediana e máximo do instante em que a burla começou até a linha do alerta; `x/y` = quantas
tentativas foram pegas.

## Limites deste teste

- **Só Linux, e o laboratório é Windows.** Para medir no Windows: `bench/windows/` (kit pronto).
- Rodou como usuário comum: o hash só alcança executáveis do próprio usuário.
- É o núcleo do detector, não o agente inteiro (sem rede com o painel, sem extensões, sem USB).
- Java e C# com JIT esquentam com o tempo; a primeira ronda deles é mais lenta que a mediana.
