#!/usr/bin/env python3
"""Quanto custa cada jeito de mostrar uma interface: painel do professor e aviso do aluno.

Painel (página web do painel, servida localmente):
  - navegador em modo app (Chrome --app; no Windows seria o Edge --app);
  - Electron (embute Chromium + Node);
  - pywebview (Python + navegador do sistema);
  - wry/tao, as peças de janela do Tauri (Rust + navegador do sistema).
Aviso do aluno (janela pequena com um botão):
  - tkinter (Python);
  - egui/eframe (Rust, desenha a janela sozinho).

Para cada um: tempo até a janela ficar pronta, memória somada de todos os processos (PSS,
que divide a memória compartilhada de forma justa) e quantos processos sobem.
As janelas abrem e fecham sozinhas na tela.

Uso: python bench/interface/rodar.py
"""

from __future__ import annotations

import http.server
import json
import os
import shutil
import socketserver
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import psutil

AQUI = Path(__file__).resolve().parent
RAIZ = AQUI.parent.parent
WEB = RAIZ / "atalaia" / "painel" / "web"
PORTA = 18765
URL = f"http://127.0.0.1:{PORTA}/index.html"
PRONTO = threading.Event()
SINAL = "<script>addEventListener('load',()=>fetch('/pronto'))</script>"


class Pagina(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **k):
        super().__init__(*a, directory=str(WEB), **k)

    def do_GET(self):
        if self.path.startswith("/pronto"):
            PRONTO.set()
            self.send_response(204)
            self.end_headers()
            return
        if self.path.startswith("/index.html"):
            corpo = (WEB / "index.html").read_text(encoding="utf-8").replace("</body>", SINAL + "</body>").encode()
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(corpo)))
            self.end_headers()
            self.wfile.write(corpo)
            return
        super().do_GET()

    def log_message(self, *a):
        pass


def pss_arvore(pid):
    try:
        raiz = psutil.Process(pid)
        procs = [raiz] + raiz.children(recursive=True)
    except psutil.Error:
        return None, 0
    total = 0
    for p in procs:
        try:
            total += p.memory_full_info().pss
        except psutil.Error:
            pass
    return total / 2**20, len(procs)


def tamanho(caminho: Path):
    if caminho.is_file():
        return caminho.stat().st_size / 1e6
    return sum(a.stat().st_size for a in caminho.rglob("*") if a.is_file() and not a.is_symlink()) / 1e6


def opcoes(perfil: Path):
    venv_py = AQUI / "pywebview" / ".venv" / "bin" / "python"
    return [
        {"nome": "Navegador em modo app (Chrome/Edge)", "tipo": "painel", "sinal": "http",
         "cmd": ["google-chrome-stable", f"--app={URL}", f"--user-data-dir={perfil / 'chrome'}", "--no-first-run",
                 "--no-default-browser-check", "--disable-extensions"],
         "disco": None, "disco_nota": "já vem no Windows (Edge)"},
        {"nome": "Electron", "tipo": "painel", "sinal": "http",
         "cmd": [str(AQUI / "electron" / "node_modules" / ".bin" / "electron"), str(AQUI / "electron"), URL],
         "disco": AQUI / "electron" / "node_modules" / "electron" / "dist"},
        {"nome": "pywebview (Python)", "tipo": "painel", "sinal": "http",
         "cmd": [str(venv_py), str(AQUI / "pywebview" / "janela.py"), URL],
         "disco": None, "disco_nota": "Python + pacote pequeno; usa o navegador do sistema"},
        {"nome": "Tauri / wry (Rust)", "tipo": "painel", "sinal": "http",
         "cmd": [str(AQUI / "wry" / "target" / "release" / "painel-wry"), URL],
         "disco": AQUI / "wry" / "target" / "release" / "painel-wry"},
        {"nome": "tkinter (Python)", "tipo": "aviso", "sinal": "stdout",
         "cmd": [str(RAIZ / ".venv" / "bin" / "python"), str(AQUI / "tk" / "aviso.py")],
         "disco": None, "disco_nota": "vem com o Python"},
        {"nome": "egui (Rust)", "tipo": "aviso", "sinal": "stdout",
         "cmd": [str(AQUI / "egui" / "target" / "release" / "aviso-egui")],
         "disco": AQUI / "egui" / "target" / "release" / "aviso-egui"},
    ]


def medir(op, repeticoes=3, assentar=6.0):
    tempos, memorias, procs = [], [], []
    for _ in range(repeticoes):
        PRONTO.clear()
        t0 = time.perf_counter()
        p = subprocess.Popen(op["cmd"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        if op["sinal"] == "http":
            ok = PRONTO.wait(60)
        else:
            ok = False
            fim = time.time() + 60
            while time.time() < fim:
                linha = p.stdout.readline()
                if not linha:
                    break
                if "pronto" in linha:
                    ok = True
                    break
        t = (time.perf_counter() - t0) * 1000
        if ok:
            time.sleep(assentar)
            mem, n = pss_arvore(p.pid)
            tempos.append(t)
            memorias.append(mem)
            procs.append(n)
        try:
            for filho in psutil.Process(p.pid).children(recursive=True):
                filho.kill()
        except psutil.Error:
            pass
        p.kill()
        p.wait()
        time.sleep(1.5)
    if not tempos:
        return {"erro": "não abriu"}
    meio = sorted(range(len(tempos)), key=lambda i: tempos[i])[len(tempos) // 2]
    return {"abrir_ms": tempos[meio], "ram_mb": sorted(memorias)[len(memorias) // 2],
            "processos": procs[meio], "repeticoes": len(tempos)}


def principal():
    servidor = socketserver.ThreadingTCPServer(("127.0.0.1", PORTA), Pagina)
    servidor.daemon_threads = True
    threading.Thread(target=servidor.serve_forever, daemon=True).start()
    perfil = Path(tempfile.mkdtemp(prefix="atalaia-ui-"))
    resultados = {"sistema": f"Linux {os.uname().release}, sessão {os.environ.get('XDG_SESSION_TYPE', '?')}",
                  "opcoes": []}
    try:
        for op in opcoes(perfil):
            if not Path(op["cmd"][0]).exists() and not shutil.which(op["cmd"][0]):
                print(f"[{op['nome']}] pulado: não instalado", flush=True)
                continue
            print(f"[{op['nome']}] medindo…", flush=True)
            r = medir(op)
            r.update({"nome": op["nome"], "tipo": op["tipo"],
                      "disco_mb": tamanho(op["disco"]) if op.get("disco") else None,
                      "disco_nota": op.get("disco_nota")})
            resultados["opcoes"].append(r)
            print(json.dumps(r, ensure_ascii=False), flush=True)
    finally:
        servidor.shutdown()
        shutil.rmtree(perfil, ignore_errors=True)
    (AQUI / "resultados.json").write_text(json.dumps(resultados, indent=2, ensure_ascii=False))
    print("pronto: bench/interface/resultados.json")


if __name__ == "__main__":
    principal()
