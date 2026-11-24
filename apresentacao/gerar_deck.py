# Gera os arquivos do deck (um <section> por slide) em /home/claude/atalaia-deck/project
import json, datetime, pathlib
RAIZ = pathlib.Path("/home/claude/atalaia-deck/project")
SEC = "background:linear-gradient(180deg,#4b83be 0%,#3a6ea5 55%,#2e5d90 100%);color:#1a1a1a;font-family:Tahoma, Verdana, sans-serif"
TIT = "font-family:'Trebuchet MS', Tahoma, sans-serif"
IMG_SALA, IMG_MAQ, IMG_REL = "/_blob/6b25e04c3a93efe73c75d17aed68f796", "/_blob/4b8ffd94d2292a288f762957c197d81a", "/_blob/191e206d245b8a87f4610c1fb90b7266"
ORDEM = ["capa", "problema", "proposta", "painel", "deteccao", "rede", "robustez", "registro", "privacidade", "provas", "limites", "demo", "fim"]

def barra(sid, rotulo):
    n = ORDEM.index(sid) + 1
    return (f'<div style="position:absolute;left:0;bottom:0;width:1920px;height:60px;display:flex;align-items:center;gap:20px;'
            f'background:linear-gradient(180deg,#4a94f5 0%,#2562de 14%,#2259d0 86%,#1a43a8 100%)">'
            f'<p style="{TIT};font-size:28px;font-weight:700;font-style:italic;color:#ffffff;padding:8px 32px 8px 24px;border-radius:0 18px 18px 0;'
            f'background:linear-gradient(180deg,#5cc35c 0%,#2f9a3a 60%,#237a2c 100%);text-shadow:1px 1px 2px #14501c">Atalaia</p>'
            f'<p style="font-size:24px;color:#ffffff;padding:6px 22px;border-radius:4px;background:#1c4bb8;border:1px solid #103a9a">{rotulo}</p>'
            f'<div style="flex:1"></div>'
            f'<p style="font-size:24px;color:#ffffff;padding:16px 28px;background:#1293e8;border-left:2px solid #0d5fc0">{n} / {len(ORDEM)}</p></div>')

def titulo(texto):
    return (f'<h2 style="position:absolute;left:128px;top:84px;width:1664px;{TIT};font-size:72px;font-weight:700;color:#ffffff;'
            f'line-height:1.1;text-shadow:3px 3px 0 #1d3f6b">{texto}</h2>')

def janela(left, top, width, nome, corpo, build="", pad="28px 32px", fundo="#ece9d8", extra=""):
    b = f' data-build-in="{build}"' if build else ""
    return (f'<div{b} style="position:absolute;left:{left}px;top:{top}px;width:{width}px;display:flex;flex-direction:column;overflow:hidden;'
            f'background:{fundo};border:3px solid #0a4fd8;border-radius:12px 12px 4px 4px;box-shadow:8px 12px 28px rgba(0,0,0,0.45){extra}">'
            f'<div style="display:flex;align-items:center;justify-content:space-between;padding:8px 10px 8px 18px;'
            f'background:linear-gradient(180deg,#3a93ff 0%,#0058ee 14%,#0050ee 70%,#0a5cff 100%)">'
            f'<p style="{TIT};font-size:24px;font-weight:700;color:#ffffff;text-shadow:1px 1px 0 #0b2f9a;white-space:nowrap">{nome}</p>'
            f'<p style="font-size:24px;font-weight:700;color:#ffffff;background:#d9482f;padding:0 12px;border-radius:5px;border:2px solid #ffffff;line-height:1.3">×</p></div>'
            f'<div style="display:flex;flex-direction:column;gap:18px;padding:{pad}">{corpo}</div></div>')

def erro(left, top, texto, ordem):
    corpo = (f'<div style="display:flex;gap:28px;align-items:center">'
             f'<p style="width:72px;height:72px;border-radius:50%;background:#d6281e;border:3px solid #8a0f08;color:#ffffff;font-size:44px;font-weight:700;text-align:center;line-height:66px">×</p>'
             f'<p style="flex:1;font-size:32px;line-height:1.3">{texto}</p></div>'
             f'<div style="display:flex;justify-content:center"><p style="font-size:24px;padding:6px 56px;background:#f7f5ee;border:2px solid #003c74;border-radius:5px">OK</p></div>')
    return janela(left, top, 760, "Avaliação prática — Laboratório de Informática", corpo, build=f"pop {ordem}")

def nota(left, top, width, texto, ordem, anim="rise"):
    return (f'<p data-build-in="{anim} {ordem}" style="position:absolute;left:{left}px;top:{top}px;width:{width}px;font-size:32px;line-height:1.3;'
            f'padding:22px 26px;background:#ffffe1;border:2px solid #1a1a1a;border-radius:12px;box-shadow:5px 6px 12px rgba(0,0,0,0.35)">{texto}</p>')

def frase(top, texto, build=""):
    b = f' data-build-in="{build}"' if build else ""
    return (f'<p{b} style="position:absolute;left:128px;top:{top}px;width:1664px;font-size:44px;line-height:1.25;color:#ffffff;'
            f'text-shadow:2px 2px 0 #1d3f6b">{texto}</p>')

def secao(sid, rotulo, miolo, notas, transicao="push"):
    html = f'<section id="{sid}" data-transition="{transicao}" style="{SEC}">\n{miolo}\n{barra(sid, rotulo)}\n<aside>{notas}</aside>\n</section>\n'
    (RAIZ / "slides" / f"{sid}.html").write_text(html, encoding="utf-8")
    return len(html)

BASE_EMBED = "body{margin:0;overflow:hidden;font:24px Tahoma,Verdana,sans-serif;color:#1a1a1a}*{box-sizing:border-box}"
def embed(left, top, w, h, css, corpo):
    pagina = f"<style>{BASE_EMBED}{css}</style>{corpo}"
    assert len(pagina.encode()) < 15500, len(pagina.encode())
    return f'<x-embed style="position:absolute;left:{left}px;top:{top}px;width:{w}px;height:{h}px">{pagina}</x-embed>'

# ---------------------------------------------------------------- embeds
E_BARRA = embed(419, 706, 1082, 40,
    ".t{height:36px;border:3px solid #5a5a5a;border-radius:8px;background:#fff;overflow:hidden;position:relative}"
    ".b{position:absolute;top:5px;height:20px;width:150px;display:flex;gap:6px;animation:m 2.4s linear infinite}"
    ".b i{flex:1;background:linear-gradient(#8fe07a,#2a9d4a)}@keyframes m{from{left:-160px}to{left:1082px}}",
    '<div class="t"><div class="b"><i></i><i></i><i></i></div></div>')

E_ARQ = embed(128, 236, 1664, 600,
    ".pc{position:absolute;left:30px;width:400px;height:150px;background:#ece9d8;border:3px solid #0a4fd8;border-radius:10px;padding:18px 20px 0 150px;box-shadow:6px 8px 18px rgba(0,0,0,.4)}"
    ".pc b{display:block;font-size:30px}.m{position:absolute;left:28px;top:26px;width:96px;height:68px;border:4px solid #333;border-radius:6px;background:#2a9d4a}"
    ".m:after{content:'';position:absolute;left:30px;top:68px;width:28px;height:16px;background:#999;border:3px solid #333}"
    ".al .m{animation:tela 7s infinite}"
    ".w{position:absolute;left:1130px;top:90px;width:504px;background:#ece9d8;border:3px solid #0a4fd8;border-radius:12px 12px 4px 4px;overflow:hidden;box-shadow:6px 8px 18px rgba(0,0,0,.4)}"
    ".w h1{margin:0;font:700 26px 'Trebuchet MS',Tahoma,sans-serif;color:#fff;padding:10px 16px;background:linear-gradient(#3a93ff,#0058ee 20%,#0050ee)}"
    ".r{display:flex;align-items:center;gap:14px;padding:16px 20px;font-size:28px;border-bottom:1px solid #cfcab5;background:#fff}"
    ".d{width:22px;height:22px;border-radius:50%;background:#2a9d4a;border:2px solid #333}"
    ".r2{animation:linha 7s infinite}.r2 .d{animation:tela 7s infinite}.tx{position:relative}.r2 u{text-decoration:none;animation:txt 7s infinite}.r2 s{text-decoration:none;position:absolute;left:0;top:0;white-space:nowrap;animation:txt2 7s infinite}"
    "svg{position:absolute;left:0;top:0}"
    ".p{position:absolute;left:430px;width:22px;height:22px;border-radius:5px;background:#ffd21f;border:2px solid #333}"
    ".p1{top:94px;animation:a 3.5s linear infinite}.p2{top:284px;animation:b 7s linear infinite}.p3{top:474px;animation:c 3.5s linear infinite 1.2s}"
    ".lg{position:absolute;left:560px;top:20px;font-size:26px;color:#fff;background:#1c4bb8;padding:6px 18px;border-radius:6px}"
    "@keyframes a{from{transform:translate(0,0)}to{transform:translate(690px,196px)}}"
    "@keyframes c{from{transform:translate(0,0)}to{transform:translate(690px,-184px)}}"
    "@keyframes b{0%,38%{transform:translate(0,0);background:#ffd21f;opacity:0}40%{opacity:1;background:#d6281e}58%{transform:translate(690px,6px);opacity:1;background:#d6281e}60%,100%{transform:translate(690px,6px);opacity:0}}"
    "@keyframes tela{0%,36%{background:#2a9d4a}40%,92%{background:#d6281e}100%{background:#2a9d4a}}"
    "@keyframes linha{0%,58%{background:#fff}60%,92%{background:#ffffe1}100%{background:#fff}}"
    "@keyframes txt{0%,58%{opacity:1}60%,92%{opacity:0}100%{opacity:1}}@keyframes txt2{0%,58%{opacity:0}60%,92%{opacity:1}100%{opacity:0}}",
    '<svg width="1664" height="600"><g stroke="#fff" stroke-width="4" stroke-dasharray="10 10" fill="none"><path d="M430 105L1130 300"/><path d="M430 295L1130 300"/><path d="M430 485L1130 300"/></g></svg>'
    '<div class="lg">rede local · conexão cifrada (TLS)</div>'
    '<div class="pc" style="top:30px"><i class="m"></i><b>Máquina 1</b>agente</div>'
    '<div class="pc al" style="top:220px"><i class="m"></i><b>Máquina 2</b>agente</div>'
    '<div class="pc" style="top:410px"><i class="m"></i><b>Máquina N</b>agente</div>'
    '<i class="p p1"></i><i class="p p2"></i><i class="p p3"></i>'
    '<div class="w"><h1>Painel do professor</h1><div class="r"><i class="d"></i>Máquina 1 — normal</div>'
    '<div class="r r2"><i class="d"></i><span class="tx"><s><b>Máquina 2 — ALERTA</b></s><u>Máquina 2 — normal</u></span></div>'
    '<div class="r"><i class="d"></i>Máquina N — normal</div>'
    '<div class="r" style="font-size:24px;background:#ece9d8">registro · alertas · relatório</div></div>')

LINHAS = [("09:14:02", "LAB-07", "Abriu navegador: firefox"), ("09:14:05", "LAB-07", "Tentou acessar serviço de IA: chatgpt.com"),
          ("09:21:40", "LAB-12", "Extensão de IA instalada: GitHub Copilot"), ("09:33:18", "LAB-03", "Agente encerrado à força — reiniciado"),
          ("09:41:52", "LAB-19", "Rede da máquina desconectada"), ("09:47:09", "LAB-05", "Armazenamento removível conectado")]
css_l = (".w{width:1000px;height:640px;background:#ece9d8;border:3px solid #0a4fd8;border-radius:12px 12px 4px 4px;overflow:hidden}"
         ".w h1{margin:0;font:700 26px 'Trebuchet MS',Tahoma,sans-serif;color:#fff;padding:10px 16px;background:linear-gradient(#3a93ff,#0058ee 20%,#0050ee)}"
         ".l{margin:14px;height:556px;background:#fff;border:2px solid #7f9db9}"
         ".h,.r{display:grid;grid-template-columns:54px 140px 130px 1fr;align-items:center;padding:0 10px}"
         ".h{height:44px;background:linear-gradient(#fff,#ebeadb 80%,#cbc7b8);border-bottom:2px solid #a5a295}"
         ".r{height:82px;border-bottom:1px solid #eceadd;font-weight:700;opacity:0;animation:14s infinite}"
         ".x{width:30px;height:30px;border-radius:50%;background:#d6281e;border:2px solid #8a0f08;color:#fff;font-size:22px;line-height:24px;text-align:center}")
for i in range(6):
    p = 4 + i * 12
    css_l += f".r{i}{{animation-name:k{i}}}@keyframes k{i}{{0%,{p-1}%{{opacity:0;background:#ffffa8;transform:translateY(-14px)}}{p+2}%{{opacity:1;background:#ffffa8;transform:none}}{p+10}%,95%{{opacity:1;background:#fff}}100%{{opacity:0}}}}"
E_LOG = embed(128, 236, 1000, 640, css_l,
    '<div class="w"><h1>Ocorrências — ao vivo</h1><div class="l"><div class="h"><span></span><span>Hora</span><span>Máquina</span><span>Ocorrência</span></div>'
    + "".join(f'<div class="r r{i}"><i class="x">×</i><span>{h}</span><span>{m}</span><span>{t}</span></div>' for i, (h, m, t) in enumerate(LINHAS))
    + '</div></div>')

E_VIGIA = embed(128, 236, 1664, 590,
    ".c{position:absolute;top:40px;width:440px;height:210px;background:#ece9d8;border:3px solid #0a4fd8;border-radius:12px 12px 4px 4px;overflow:hidden;box-shadow:6px 8px 18px rgba(0,0,0,.4)}"
    ".c h1{margin:0;font:700 28px 'Trebuchet MS',Tahoma,sans-serif;color:#fff;padding:10px 16px;background:linear-gradient(#3a93ff,#0058ee 20%,#0050ee)}"
    ".c p{margin:18px 20px 0;font-size:26px;line-height:1.3}"
    ".n{left:110px;animation:nuc 12s infinite}.v{left:1114px}"
    ".k{position:absolute;left:110px;top:40px;width:440px;height:210px;background:#d6281e;border:3px solid #8a0f08;color:#fff;font:700 44px 'Courier New',monospace;text-align:center;line-height:210px;border-radius:12px;opacity:0;animation:kill 12s infinite}"
    ".f{position:absolute;left:560px;width:544px;height:6px;background:repeating-linear-gradient(90deg,#fff 0 12px,transparent 12px 24px)}"
    ".q{position:absolute;width:26px;height:26px;border-radius:50%;background:#7fe07a;border:3px solid #1c6b33}"
    ".q1{left:560px;top:98px;animation:ir 1.6s linear infinite}.q2{left:1078px;top:168px;animation:vir 1.6s linear infinite .8s}"
    ".g{position:absolute;left:0;top:0;width:1664px;height:260px;animation:pulsos 12s infinite}"
    ".t{position:absolute;left:632px;top:24px;font-size:26px;color:#fff;background:#1c4bb8;padding:6px 18px;border-radius:6px}"
    ".s{position:absolute;left:600px;top:118px;width:470px;text-align:center;font:700 34px Tahoma,sans-serif;color:#1a1a1a;background:#ffffe1;border:3px solid #1a1a1a;border-radius:10px;padding:10px;opacity:0;animation:soc 12s infinite}"
    ".o{position:absolute;left:110px;top:300px;width:1444px;height:270px;background:#0c0c0c;border:3px solid #808080;padding:18px 26px;font:26px 'Courier New',monospace;color:#d8d8d8}"
    ".o div{opacity:0;line-height:1.75;animation:12s infinite}.o b{color:#ff6b5e}.o i{color:#7fe07a;font-style:normal}"
    ".o .o1{animation-name:l1}.o .o2{animation-name:l2}.o .o3{animation-name:l3}.o .o4{animation-name:l4}"
    "@keyframes ir{from{transform:translateX(0)}to{transform:translateX(518px)}}@keyframes vir{from{transform:translateX(0)}to{transform:translateX(-518px)}}"
    "@keyframes pulsos{0%,29%{opacity:1}31%,58%{opacity:0}62%,100%{opacity:1}}"
    "@keyframes kill{0%,29%{opacity:0}31%,52%{opacity:1}56%,100%{opacity:0}}"
    "@keyframes nuc{0%,56%{box-shadow:6px 8px 18px rgba(0,0,0,.4)}60%,70%{box-shadow:0 0 0 10px #7fe07a}78%,100%{box-shadow:6px 8px 18px rgba(0,0,0,.4)}}"
    "@keyframes soc{0%,38%{opacity:0}41%,55%{opacity:1}58%,100%{opacity:0}}"
    "@keyframes l1{0%,30%{opacity:0}32%,96%{opacity:1}100%{opacity:0}}@keyframes l2{0%,34%{opacity:0}36%,96%{opacity:1}100%{opacity:0}}"
    "@keyframes l3{0%,41%{opacity:0}43%,96%{opacity:1}100%{opacity:0}}@keyframes l4{0%,58%{opacity:0}60%,96%{opacity:1}100%{opacity:0}}",
    '<div class="g"><div class="f" style="top:108px"></div><div class="f" style="top:178px"></div><i class="q q1"></i><i class="q q2"></i><div class="t">um pulso por segundo, nos dois sentidos</div></div>'
    '<div class="c n"><h1>Núcleo</h1><p>monitora a máquina<br>e fala com o painel</p></div>'
    '<div class="c v"><h1>Vigia</h1><p>confere o núcleo<br>e o põe de pé</p></div>'
    '<div class="k">kill -9</div><div class="s">← reerguer o núcleo</div>'
    '<div class="o"><div class="o1">estudante  &gt; encerra o processo do agente</div>'
    '<div class="o2">painel     &gt; <b>ALERTA</b> conexão caiu de repente</div>'
    '<div class="o3">vigia      &gt; <b>ALERTA</b> núcleo encerrado à força — reiniciando</div>'
    '<div class="o4">painel     &gt; <i>voltou a responder após 1 s</i></div></div>')

# ---------------------------------------------------------------- slides
tam = {}
tam["capa"] = secao("capa", "I Desafio NADIC",
    janela(360, 170, 1200, "Atalaia — Painel do Professor",
        f'<h1 style="{TIT};font-size:120px;font-weight:700;color:#0a246a;line-height:1.05">Atalaia</h1>'
        '<p style="font-size:44px;line-height:1.25">Monitoramento de laboratórios de informática durante avaliações práticas</p>'
        '<p style="font-size:24px;color:#4a4a4a">I Desafio NADIC · IFRN, Campus Pau dos Ferros · ETAL 2026</p>'
        '<p style="font-size:24px;color:#4a4a4a">[nome do integrante 1] · [nome do integrante 2] · [nome do integrante 3]</p>'
        '<p style="font-size:24px">Iniciando monitoramento…</p><div style="height:64px"></div>',
        build="pop 1", pad="44px 56px 40px") + E_BARRA
    + nota(1290, 850, 500, "8 requisitos obrigatórios e 7 desejáveis implementados", 2, "pop"),
    "Abertura. Atalaia é a torre de onde o vigia observa: aqui a torre é o painel do professor, e cada computador tem um agente que avisa quando algo fora do combinado acontece. Apresentar os três integrantes.", "fade")

tam["problema"] = secao("problema", "O problema",
    titulo("O problema")
    + erro(128, 230, "Abriu o ChatGPT no navegador durante a prova.", 1)
    + erro(470, 350, "Ativou o Copilot dentro do VS Code.", 2)
    + erro(812, 470, "Encerrou o programa de monitoramento.", 3)
    + erro(1032, 590, "Tirou o cabo de rede da máquina.", 4)
    + frase(860, "Hoje o professor não vê nada disso enquanto acontece.", "fade 5").replace("width:1664px", "width:860px"),
    "São as quatro situações do item 2.3 do edital: programa ou plugin não autorizado, acesso a IA, tentativa de fechar o agente e máquina desconectada. O professor está sozinho com trinta máquinas e só descobre depois, se descobrir.")

tam["proposta"] = secao("proposta", "A proposta",
    titulo("A proposta") + E_ARQ
    + frase(856, "Um agente em cada computador. Um painel no professor. Tudo na rede local."),
    "Arquitetura. O agente é quem abre a conexão: as máquinas dos estudantes não precisam de nenhuma porta aberta. A conversa é cifrada e o agente só fala com o painel que tem o certificado do pareamento. O agente acha o painel sozinho por broadcast assinado. Fora de uma avaliação, o agente não observa nada.")

tam["painel"] = secao("painel", "O painel",
    titulo("O painel do professor")
    + f'<img src="{IMG_SALA}" alt="Tela do painel: máquinas da sala à esquerda, ocorrências ao vivo à direita" style="position:absolute;left:128px;top:226px;width:1180px;height:738px;object-fit:contain;border:3px solid #0a246a;border-radius:8px;box-shadow:8px 12px 28px rgba(0,0,0,0.45)">'
    + nota(1348, 240, 444, "Três situações: normal, em alerta, desconectada", 1)
    + nota(1348, 452, 444, "Ocorrências ao vivo, com som e balão de aviso", 2)
    + nota(1348, 664, 444, "Um clique: histórico, captura de tela, relatório", 3),
    "Esta é a tela real, com a sala simulada. A identidade visual é de um programa de Windows XP: qualquer professor reconhece janela, abas e barra de status. O motivo do alerta aparece no próprio ícone da máquina. As listas de bloqueio são editáveis em Regras, inclusive com a prova em andamento.")

chips = [("Programas", "por categoria, até dentro de node/python"), ("Rede", "nome do site e programa que acessou"),
         ("Editores", "extensões de IA instaladas ou em uso"), ("Ambiente", "USB, outro usuário, acesso remoto, VM"),
         ("O próprio agente", "encerrado, pausado, desinstalado")]
tam["deteccao"] = secao("deteccao", "Detecção",
    titulo("O que o agente detecta") + E_LOG
    + "".join(f'<div data-build-in="left {i+1}" style="position:absolute;left:1176px;top:{236 + i*130}px;width:616px;display:flex;flex-direction:column;gap:4px;'
              f'padding:16px 24px;background:#ece9d8;border:2px solid #0a246a;border-radius:8px;box-shadow:5px 6px 12px rgba(0,0,0,0.35)">'
              f'<h3 style="{TIT};font-size:32px;font-weight:700;color:#0a246a">{a}</h3><p style="font-size:24px;line-height:1.25">{b}</p></div>' for i, (a, b) in enumerate(chips)),
    "Cinco frentes. Cada ocorrência chega ao painel em cerca de um segundo, com hora, máquina, estudante e descrição. Se a rede cair, o agente guarda em disco e entrega depois com a hora em que aconteceu. Bloqueio ativo é opcional: além de registrar, encerra o programa.")

camadas = [("1", "Pergunta DNS", "“Qual é o endereço de chatgpt.com?” — o nome aparece antes mesmo de a página abrir."),
           ("2", "Início da conexão HTTPS", "O nome do site viaja em claro no primeiro pacote (SNI), mesmo com DNS cifrado."),
           ("3", "Tabela de conexões", "O sistema diz qual programa falou com qual endereço — pega até IP digitado à mão.")]
tam["rede"] = secao("rede", "Rede",
    titulo("Rede: três camadas que se cobrem")
    + "".join(janela(128 + i*564, 250, 536, f"Camada {n}",
              f'<h3 style="{TIT};font-size:44px;font-weight:700;color:#0a246a;line-height:1.1">{a}</h3><p style="font-size:32px;line-height:1.3">{b}</p>',
              build=f"rise {i+1}") for i, (n, a, b) in enumerate(camadas))
    + frase(830, "O carteiro lê só o envelope: o nome do site, nunca o conteúdo.", "fade 4"),
    "Aqui está a parte mais técnica. Não usamos proxy nem trocamos o DNS da máquina, porque o edital proíbe alterar configurações. O agente lê o cabeçalho dos pacotes que saem. Se o estudante esconder uma camada, a seguinte pega. E lemos só o nome do domínio: nada de URL, conteúdo ou senha.")

tam["robustez"] = secao("robustez", "Robustez",
    titulo("Difícil de derrubar em silêncio") + E_VIGIA
    + frase(850, "Encerrar, pausar ou desconectar: tudo vira alerta, com a hora certa."),
    "O agente são dois processos que se conferem a cada segundo, mais o gerenciador de serviços do sistema, mais o sinal de vida no painel. Sem conta de administrador o estudante nem consegue encerrar. Com administrador, consegue derrubar, mas não em silêncio. Cabo de rede: o painel acusa em sete segundos e o agente registra a queda em disco.")

def bloco(left, n, h_ant, h, cor="#ece9d8", borda="#0a246a", build=""):
    b = f' data-build-in="{build}"' if build else ""
    return (f'<div{b} style="position:absolute;left:{left}px;top:270px;width:372px;display:flex;flex-direction:column;gap:8px;padding:22px 24px;'
            f'background:{cor};border:3px solid {borda};border-radius:8px;box-shadow:5px 6px 12px rgba(0,0,0,0.35)">'
            f'<h3 style="{TIT};font-size:32px;font-weight:700">Evento {n}</h3>'
            f'<p style="font-family:\'Courier New\', monospace;font-size:24px">anterior: {h_ant}</p>'
            f'<p style="font-family:\'Courier New\', monospace;font-size:24px;font-weight:700">hash: {h}</p></div>')
tam["registro"] = secao("registro", "Registro",
    titulo("Um registro que não se apaga")
    + bloco(128, 41, "9c2e…", "a3f1…") + bloco(558, 42, "a3f1…", "5d08…") + bloco(988, 43, "5d08…", "e77b…") + bloco(1420, 44, "e77b…", "1b4c…")
    + ''.join(f'<x-connector x1="{x}" y1="360" x2="{x+58}" y2="360" head="end" style="color:#ffffff;border-width:6px"></x-connector>' for x in (500, 930, 1362))
    + '<p data-build-in="pop 1" style="position:absolute;left:988px;top:476px;width:804px;font-size:32px;line-height:1.3;padding:18px 24px;background:#ffffe1;border:2px solid #1a1a1a;border-radius:12px">Alterar o evento 43 muda o hash dele — e o 44 deixa de bater.</p>'
    + nota(128, 640, 520, "Fica no computador do professor, fora do alcance do estudante", 2)
    + nota(700, 640, 520, "Tabela só de inclusão: o banco recusa alterar e apagar", 3)
    + nota(1272, 640, 520, "Hash final impresso no relatório PDF da avaliação", 4),
    "Requisito 3.2 e. Três barreiras. Os hashes do slide são ilustrativos; o painel tem o botão Conferir, que refaz a cadeia inteira e aponta o primeiro evento adulterado. Relatório em PDF e CSV, por avaliação ou por máquina.")

def lista(itens):
    return '<ul style="font-size:32px;line-height:1.45">' + "".join(f"<li>{i}</li>" for i in itens) + "</ul>"
tam["privacidade"] = secao("privacidade", "Privacidade",
    titulo("Só o necessário, só durante a prova")
    + janela(128, 250, 808, "O que sai da máquina", lista(["nome do programa que está na lista", "nome do site acessado", "extensão de IA, dispositivo USB, usuário", "estado do próprio agente", "captura de tela: só a pedido, e registrada"]), build="rise 1")
    + janela(984, 250, 808, "O que nunca é coletado", lista(["senhas e teclas digitadas", "conteúdo de páginas, mensagens e arquivos", "área de transferência, áudio, câmera", "qualquer coisa fora da avaliação", "nada é enviado para fora da rede local"]), build="rise 2")
    + frase(800, "O estudante é avisado na tela, e o agente sai por completo com um comando.", "fade 3"),
    "Item 11 do edital e LGPD. O monitoramento só existe entre Iniciar e Encerrar; se o painel sumir, o agente para sozinho no prazo. O estudante vê um aviso e uma faixa durante toda a prova. Programas e sites fora das listas são conferidos na própria máquina e descartados ali. O desinstalador não deixa resíduos.")

def numero(left, n, rotulo, ordem):
    return janela(left, 250, 340, "Atalaia", f'<h3 style="{TIT};font-size:72px;font-weight:700;color:#0a246a;line-height:1;text-align:center">{n}</h3>'
                  f'<p style="font-size:24px;line-height:1.25;text-align:center">{rotulo}</p>', build=f"pop {ordem}", pad="22px 16px 24px")
console = ["11:45:50  ALERTA  Abriu aplicativo de mensagem: telegram", "11:45:51  ALERTA  Tentou acessar serviço de IA: chatgpt.com",
           "11:45:51  ALERTA  Tentou acessar serviço de IA: claude.ai", "11:45:51  ALERTA  Extensão de IA instalada durante a avaliação",
           "11:45:58  ALERTA  Núcleo encerrado à força — reiniciado", "11:46:07  ALERTA  Núcleo pausado — retomado",
           "11:46:13  ALERTA  Vigia encerrado à força — reiniciado", "registro íntegro: 35 eventos"]
tam["provas"] = secao("provas", "Provas",
    titulo("Testado de verdade")
    + numero(128, "8/8", "requisitos obrigatórios", 1) + numero(128, "7/7", "requisitos desejáveis", 2).replace("top:250px", "top:486px") 
    + numero(128, "41", "testes automatizados", 3).replace("top:250px", "top:722px")
    + janela(516, 250, 1276, "Teste de ponta a ponta em Linux — trechos da saída",
             "".join(f'<p style="font-family:\'Courier New\', monospace;font-size:28px;color:{"#7fe07a" if "íntegro" in l else "#e6e6e6"};white-space:nowrap">{l}</p>' for l in console),
             build="fade 4", fundo="#101010", pad="26px 30px 30px").replace("gap:18px;padding:26px", "gap:14px;padding:26px")
    + '<p data-build-in="fade 5" style="position:absolute;left:516px;top:880px;width:1276px;font-size:24px;line-height:1.3;color:#ffffff">[Windows: preencher com o que foi validado no laboratório autorizado antes da final]</p>',
    "Os números são do repositório: os 8 obrigatórios e os 7 desejáveis estão implementados, com 41 testes automatizados que sobem painel e agente de verdade, com TLS. O console mostra trechos da saída de um teste em que tentamos burlar o agente de sete formas. Dizer com clareza o que foi validado no Windows.")

lim = [("Celular fora do computador", "Foto da tela ou IA no celular: nenhum agente de software enxerga. Só aparece se for ligado ao computador."),
       ("Conta de administrador", "Consegue derrubar o agente — mas o painel acusa. O laboratório deve usar contas comuns."),
       ("Plugin offline fora das listas", "Não é reconhecido. Por isso as listas são editáveis e a regra “internet proibida” não depende delas.")]
tam["limites"] = secao("limites", "Limites",
    titulo("O que o Atalaia não faz")
    + "".join(janela(128 + i*564, 250, 536, "Limite conhecido", f'<h3 style="{TIT};font-size:44px;font-weight:700;color:#8a0f08;line-height:1.1">{a}</h3><p style="font-size:32px;line-height:1.3">{b}</p>', build=f"rise {i+1}") for i, (a, b) in enumerate(lim))
    + frase(860, "Preferimos dizer onde a ferramenta termina e o olho do professor continua.", "fade 4"),
    "Antecipar a arguição. A ferramenta apoia o professor, não o substitui. Os limites estão documentados no README, junto com o modelo de ameaças.")

passos = ["Iniciar a avaliação e pedir a matrícula", "Abrir o navegador e acessar uma IA", "Instalar uma extensão de IA no editor",
          "Encerrar o agente e tirar o cabo de rede", "Encerrar e conferir o relatório"]
tam["demo"] = secao("demo", "Demonstração",
    titulo("Demonstração ao vivo")
    + janela(128, 250, 1100, "Roteiro", '<ol style="font-size:44px;line-height:1.5">' + "".join(f"<li>{p}</li>" for p in passos) + "</ol>", build="pop 1", pad="30px 40px 36px")
    + f'<img data-build-in="right 2" src="{IMG_MAQ}" alt="Janela de propriedades de uma máquina, com histórico e captura de tela" style="position:absolute;left:1276px;top:250px;width:516px;height:323px;object-fit:contain;border:3px solid #0a246a;border-radius:8px;box-shadow:8px 12px 28px rgba(0,0,0,0.45)">'
    + f'<img data-build-in="right 3" src="{IMG_REL}" alt="Janela de relatórios com a conferência de integridade" style="position:absolute;left:1276px;top:610px;width:516px;height:323px;object-fit:contain;border:3px solid #0a246a;border-radius:8px;box-shadow:8px 12px 28px rgba(0,0,0,0.45)">',
    "Trocar para o painel. Duas máquinas na bancada: professor e estudante. Seguir os cinco passos; cada um leva menos de um minuto. Deixar o som dos alertas ligado. Se algo falhar ao vivo, o vídeo de demonstração cobre o mesmo roteiro.")

tam["fim"] = secao("fim", "Perguntas",
    janela(360, 210, 1200, "Atalaia — Sobre",
        f'<h1 style="{TIT};font-size:120px;font-weight:700;color:#0a246a;line-height:1.05">Perguntas?</h1>'
        '<p style="font-size:44px;line-height:1.25">O código, os instaladores e a documentação estão no repositório.</p>'
        '<p style="font-size:32px;font-family:\'Courier New\', monospace">[endereço do repositório no GitHub]</p>'
        '<p style="font-size:24px;color:#4a4a4a">[nome do integrante 1] · [nome do integrante 2] · [nome do integrante 3]<br>Bolsistas do NADIC — IFRN, Campus Pau dos Ferros</p>',
        build="pop 1", pad="44px 56px 48px"),
    "Encerramento e arguição. Perguntas prováveis: privacidade e LGPD, o que acontece com administrador, desempenho nas máquinas do laboratório, como manter as listas atualizadas, por que não usar proxy.", "fade")

agora = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
deck = {"v": 4, "createdOnFiles": {"v": 1, "at": agora}, "lists": "css", "title": "Atalaia — I Desafio NADIC", "order": ORDEM, "cover": "capa",
        "sections": {"abertura": {"description": "O problema das avaliações práticas e a proposta do Atalaia.", "start": "capa"},
                     "solucao": {"description": "Como o painel e o agente funcionam: detecção, rede, robustez e registro.", "start": "painel"},
                     "confianca": {"description": "Privacidade, provas de que funciona e limites conhecidos.", "start": "privacidade"},
                     "fechamento": {"description": "Demonstração ao vivo e perguntas.", "start": "demo"}},
        "faces": {}, "designSystems": []}
(RAIZ / "deck.json").write_text(json.dumps(deck, ensure_ascii=False), encoding="utf-8")
print(tam)
