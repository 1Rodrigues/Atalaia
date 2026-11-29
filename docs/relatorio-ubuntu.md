# Relatório: suporte ao Ubuntu e política dos navegadores

Resultado dos testes do agente no Linux, feitos numa máquina de desenvolvimento (CachyOS, kernel
7.3) com o agente em release, como root, contra a central de verdade. O teste é
`crates/central/tests/agente_ubuntu.rs` e roda também na integração contínua, num Ubuntu 22.04.

## O que foi conferido

| Item | Resultado |
|---|---|
| Programa proibido aberto durante a prova | Visto pelo aviso do kernel (proc connector) em 0 a 1 ms |
| Consulta de nome a site proibido (UDP ao 127.0.0.53, como o glibc do Ubuntu) | Capturada pelo filtro BPF; vira `site_bloqueado` |
| Nome do site no TLS (SNI) de uma conexão real (`curl https://example.com`) | Capturado, com o programa dono (`curl`) achado pela porta |
| App do aluno numa tela X11 (Xvfb) | Conecta no canal, o núcleo confere o executável; captura de tela em JPEG pedida pela central |
| Política dos navegadores | Grava e desfaz sem rastro; política da TI no Firefox devolvida byte a byte; arquivo da TI no Chrome intocado (testes em pasta temporária) |
| Windows | Agente, app do aluno, painel e instalador compilam para `x86_64-pc-windows-msvc` sem aviso (os testes do workspace rodaram no Linux; falta a VM, abaixo) |

## Consumo do núcleo (release, 30 s de avaliação)

| Situação | CPU | Memória residente | Memória privada |
|---|---|---|---|
| Máquina parada | 0,7 % | 6 MiB | 2 MiB |
| Download de 200 MB e 20 acessos HTTPS | 0,9 % | 5 MiB | 1 MiB |

Na máquina parada, a maior parte (0,4 %) é a thread de rede tratando o tráfego de fundo da máquina
de desenvolvimento (navegador e programas abertos de quem rodou o teste); num computador de
laboratório parado durante a prova esse tráfego quase não existe. O download em si não custa nada
ao agente: o filtro no kernel descarta os pacotes que chegam sem copiá-los.

Antes de duas otimizações, o mesmo teste com tráfego dava 2,3 %: a IA local lia os descritores de
todos os processos a cada 3 s (agora só quando aparece uma porta nova em escuta) e a rede procurava
o dono de cada nome repetido (agora uma vez a cada 10 s por site).

## Falta

- Instalar o `.deb` numa VM Ubuntu 24.04 com GDM: sessão X11 depois do login, app do aluno aberto
  pelo núcleo na sessão do estudante, política no Firefox em snap e no Chrome, `apt remove`.
- Política dos navegadores no Windows numa VM fora de domínio (Chrome e Edge com o navegador aberto).
