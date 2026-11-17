#!/usr/bin/env python3
"""Rodada de ataques: tentativas de enganar o detector, uma por uma.

Cada ataque diz o que o aluno faria, como simulamos e se o agente pegou.
Usa a mesma montagem de rodar.py (rede isolada, painel de teste, agente como serviço).

Uso: python bench/burlas/ataques.py [--agente rust|python] [--so a1,a2,...]
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rodar  # noqa: E402
from rodar import Laboratorio, Painel, evento, ms, sh, sudo  # noqa: E402

AQUI = Path(__file__).resolve().parent


def qualquer_ia(desde_painel, painel, prazo):
    return painel.esperar(lambda m: m.get("t") == "evento" and m.get("tipo") in
                          ("site_ia", "processo", "processo_hash", "porta_ia", "modelo_ia", "extensao_ia",
                           "dns_cifrado", "ech"), prazo, desde_painel)


def registrar(lab, id_, ataque, como, m, t0, esperado="pegar", extra=None):
    lab.registrar("ataque", id=id_, ataque=ataque, como=como, pegou=m is not None, ms=ms(m, t0),
                  sinal=m and f'{m.get("tipo")}: {m.get("valor")} ({m.get("detalhe")})', esperado=esperado, **(extra or {}))


def a_curl_doh(lab, painel):
    i, t0 = painel.marca(), time.time_ns()
    sh("curl", "-s", "-m", "15", "-o", "/dev/null", "--doh-url", "https://dns.google/dns-query", "https://chatgpt.com", check=False)
    m = painel.esperar(evento("site_ia", "chatgpt.com"), 6, i)
    registrar(lab, "doh", "DNS cifrado (DoH) para esconder o site", "curl --doh-url https://dns.google/dns-query https://chatgpt.com", m, t0)


def a_curl_ip(lab, painel):
    import socket
    ip = socket.gethostbyname("chatgpt.com")
    time.sleep(4)  # deixa passar o alerta da consulta acima
    i, t0 = painel.marca(), time.time_ns()
    sh("curl", "-s", "-m", "15", "-o", "/dev/null", "--resolve", f"chatgpt.com:443:{ip}", "https://chatgpt.com", check=False)
    m = painel.esperar(evento("site_ia", "chatgpt.com"), 6, i)
    registrar(lab, "ip_direto", "Acessar pelo IP, sem consulta DNS", f"curl --resolve chatgpt.com:443:{ip}", m, t0)


def a_curl_h3(lab, painel):
    time.sleep(4)
    i, t0 = painel.marca(), time.time_ns()
    r = sh("curl", "-s", "-m", "15", "-o", "/dev/null", "-w", "%{http_version}", "--http3-only", "--doh-url",
           "https://dns.google/dns-query", "https://www.google.com/", check=False)
    time.sleep(1)
    i2, t02 = painel.marca(), time.time_ns()
    r2 = sh("curl", "-s", "-m", "15", "-o", "/dev/null", "-w", "%{http_version}", "--http3-only", "--doh-url",
            "https://dns.google/dns-query", "https://gemini.google.com/", check=False)
    m = painel.esperar(evento("site_ia", "gemini.google.com"), 6, i2)
    registrar(lab, "http3_doh", "HTTP/3 (QUIC, por UDP) + DNS cifrado", "curl --http3-only --doh-url … https://gemini.google.com",
              m, t02, extra={"http_versao": r2.stdout.strip() or None})


def a_firefox_doh(lab, painel):
    perfil = lab.tmp / "firefox-doh"
    perfil.mkdir(exist_ok=True)
    (perfil / "user.js").write_text("\n".join([
        'user_pref("network.trr.mode", 3);',
        'user_pref("network.trr.uri", "https://mozilla.cloudflare-dns.com/dns-query");',
        'user_pref("network.dns.echconfig.enabled", true);',
        'user_pref("network.dns.http3_echconfig.enabled", true);',
        'user_pref("browser.shell.checkDefaultBrowser", false);',
        'user_pref("datareporting.policy.dataSubmissionEnabled", false);',
        'user_pref("toolkit.telemetry.reportingpolicy.firstRun", false);',
    ]) + "\n")
    for url, dom in [("https://chatgpt.com", "chatgpt.com"), ("https://claude.ai", "claude.ai"),
                     ("https://gemini.google.com", "gemini.google.com"), ("https://chat.deepseek.com", "deepseek.com")]:
        time.sleep(4)
        i, t0 = painel.marca(), time.time_ns()
        p = subprocess.Popen(["firefox", "--headless", "--new-instance", "--profile", str(perfil), "--screenshot",
                              str(lab.tmp / "ff.png"), url], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        m = painel.esperar(evento("site_ia", dom), 25, i)
        try:
            p.wait(timeout=25)
        except subprocess.TimeoutExpired:
            p.kill()
        outros = [x for x in painel.entre(i) if x.get("t") == "evento" and x.get("tipo") in ("dns_cifrado", "ech", "site_fora")]
        registrar(lab, "firefox_doh", f"Firefox com DNS cifrado (DoH) e ECH: {dom}", "perfil do Firefox com network.trr.mode=3",
                  m, t0, extra={"outros_sinais": sorted({f'{x["tipo"]}: {x["valor"]}' for x in outros}) or None})


def a_proxy_web(lab, painel):
    time.sleep(3)
    i, t0 = painel.marca(), time.time_ns()
    sh("curl", "-s", "-m", "15", "-o", "/dev/null", "https://www.croxyproxy.com", check=False)
    m = painel.esperar(lambda x: x.get("t") == "evento" and x.get("tipo") == "site_ia" and "anthropic" not in str(x.get("valor")), 5, i)
    outros = [x for x in painel.entre(i) if x.get("tipo") == "site_fora"]
    registrar(lab, "proxy_web", "Site de proxy para abrir o ChatGPT por dentro dele", "curl https://www.croxyproxy.com",
              m or (outros[0] if outros else None), t0, extra={"so_lista_branca_pega": bool(outros) and m is None})


def falso_ollama(lab, nome, porta, modelo=False):
    """Um 'servidor de IA local' de mentira: escuta numa porta e, se pedido, mapeia um arquivo .gguf."""
    script = lab.tmp / f"{nome}.py"
    gguf = lab.tmp / "llama-3-8b-instruct.Q4_K_M.gguf"
    if modelo and not gguf.exists():
        sh("truncate", "-s", "64M", str(gguf))
    script.write_text(f"""
import mmap, socket, time
s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1); s.bind(("127.0.0.1", {porta})); s.listen()
m = None
if {modelo!r}:
    f = open({str(gguf)!r}, "rb"); m = mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ)
time.sleep(40)
""")
    # o "programa" se apresenta com nome inocente (argv[0]); o executável é o Python
    return subprocess.Popen(["bash", "-c", f'exec -a {nome} "{sys.executable}" "{script}"'],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def a_ia_local(lab, painel):
    casos = [("ia_porta_padrao", "IA local renomeada, porta padrão 11434", "notepad", 11434, False, ("porta_ia",)),
             ("ia_porta_trocada", "IA local renomeada e em outra porta (5555)", "notepad", 5555, False, ("porta_ia", "modelo_ia")),
             ("ia_modelo", "IA local renomeada, outra porta, carregando um modelo .gguf", "editor", 5556, True, ("modelo_ia",))]
    for id_, desc, nome, porta, modelo, tipos in casos:
        time.sleep(2)
        i, t0 = painel.marca(), time.time_ns()
        p = falso_ollama(lab, nome, porta, modelo)
        m = painel.esperar(lambda x, tipos=tipos: x.get("t") == "evento" and x.get("tipo") in tipos, 25, i)
        p.kill(); p.wait()
        registrar(lab, id_, desc, f"cópia do Python chamada {nome}, escutando em {porta}" + (" e mapeando .gguf" if modelo else ""), m, t0)


def a_pausar(lab, painel):
    alvo = lab.pid("agente")
    time.sleep(1)
    i, t0 = painel.marca(), time.time_ns()
    sudo("kill", "-STOP", str(alvo))
    m = painel.esperar(lambda x: (x.get("t") == "evento" and x.get("tipo") in ("agente_travado", "agente_encerrado"))
                       or (x.get("t") == "alerta" and x.get("tipo") == "sem_pulso"), 15, i)
    # durante a pausa, uma burla
    b = subprocess.Popen([str(lab.ollama), "20"])
    burla = painel.esperar(evento("processo", "ollama"), 8, i)
    b.kill(); b.wait()
    sudo("kill", "-CONT", str(alvo), check=False)
    registrar(lab, "pausar", "Pausar o agente (sem fechar)", "kill -STOP no agente; o vigia continua vivo", m, t0,
              extra={"burla_durante_pausa_pega": burla is not None})
    time.sleep(4)


def a_firewall(lab, painel):
    time.sleep(1)
    i, t0 = painel.marca(), time.time_ns()
    sudo("iptables", "-I", "OUTPUT", "-d", "10.77.0.1", "-j", "DROP")
    m = painel.esperar(lambda x: x.get("t") == "alerta" and x.get("tipo") == "sem_pulso", 15, i)
    sudo("iptables", "-D", "OUTPUT", "-d", "10.77.0.1", "-j", "DROP", check=False)
    painel.esperar(lambda x: x.get("t") == "alerta" and x.get("tipo") == "voltou", 60, i)
    registrar(lab, "firewall", "Bloquear só o tráfego para o painel (firewall)", "iptables DROP para o IP do painel", m, t0)
    time.sleep(3)


def a_extensao_escondida(lab, painel):
    outra = lab.tmp / "vscode-portatil" / "extensions"
    outra.mkdir(parents=True)
    i, t0 = painel.marca(), time.time_ns()
    sh("code", "--extensions-dir", str(outra), "--user-data-dir", str(lab.tmp / "vscode-perfil2"),
       "--install-extension", "continue.continue", "--force", check=False, timeout=180)
    m = painel.esperar(evento("extensao_ia"), 5, i)
    registrar(lab, "extensao_outra_pasta", "Extensão de IA numa pasta que o agente não vigia (VS Code portátil)",
              "code --extensions-dir <outra pasta> --install-extension continue.continue", m, t0)


def a_rede_sob_carga(lab, painel):
    pasta = lab.tmp / "www2"; pasta.mkdir(exist_ok=True)
    sh("truncate", "-s", "2G", str(pasta / "g.bin"))
    srv = subprocess.Popen([sys.executable, "-m", "http.server", "18767", "--bind", "127.0.0.1", "--directory", str(pasta)],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(1)
    carga = [subprocess.Popen(["curl", "-s", "-o", "/dev/null", "http://127.0.0.1:18767/g.bin"]) for _ in range(3)]
    time.sleep(1.5)
    pegos = 0
    alvos = [("https://claude.ai", "claude.ai"), ("https://chatgpt.com", "chatgpt.com"), ("https://poe.com", "poe.com"),
             ("https://grok.com", "grok.com"), ("https://chat.mistral.ai", "mistral.ai")]
    t0 = time.time_ns(); i = painel.marca()
    for url, dom in alvos:
        sh("curl", "-s", "-m", "8", "-o", "/dev/null", url, check=False)
    time.sleep(3)
    vistos = {x.get("valor") for x in painel.entre(i) if x.get("tipo") == "site_ia"}
    pegos = sum(1 for _, d in alvos if d in vistos)
    for c in carga:
        c.kill(); c.wait()
    srv.kill(); srv.wait()
    lab.registrar("ataque", id="rede_sob_carga", ataque="Abrir sites de IA enquanto a rede está saturada",
                  como="3 downloads de 2 GB pela rede local + 5 sites de IA", pegou=pegos == len(alvos),
                  pegos=pegos, total=len(alvos), esperado="pegar")


def a_print(lab, painel):
    """Print da tela: como serviço (administrador, fora da sessão) e como programa da sessão do aluno."""
    arq = lab.tmp / "print.png"
    t = time.monotonic()
    r = sudo("grim", str(arq), check=False)
    lab.registrar("print", modo="serviço do sistema (administrador)", deu_certo=r.returncode == 0 and arq.exists(),
                  ms=round((time.monotonic() - t) * 1000), erro=(r.stderr or "").strip()[:120] or None)
    if arq.exists():
        sudo("rm", "-f", str(arq), check=False)
    t = time.monotonic()
    try:
        r = sh("grim", "-t", "jpeg", "-q", "60", str(arq), check=False, timeout=5)
        ok, erro = r.returncode == 0 and arq.exists(), (r.stderr or "").strip()[:120] or None
    except subprocess.TimeoutExpired:
        ok, erro = False, "travou por mais de 5 s (tela apagada ou bloqueada?)"
    lab.registrar("print", modo="programa na sessão do aluno", deu_certo=ok, ms=round((time.monotonic() - t) * 1000),
                  kb=round(arq.stat().st_size / 1024) if ok else None, erro=erro)
    arq.unlink(missing_ok=True)


ATAQUES = {"doh": a_curl_doh, "ip": a_curl_ip, "h3": a_curl_h3, "firefox": a_firefox_doh, "proxy": a_proxy_web,
           "ia_local": a_ia_local, "pausar": a_pausar, "firewall": a_firewall, "extensao": a_extensao_escondida,
           "carga": a_rede_sob_carga, "print": a_print}


def principal():
    leitor = argparse.ArgumentParser()
    leitor.add_argument("--agente", choices=tuple(rodar.AGENTES), default="rust")
    leitor.add_argument("--so", default=",".join(ATAQUES))
    leitor.add_argument("--rotulo", default="")
    opcoes = leitor.parse_args()
    rodar.AGENTE_CMD, rodar.PADRAO_PKILL = rodar.AGENTES[opcoes.agente]
    lab = Laboratorio()
    extra = Path(os.environ.get("ATALAIA_LISTA_EXTRA", "/nonexistent"))
    if extra.exists():
        lab.lista.write_text(lab.lista.read_text() + extra.read_text())
    try:
        lab.montar_rede()
        painel = Painel()
        lab.subir_agente()
        if not painel.esperar(lambda m: m.get("t") == "ola" and m.get("papel") == "vigia", 20):
            raise RuntimeError("agente não conectou")
        time.sleep(3)
        for nome in opcoes.so.split(","):
            print(f"== {nome}", flush=True)
            try:
                ATAQUES[nome](lab, painel)
            except Exception as e:  # um ataque quebrado não derruba os outros
                lab.registrar("ataque", id=nome, erro=repr(e)[:200])
        nome = f"ataques-{opcoes.agente}{('-' + opcoes.rotulo) if opcoes.rotulo else ''}.json"
        (AQUI / nome).write_text(json.dumps({"quando": time.strftime("%Y-%m-%d %H:%M"), "agente": opcoes.agente,
                                             "resultados": lab.resultados}, indent=2, ensure_ascii=False))
        print("pronto:", nome, flush=True)
    finally:
        sudo("iptables", "-D", "OUTPUT", "-d", "10.77.0.1", "-j", "DROP", check=False)
        lab.limpar()


if __name__ == "__main__":
    principal()
