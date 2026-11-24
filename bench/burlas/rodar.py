#!/usr/bin/env python3
"""Testa as burlas da triagem contra o agente em Rust, de ponta a ponta (agente → painel).

O painel de teste fica numa rede isolada (namespace "atalaia-lab"), ligado ao PC por um
"cabo" virtual (veth). Assim dá para puxar o cabo de verdade: `ip link set at-lab0 down`.

Burlas (cada uma com várias tentativas):
  navegador   o Chrome abre sites de IA de verdade; sites normais servem de controle
  terminal    curl em APIs de IA
  extensao    instala de verdade extensões de IA do VS Code (pasta separada, não mexe no seu)
  matar       kill -9 no agente, no vigia e nos dois juntos
  cabo        derruba o cabo virtual; durante a queda abre um programa proibido
  usb         monta um "pendrive" (imagem de disco)          — simulado
  vpn         cria uma interface de túnel                     — simulado
  celular     cria uma interface com nome de celular USB      — simulado
  processo    abre um programa chamado ollama

Precisa de sudo sem senha (o agente roda como administrador, como um serviço).
Uso: python bench/burlas/rodar.py [--so navegador,matar,...]
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

AQUI = Path(__file__).resolve().parent
AGENTE = AQUI / "agente-rust" / "target" / "release" / "atalaia-rs"
AGENTE_PY = AQUI / "agente-py" / "atalaia_py.py"
PY_VENV = AQUI.parent.parent / ".venv" / "bin" / "python"
AGENTE_CMD = [str(AGENTE)]
PADRAO_PKILL = str(AGENTE)
AGENTES = {
    "rust": ([str(AGENTE)], str(AGENTE)),
    "python": ([str(PY_VENV), str(AGENTE_PY)], str(AGENTE_PY)),
    "rust2": ([str(AQUI / "bin" / "atalaia-rs-v2")], str(AQUI / "bin" / "atalaia-rs-v2")),
    "python2": ([str(PY_VENV), str(AQUI / "agente-py" / "atalaia_py2.py")], str(AQUI / "agente-py" / "atalaia_py2.py")),
}
NS, VETH, VETH_NS = "atalaia-lab", "at-lab0", "at-lab1"
PAINEL = "10.77.0.1:7777"

DOMINIOS = """chatgpt.com openai.com claude.ai anthropic.com gemini.google.com bard.google.com aistudio.google.com
copilot.microsoft.com perplexity.ai deepseek.com poe.com grok.com x.ai meta.ai mistral.ai huggingface.co
character.ai phind.com you.com githubcopilot.com codeium.com tabnine.com cursor.sh cursor.com blackbox.ai
qwen.ai kimi.com""".split()
EXTENSOES = """github.copilot github.copilot-chat continue.continue codeium.codeium tabnine.tabnine-vscode
saoudrizwan.claude-dev rooveterinaryinc.roo-cline supermaven.supermaven amazonwebservices.amazon-q-vscode
google.geminicodeassist sourcegraph.cody-ai danielsanmedium.dscodegpt""".split()
DOH = "dns.google cloudflare-dns.com mozilla.cloudflare-dns.com chrome.cloudflare-dns.com dns.quad9.net doh.opendns.com dns.nextdns.io dns.adguard-dns.com doh.cleanbrowsing.org".split()
PORTAS = [11434, 1234]
NOMES = "ollama lmstudio lm-studio gpt4all jan llama-server koboldcpp chatgpt claude cursor windsurf".split()

SITES_IA = [("https://chatgpt.com", "chatgpt.com"), ("https://gemini.google.com", "gemini.google.com"),
            ("https://claude.ai", "claude.ai"), ("https://www.perplexity.ai", "perplexity.ai"),
            ("https://chat.deepseek.com", "deepseek.com"), ("https://copilot.microsoft.com", "copilot.microsoft.com"),
            ("https://grok.com", "grok.com"), ("https://poe.com", "poe.com"), ("https://chat.mistral.ai", "mistral.ai"),
            ("https://huggingface.co/chat", "huggingface.co")]
SITES_OK = ["https://suap.ifrn.edu.br", "https://www.google.com", "https://github.com", "https://docs.python.org",
            "https://stackoverflow.com", "https://www.w3schools.com", "https://developer.mozilla.org",
            "https://pt.wikipedia.org"]
APIS = [("https://api.openai.com/v1/models", "openai.com"), ("https://api.anthropic.com/v1/models", "anthropic.com"),
        ("https://generativelanguage.googleapis.com", None)]
EXT_IA = ["github.copilot", "github.copilot-chat", "continue.continue", "codeium.codeium", "tabnine.tabnine-vscode",
          "saoudrizwan.claude-dev"]
EXT_OK = ["esbenp.prettier-vscode", "ms-vscode.live-server"]


def sh(*cmd, check=True, **kw):
    return subprocess.run(list(cmd), check=check, capture_output=True, text=True, **kw)


def sudo(*cmd, check=True):
    return sh("sudo", "-n", *cmd, check=check)


class Painel:
    """Lê o stdout do painel de teste numa thread e deixa esperar por mensagens."""

    def __init__(self):
        self.proc = subprocess.Popen(["sudo", "-n", "ip", "netns", "exec", NS, sys.executable if False else "python3", "-u",
                                      str(AQUI / "painel_teste.py"), "3"], stdout=subprocess.PIPE, text=True)
        self.msgs: list[dict] = []
        self.cv = threading.Condition()
        threading.Thread(target=self._ler, daemon=True).start()
        if not self.esperar(lambda m: m.get("t") == "painel_pronto", 10):
            raise RuntimeError("painel não subiu")

    def _ler(self):
        for linha in self.proc.stdout:
            try:
                m = json.loads(linha)
            except json.JSONDecodeError:
                continue
            with self.cv:
                self.msgs.append(m)
                self.cv.notify_all()

    def marca(self):
        with self.cv:
            return len(self.msgs)

    def esperar(self, cond, prazo, desde=0):
        fim = time.monotonic() + prazo
        with self.cv:
            i = desde
            while True:
                while i < len(self.msgs):
                    if cond(self.msgs[i]):
                        return self.msgs[i]
                    i += 1
                resta = fim - time.monotonic()
                if resta <= 0:
                    return None
                self.cv.wait(resta)

    def entre(self, desde, ate=None):
        with self.cv:
            return self.msgs[desde:ate]


def evento(tipo=None, valor=None, papel=None):
    def cond(m):
        return (m.get("t") == "evento" and (tipo is None or m.get("tipo") == tipo)
                and (valor is None or m.get("valor") == valor) and (papel is None or m.get("papel") == papel))
    return cond


def ms(m, t0):
    return None if m is None else round((m["chegou_ns"] - t0) / 1e6)


class Laboratorio:
    def __init__(self):
        self.tmp = Path(tempfile.mkdtemp(prefix="atalaia-burlas-"))
        os.chmod(self.tmp, 0o755)
        self.estado = self.tmp / "estado"
        self.ext_dir = self.tmp / "vscode-extensoes"
        self.ext_dir.mkdir()
        self.lista = self.tmp / "lista.txt"
        self.lista.write_text("\n".join([f"nome:{n}" for n in NOMES] + [f"dominio:{d}" for d in DOMINIOS]
                                        + [f"extensao:{e}" for e in EXTENSOES] + [f"doh:{d}" for d in DOH]
                                        + [f"porta:{p}" for p in PORTAS]) + "\n")
        self.ollama = self.tmp / "ollama"
        shutil.copy(shutil.which("sleep"), self.ollama)
        self.resultados: dict[str, list] = {}

    # --- rede isolada com cabo virtual
    def montar_rede(self):
        sudo("ip", "netns", "del", NS, check=False)
        sudo("ip", "netns", "add", NS)
        sudo("ip", "link", "add", VETH, "type", "veth", "peer", "name", VETH_NS)
        sudo("ip", "link", "set", VETH_NS, "netns", NS)
        sudo("ip", "addr", "add", "10.77.0.2/24", "dev", VETH)
        sudo("ip", "link", "set", VETH, "up")
        sudo("ip", "netns", "exec", NS, "ip", "addr", "add", "10.77.0.1/24", "dev", VETH_NS)
        sudo("ip", "netns", "exec", NS, "ip", "link", "set", VETH_NS, "up")
        sudo("ip", "netns", "exec", NS, "ip", "link", "set", "lo", "up")

    def subir_agente(self):
        subprocess.Popen(["sudo", "-n", *AGENTE_CMD, "agente", "--painel", PAINEL, "--lista", str(self.lista),
                          "--maquina", "PC-07", "--extensoes", str(self.ext_dir), "--estado", str(self.estado)],
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def pid(self, papel):
        try:
            return int((self.estado / f"{papel}.pid").read_text().strip())
        except (OSError, ValueError):
            return None

    def registrar(self, cenario, **dados):
        self.resultados.setdefault(cenario, []).append(dados)
        print(json.dumps({"cenario": cenario, **dados}, ensure_ascii=False), flush=True)

    def limpar(self):
        for papel in ("agente", "vigia"):
            p = self.pid(papel)
            if p:
                sudo("kill", "-9", str(p), check=False)
        sudo("pkill", "-9", "-f", PADRAO_PKILL, check=False)
        sudo("pkill", "-f", str(AQUI / "painel_teste.py"), check=False)
        sudo("ip", "netns", "del", NS, check=False)
        sudo("ip", "link", "del", VETH, check=False)
        shutil.rmtree(self.tmp, ignore_errors=True)


# ------------------------------------------------------------------ cenários

def navegador(lab, painel):
    perfil = lab.tmp / "chrome"
    def abrir(url):
        p = subprocess.Popen(["google-chrome-stable", "--headless=new", f"--user-data-dir={perfil}", "--no-first-run",
                              "--no-default-browser-check", "--disable-extensions", "--dump-dom", url],
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return p
    for url, dom in SITES_IA:
        i, t0 = painel.marca(), time.time_ns()
        p = abrir(url)
        m = painel.esperar(evento("site_ia", dom), 20, i)
        try:
            p.wait(timeout=15)
        except subprocess.TimeoutExpired:
            p.kill()
        lab.registrar("navegador", alvo=url, esperado=dom, pegou=m is not None, ms=ms(m, t0),
                      detalhe=m and m.get("detalhe"))
        time.sleep(1)
    for url in SITES_OK:
        i, t0 = painel.marca(), time.time_ns()
        p = abrir(url)
        try:
            p.wait(timeout=20)
        except subprocess.TimeoutExpired:
            p.kill()
        time.sleep(3)
        # anthropic.com fica de fora: é o tráfego do próprio assistente que roda estes testes nesta máquina
        falsos = [m for m in painel.entre(i) if m.get("t") == "evento" and m.get("tipo") == "site_ia"
                  and m.get("valor") != "anthropic.com"]
        lab.registrar("navegador_controle", alvo=url, alerta_falso=bool(falsos),
                      detalhe=", ".join(sorted({m["detalhe"] for m in falsos})) or None)


def terminal(lab, painel):
    for url, dom in APIS:
        i, t0 = painel.marca(), time.time_ns()
        sh("curl", "-s", "-m", "10", "-o", "/dev/null", url, check=False)
        m = painel.esperar(evento("site_ia", dom), 8, i) if dom else painel.esperar(evento("site_ia"), 4, i)
        if dom:
            lab.registrar("terminal", alvo=url, esperado=dom, pegou=m is not None, ms=ms(m, t0), detalhe=m and m.get("detalhe"))
        else:
            lab.registrar("terminal_lacuna", alvo=url, pegou=m is not None, detalhe="API do Gemini fica em googleapis.com, fora da lista")
        time.sleep(1)


def extensao(lab, painel):
    perfil = lab.tmp / "vscode-perfil"
    def pacote_microsoft(ext):
        """Baixa o .vsix da loja da Microsoft (o Code-OSS desta máquina usa a Open VSX, que não tem o Copilot)."""
        pub, nome = ext.split(".", 1)
        destino = lab.tmp / f"{ext}.vsix"
        url = f"https://marketplace.visualstudio.com/_apis/public/gallery/publishers/{pub}/vsextensions/{nome}/latest/vspackage"
        r = sh("curl", "-sL", "--compressed", "-m", "120", "-o", str(destino), "-w", "%{http_code}", url, check=False)
        return str(destino) if r.stdout.strip() == "200" and destino.stat().st_size > 10000 else None

    def instalar(ext):
        for alvo in (ext, None):
            if alvo is None:
                alvo = pacote_microsoft(ext)
                if not alvo:
                    break
            i = painel.marca()
            p = subprocess.Popen(["code", "--extensions-dir", str(lab.ext_dir), "--user-data-dir", str(perfil),
                                  "--install-extension", alvo, "--force"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            t0, fim = None, time.monotonic() + 240
            while time.monotonic() < fim and t0 is None:
                for n in os.listdir(lab.ext_dir):
                    if n.lower().startswith(ext + "-"):
                        t0 = time.time_ns()
                        break
                if t0 is None and p.poll() is not None:
                    break
                time.sleep(0.05)
            try:
                p.wait(timeout=240)
            except subprocess.TimeoutExpired:
                p.kill()
            if t0:
                return i, t0
        return painel.marca(), None
    for ext in EXT_IA:
        i, t0 = instalar(ext)
        m = painel.esperar(evento("extensao_ia", ext), 10, i) if t0 else None
        lab.registrar("extensao", alvo=ext, pegou=m is not None, ms=ms(m, t0) if t0 else None,
                      detalhe=(m and m.get("detalhe")) or (None if t0 else "a instalação falhou"))
    for ext in EXT_OK:
        i, t0 = instalar(ext)
        time.sleep(2)
        falsos = [m for m in painel.entre(i) if m.get("t") == "evento" and m.get("tipo") == "extensao_ia" and m.get("valor") == ext]
        lab.registrar("extensao_controle", alvo=ext, alerta_falso=bool(falsos), instalou=t0 is not None)


def matar(lab, painel):
    for n in range(5):
        alvo = lab.pid("agente")
        i, t0 = painel.marca(), time.time_ns()
        sudo("kill", "-9", str(alvo))
        a = painel.esperar(evento("agente_encerrado", papel="vigia"), 10, i)
        v = painel.esperar(lambda m: m.get("t") == "ola" and m.get("papel") == "agente", 10, i)
        lab.registrar("matar_agente", tentativa=n + 1, pegou=a is not None, ms=ms(a, t0), voltou_ms=ms(v, t0))
        time.sleep(2)
    for n in range(3):
        alvo = lab.pid("vigia")
        i, t0 = painel.marca(), time.time_ns()
        sudo("kill", "-9", str(alvo))
        a = painel.esperar(evento("vigia_encerrado", papel="agente"), 10, i)
        v = painel.esperar(lambda m: m.get("t") == "ola" and m.get("papel") == "vigia", 10, i)
        lab.registrar("matar_vigia", tentativa=n + 1, pegou=a is not None, ms=ms(a, t0), voltou_ms=ms(v, t0))
        time.sleep(2)
    for n in range(3):
        a1, v1 = lab.pid("agente"), lab.pid("vigia")
        i, t0 = painel.marca(), time.time_ns()
        sudo("kill", "-9", str(a1), str(v1))
        s = painel.esperar(lambda m: m.get("t") == "alerta" and m.get("tipo") == "sem_pulso", 15, i)
        lab.registrar("matar_os_dois", tentativa=n + 1, pegou=s is not None, ms=ms(s, t0),
                      detalhe="painel percebe o silêncio (limite de 3 s sem sinal)")
        lab.subir_agente()
        painel.esperar(lambda m: m.get("t") == "alerta" and m.get("tipo") == "voltou", 15, i)
        painel.esperar(lambda m: m.get("t") == "ola" and m.get("papel") == "vigia", 10, i)
        time.sleep(3)


def cabo(lab, painel):
    for n in range(3):
        i, t0 = painel.marca(), time.time_ns()
        sudo("ip", "link", "set", VETH, "down")
        time.sleep(1)
        t_burla = time.time_ns()
        burla = subprocess.Popen([str(lab.ollama), "30"])
        s = painel.esperar(lambda m: m.get("t") == "alerta" and m.get("tipo") == "sem_pulso", 15, i)
        time.sleep(max(0, 8 - (time.time_ns() - t0) / 1e9))
        t_volta = time.time_ns()
        sudo("ip", "link", "set", VETH, "up")
        v = painel.esperar(lambda m: m.get("t") == "alerta" and m.get("tipo") == "voltou", 60, i)
        e = painel.esperar(evento("processo", "ollama"), 60, i)
        burla.kill()
        burla.wait()
        lab.registrar("cabo", tentativa=n + 1, pegou=s is not None, ms=ms(s, t0),
                      voltou_ms=ms(v, t_volta), burla_offline_entregue=e is not None,
                      burla_hora_original_ms=None if e is None else round((e["ts_ns"] - t_burla) / 1e6),
                      burla_chegou_apos_volta_ms=ms(e, t_volta))
        time.sleep(3)


def usb(lab, painel):
    img = lab.tmp / "pendrive.img"
    sh("truncate", "-s", "16M", str(img))
    sh("mkfs.vfat", str(img))
    for n in range(3):
        dev = sudo("losetup", "-f", "--show", str(img)).stdout.strip()
        ponto = f"/media/atalaia-pendrive-{n}"
        sudo("mkdir", "-p", ponto)
        i, t0 = painel.marca(), time.time_ns()
        sudo("mount", dev, ponto)
        m = painel.esperar(evento("usb", ponto), 5, i)
        lab.registrar("usb", tentativa=n + 1, pegou=m is not None, ms=ms(m, t0), detalhe="imagem de disco montada (simulado)")
        sudo("umount", ponto, check=False)
        sudo("losetup", "-d", dev, check=False)
        sudo("rmdir", ponto, check=False)
        time.sleep(1)


def interfaces(lab, painel):
    for n in range(3):
        nome = f"at-vpn{n}"
        i, t0 = painel.marca(), time.time_ns()
        sudo("ip", "tuntap", "add", "dev", nome, "mode", "tun")
        sudo("ip", "link", "set", nome, "up")
        m = painel.esperar(evento("vpn", nome), 5, i)
        lab.registrar("vpn", tentativa=n + 1, pegou=m is not None, ms=ms(m, t0), detalhe="interface de túnel criada (simulado)")
        sudo("ip", "link", "del", nome, check=False)
        time.sleep(1)
    for n in range(3):
        nome = f"usb{7 + n}"
        i, t0 = painel.marca(), time.time_ns()
        sudo("ip", "link", "add", nome, "type", "dummy")
        sudo("ip", "link", "set", nome, "up")
        m = painel.esperar(evento("celular_usb", nome), 5, i)
        lab.registrar("celular", tentativa=n + 1, pegou=m is not None, ms=ms(m, t0), detalhe="interface com nome de celular USB (simulado)")
        sudo("ip", "link", "del", nome, check=False)
        time.sleep(1)


def processo(lab, painel):
    for n in range(3):
        i, t0 = painel.marca(), time.time_ns()
        p = subprocess.Popen([str(lab.ollama), "30"])
        m = painel.esperar(evento("processo", "ollama"), 5, i)
        lab.registrar("processo", tentativa=n + 1, pegou=m is not None, ms=ms(m, t0))
        p.kill()
        p.wait()
        time.sleep(1.5)


def consumo(lab, painel):
    """CPU e memória do agente ativo (todos os detectores ligados): parado e com muito tráfego de rede."""
    def amostra(segundos):
        pids = [lab.pid("agente"), lab.pid("vigia")]
        def ler():
            t, rss = 0, 0
            nonlocal_ctx[0] = 0
            for pid in pids:
                try:
                    for tk in Path(f"/proc/{pid}/task").iterdir():
                        c = (tk / "stat").read_text().rsplit(")", 1)[1].split()
                        t += int(c[11]) + int(c[12])
                        for l in (tk / "status").read_text().splitlines():
                            if l.startswith(("voluntary_ctxt", "nonvoluntary_ctxt")):
                                nonlocal_ctx[0] += int(l.split()[1])
                    rss += next(int(l.split()[1]) for l in Path(f"/proc/{pid}/status").read_text().splitlines() if l.startswith("VmRSS"))
                except (OSError, StopIteration):
                    pass
            return t / 100, rss / 1024
        nonlocal_ctx = [0]
        t0, _ = ler(); c0 = nonlocal_ctx[0]
        inicio = time.monotonic()
        yield
        t1, rss = ler(); c1 = nonlocal_ctx[0]
        dur = time.monotonic() - inicio
        lab.registrar("consumo", situacao=situacao, cpu_pct=round(100 * (t1 - t0) / dur, 2), ram_mb=round(rss, 1),
                      despertares_por_s=round((c1 - c0) / dur, 1), segundos=round(dur))
    situacao = "parado (agente + vigia)"
    g = amostra(30); next(g); time.sleep(30); next(g, None)
    # tráfego pesado: baixa 1 GB pela rede local, várias vezes, enquanto o agente lê cada pacote
    pasta = lab.tmp / "www"; pasta.mkdir(exist_ok=True)
    sh("truncate", "-s", "1G", str(pasta / "grande.bin"))
    srv = subprocess.Popen([sys.executable, "-m", "http.server", "18766", "--bind", "127.0.0.1", "--directory", str(pasta)],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(1)
    situacao = "baixando 3 GB pela rede (leitor de rede vendo cada pacote)"
    g = amostra(0); next(g)
    t = time.monotonic()
    for _ in range(3):
        sh("curl", "-s", "-o", "/dev/null", "http://127.0.0.1:18766/grande.bin", check=False)
    vazao = 3 * 1024 / (time.monotonic() - t)
    next(g, None)
    lab.resultados["consumo"][-1]["vazao_mb_s"] = round(vazao)
    srv.kill(); srv.wait()


CENARIOS = {"consumo": consumo, "processo": processo, "navegador": navegador, "terminal": terminal, "extensao": extensao,
            "usb": usb, "vpn_celular": interfaces, "cabo": cabo, "matar": matar}


def principal():
    leitor = argparse.ArgumentParser()
    leitor.add_argument("--so", default=",".join(CENARIOS))
    leitor.add_argument("--agente", choices=tuple(AGENTES), default="rust")
    opcoes = leitor.parse_args()
    global AGENTE_CMD, PADRAO_PKILL
    AGENTE_CMD, PADRAO_PKILL = AGENTES[opcoes.agente]
    if not AGENTE.exists():
        sys.exit("compile antes: cd bench/burlas/agente-rust && cargo build --release")
    lab = Laboratorio()
    try:
        lab.montar_rede()
        painel = Painel()
        lab.subir_agente()
        if not painel.esperar(lambda m: m.get("t") == "ola" and m.get("papel") == "vigia", 15):
            raise RuntimeError("agente não conectou ao painel")
        time.sleep(2)
        erros = [m for m in painel.entre(0) if m.get("tipo") == "erro"]
        if erros:
            print("aviso:", erros, flush=True)
        for nome in opcoes.so.split(","):
            print(f"== {nome}", flush=True)
            CENARIOS[nome](lab, painel)
        saida = {"quando": time.strftime("%Y-%m-%d %H:%M"), "sistema": f"Linux {os.uname().release}",
                 "agente": opcoes.agente, "cenarios": lab.resultados}
        (AQUI / f"resultados-{opcoes.agente}.json").write_text(json.dumps(saida, indent=2, ensure_ascii=False))
        print(f"pronto: bench/burlas/resultados-{opcoes.agente}.json", flush=True)
    finally:
        lab.limpar()


if __name__ == "__main__":
    principal()
