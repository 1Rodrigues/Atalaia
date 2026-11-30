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

## Roteiro B nas VMs Ubuntu 24.04 (29 e 30/11)

Duas VMs Ubuntu 24.04 com GNOME na mesma rede: a mesa do professor (`lab1-mesa`, 10.10.0.1) e o
computador de aluno LAB01-PC20 (10.10.0.20). Pacotes `.deb` 0.4.2 montados num contêiner Ubuntu
22.04 e levados no pendrive. Primeiro um ensaio item por item (29/11) e depois a passada completa,
gravada em vídeo (30/11).

| Item | Resultado |
|---|---|
| B1 mesa | `apt install` do `atalaia-painel` pelo pendrive; `pkexec atalaia-painel --preparar-mesa --laboratorio LAB01 --professor professor --chave-em <pendrive>` pede a senha do técnico e grava a chave do laboratório no pendrive |
| B1 aluno | `apt install` do `atalaia-agente`; o Instalador do Atalaia acha a chave no pendrive, mostra a planta, o técnico escolhe o PC 20 e o `pkexec` pede a senha; o PC 20 aparece na planta da mesa em segundos |
| B2 | Sem chave: "Nenhuma chave" e Instalar desligado; senha errada: o `pkexec` pede de novo; Cancelar: "A instalação foi cancelada na pergunta da senha" |
| B3 | Depois do reinício, o GDM abre a sessão em X11 (`loginctl`: `Type=x11`) |
| B4 e B5 | Iniciar avaliação abre o app do aluno sozinho na sessão da aluna: matrícula, "Você é Maria Clara Souza?", Sou eu, Estou ciente, pílula "Monitorado"; painel com presença 1 de 1 |
| B6 | Cópia de um programa chamada `ollama`: "Abriu assistente de IA: ollama" (crítico), encerrada na hora |
| B7 | `chatgpt.com` no Firefox (snap): "Página bloqueada" da política e "Acessou serviço de IA: chatgpt.com (pelo firefox)" (crítico); no Chrome, "a organização não permite" |
| B8 | Captura de tela pedida pelo painel chega em segundos; mensagem e bloqueio de tela funcionam |
| B9 | `systemctl stop atalaia-agente` pela aluna pede a senha do técnico e falha; `pkill atalaia-aluno`: "App do aluno parou de responder" (crítico) e o app volta; pendrive: "Conectou pendrive" (crítico); cabo de rede fora: "Sem sinal" (crítico), "Rede desligada" e, de volta, "Voltou a responder após 31 s fora do ar" |
| B10 | Encerrar: o app do aluno fecha e a política do Firefox e do Chrome sai (`/etc/firefox/policies` e `/etc/opt/chrome/policies/managed` sem nada do Atalaia) |
| Relatório | 30 ocorrências, 7 críticas, registro íntegro (hash conferido); PDF salvo em `Documentos/Atalaia` da conta do professor |
| B11 | `apt remove` com a avaliação em andamento devolve serviços, `/opt/atalaia`, dados, política e o GDM |
| B12 | Com o Wayland mantido, o painel mostra o aviso "Sessão gráfica Wayland" e o app do aluno abre (XWayland) |
| C1 | Núcleo durante a avaliação: 0,38 % de CPU em 60 s e 4,8 MiB residentes; depois do fim, 5,6 MiB |

Achados corrigidos durante o roteiro: a central da mesa ficou só para o root e o grupo `atalaia`;
o instalador no Ubuntu falava do UAC e do `Atalaia-Setup.exe`; o app do aluno herdava os sinais
bloqueados do núcleo e não fechava com o `kill` comum; a telemetria e a atualização dos navegadores
viravam "site fora da lista"; a página inicial do Firefox abria conexões sozinha com atalhos e
patrocinados (Amazon, YouTube, Reddit...), que viravam alertas de sites que a aluna não acessou.
Agora a política desliga os atalhos, os patrocinados e a previsão de rede durante a prova, e os
serviços de fundo do Firefox (codec, relé de privacidade, CDN e complementos) contam como
infraestrutura.

Observações do ambiente, não do Atalaia: cada `ssh` do técnico na VM aparece como "Sessão remota
aberta" (crítico, correto); o CD de configuração da VM aparece como armazenamento já conectado e a
VM como máquina virtual (alerta). No Ubuntu 24.04 uma conta só com dígitos (a matrícula) não abre
sessão gráfica (o systemd recusa o nome): a conta da aluna é `aluno`, e ela digita a matrícula no app.

## Falta

- Conferir em máquinas físicas do laboratório e com o SUAP.
- Política dos navegadores no Windows numa VM fora de domínio (Chrome e Edge com o navegador aberto).
