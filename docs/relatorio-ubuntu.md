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
| Windows | Agente (com os testes), app do aluno, painel, instalador, SUAP, central e núcleo compilam para `x86_64-pc-windows-msvc` sem aviso (`cargo xwin check`) |

## Catálogo de proibidos e exceções do navegador no Ubuntu

O catálogo de proibidos e as exceções de navegação (buscadores, captcha, login, CDNs, certificados)
chegaram ao agente junto do painel. O que no Windows foi ajustado a partir do relatório real de
uma avaliação (falsos críticos) tem agora o equivalente no Linux, com teste:

| No Windows | No Ubuntu |
|---|---|
| Página "bloqueado pelo Atalaia" liberada em `file:///C:/Program%20Files/Atalaia/` | Liberada em `file:///opt/atalaia/`; o `.deb` instala `bloqueado.html` ali, e a instalação pelo script também a grava |
| Placa com fio Realtek lida como "internet do celular" | Os drivers `cdc_ether` e `cdc_ncm` servem celulares e também adaptadores USB com fio e docks USB-C: o nome do aparelho USB desempata ("USB 10/100/1000 LAN", "Dock Ethernet" é placa de rede; "Android", "Pixel", "SAMSUNG" é celular) |
| `wslservice.exe` lido como máquina virtual aberta | Ferramentas de convidado (open-vm-tools, VirtualBox, `qemu-ga`, spice) e o `zed` do ZFS, homônimo do editor Zed, não contam; só valem em `/usr`, onde o estudante não escreve |
| Programas de fundo do Windows (Widgets, WebView2) falando com sites fora da lista | Serviços de fundo da sessão do GNOME e do Ubuntu (`gnome-shell`, `gnome-software`, `snap-store`, `gsd-*`, `evolution-*`, `tracker-*`, contas on-line) contam como do sistema; avaliações da loja, firmware e pacotes (`odrs.gnome.org`, `fwupd.org`, `launchpadcontent.net`, `snapcraftcontent.com`) entram na lista de infraestrutura |
| Site fora da lista, anúncio e telemetria como crítico | O mesmo critério do Windows: crítico só para IA, mensagens, acesso remoto, máquina virtual, VPN e proxy; o resto é alerta |
| "gemini" no título de uma página de busca como crítico | Também alerta no Linux, para Firefox e Chrome |

## Consumo do núcleo (release, 30 s de avaliação)

Medição de 29/11, depois do catálogo e das exceções:

| Situação | CPU | Memória residente | Memória privada |
|---|---|---|---|
| Máquina parada | 0,43 % | 6 MiB | 1 MiB |
| Download e 20 acessos HTTPS | 0,50 % | 6 MiB | 1 MiB |

Por thread, na máquina parada: rede 0,17 %, extensões 0,07 %, processos 0,03 %, IA local 0,03 %. A
rede trata o tráfego de fundo da máquina de desenvolvimento (navegador e programas abertos de quem
rodou o teste); num computador de laboratório parado durante a prova esse tráfego quase não
existe. O download em si não custa nada ao agente: o filtro no kernel descarta os pacotes que
chegam sem copiá-los.

A medição anterior (28/11) deu 0,7 % parado e 0,9 % com tráfego. Antes de duas otimizações, o
mesmo teste com tráfego dava 2,3 %: a IA local lia os descritores de todos os processos a cada 3 s
(agora só quando aparece uma porta nova em escuta) e a rede procurava o dono de cada nome repetido
(agora uma vez a cada 10 s por site).

## Pacotes `.deb`

`instalacao/linux/deb/montar-deb.sh` monta os dois pacotes; o conteúdo foi conferido (arquivos,
donos, permissões, `control`, `postinst` e `prerm`): o do agente leva `atalaia-agente`,
`atalaia-aluno`, `atalaia-instalador` e `bloqueado.html` em `/opt/atalaia`, os atalhos em
`/usr/bin` e o "Instalador do Atalaia" no menu; o do painel, o painel e o atalho.

Os executáveis dos pacotes têm de sair da integração contínua, no Ubuntu 22.04. Compilados numa
distribuição mais nova, o painel, o app do aluno e o instalador exigem o glibc 2.43, só pelas
funções de matemática (`acosf`, `atan2f`, `log10f`), e não abrem no Ubuntu 24.04 (2.39). Os
pacotes de teste de 28/11 tinham esse defeito. A montagem agora confere a versão exigida por cada
executável e para quando passa da 2.35 (`ATALAIA_DEB_SO_CONFERIR=1` monta assim mesmo, só para
conferir o conteúdo). O agente não tem o problema: o que ele exige do glibc é da 2.34 para baixo
(o resto é opcional), e roda do Ubuntu 22.04 em diante.

## Falta

O roteiro B (Ubuntu 24.04 com GDM numa VM) não foi executado nesta rodada: as VMs ficaram
desligadas, e os testes foram só no terminal da máquina de desenvolvimento. Ficaram de fora,
item por item:

- B1 e B2: `apt install` do `.deb` e o Instalador do Atalaia com a chave no pendrive, com e sem
  chave, com senha certa, errada e cancelada no `pkexec`;
- B3: sessão X11 (Ubuntu on Xorg) no GDM depois do reinício;
- B4 e B5: o PC 20 no painel junto do PC 07 e o app do aluno aberto pelo núcleo na sessão do
  estudante (o app do aluno numa tela X11 já passa no teste como root);
- B6: programa proibido renomeado e o bloqueio ativo fechando (o aviso do kernel já passa no teste);
- B7 e B10: política no Firefox em snap e no Chrome com o navegador aberto, a página de bloqueio
  liberada e `about:policies` vazio no fim (gravar e desfazer já passam em pasta temporária);
- B8: captura de tela pelo painel, janela em foco, mensagem do professor e bloqueio de tela numa
  sessão GNOME de verdade (a captura já passa no Xvfb);
- B9: tentativas de burla (`pkill` do app, `systemctl stop` sem senha, vigia, pendrive, DNS pelo
  terminal) numa sessão de estudante;
- B11: `apt remove` devolvendo serviços, dados, política e GDM;
- B12: aviso de sessão Wayland com `--manter-wayland`;
- C1: consumo do núcleo dentro da VM.

Também falta a política dos navegadores no Windows numa VM fora de domínio (Chrome e Edge com o
navegador aberto).
