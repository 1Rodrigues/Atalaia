#!/usr/bin/env python3
"""Mede o detector no Windows: Go × Python+psutil (atual) × Python+psutil (otimizado).

Uso (PowerShell, na pasta do kit):
    py -m pip install psutil
    py rodar_windows.py            (≈ 10 min)
    py rodar_windows.py --rapido   (≈ 3 min)

No fim imprime uma tabela e grava resultados-windows.json. Mande os dois para a equipe.
Se existir detector-rust.exe na pasta, ele entra na comparação também.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import queue
import random
import shutil
import socket
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

import psutil

AQUI = Path(__file__).resolve().parent
PY = sys.executable

NOMES = """chatgpt claude gemini copilot perplexity deepseek grok lechat poe phind qwen kimi blackbox
cursor windsurf codeium tabnine continue cody supermaven amazonq cline aider
ollama lmstudio lm-studio gpt4all jan llama-server llama-cli koboldcpp
ngrok cloudflared tmate anydesk teamviewer rustdesk code-tunnel
whatsapp telegram discord signal slack virtualbox vboxmanage vmware vmplayer""".split()


def versoes():
    v = {
        "python-psutil (atual)": [PY, str(AQUI / "detector_psutil.py"), "--modo", "atual"],
        "python-psutil (otimizado)": [PY, str(AQUI / "detector_psutil.py"), "--modo", "otimizado"],
        "go": [str(AQUI / "detector-go.exe")],
    }
    if (AQUI / "detector-rust.exe").exists():
        v["rust"] = [str(AQUI / "detector-rust.exe")]
    return v


VERSOES = versoes()


def preparar(pasta: Path):
    dorme = AQUI / "dorme.exe"
    ollama = pasta / "ollama.exe"
    shutil.copy(dorme, ollama)
    editor = pasta / "editor.exe"                       # bytes extras no fim: hash único, nome inocente
    editor.write_bytes(dorme.read_bytes() + os.urandom(64))
    hash_editor = hashlib.sha256(editor.read_bytes()).hexdigest()
    lista = pasta / "lista.txt"
    lista.write_text("\n".join([f"nome:{n}" for n in NOMES] + [f"hash:{hash_editor}", "porta:11434",
                                                                "porta:1234"]) + "\n", encoding="utf-8")
    return lista, ollama, editor


class Rodando:
    def __init__(self, nome, lista, intervalo_ms):
        self.proc = subprocess.Popen(VERSOES[nome] + ["--lista", str(lista), "--intervalo-ms", str(intervalo_ms)],
                                     stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, bufsize=1)
        self.ps = psutil.Process(self.proc.pid)
        self.fila: queue.Queue = queue.Queue()
        threading.Thread(target=self._ler, daemon=True).start()
        if not self.esperar(lambda m: m.get("pronto"), 300):
            raise RuntimeError(f"{nome} não ficou pronto")

    def _ler(self):
        for linha in self.proc.stdout:
            try:
                self.fila.put(json.loads(linha))
            except json.JSONDecodeError:
                pass

    def esperar(self, condicao, prazo=10.0):
        fim = time.monotonic() + prazo
        while time.monotonic() < fim:
            try:
                msg = self.fila.get(timeout=max(0.01, fim - time.monotonic()))
            except queue.Empty:
                return None
            if condicao(msg):
                return msg
        return None

    def cpu_s(self):
        t = self.ps.cpu_times()
        return t.user + t.system

    def parar(self):
        self.proc.kill()
        self.proc.wait()


def medir_rondas(nome, lista, n):
    saida = subprocess.run(VERSOES[nome] + ["--lista", str(lista), "--bench", str(n)],
                           capture_output=True, text=True, timeout=1800, check=True).stdout
    return json.loads(saida.strip().splitlines()[-1])


def medir_consumo(nome, lista, intervalo_ms, segundos):
    r = Rodando(nome, lista, intervalo_ms)
    try:
        time.sleep(1)
        c0, t0 = r.cpu_s(), time.monotonic()
        time.sleep(segundos)
        c1, t1 = r.cpu_s(), time.monotonic()
        mem = r.ps.memory_info()
        pico = getattr(mem, "peak_wset", mem.rss)
        return {"cpu_pct": 100 * (c1 - c0) / (t1 - t0), "rss_mb": mem.rss / 2**20, "pico_mb": pico / 2**20}
    finally:
        r.parar()


def medir_latencias(nome, lista, ollama, editor, repeticoes):
    r = Rodando(nome, lista, 1000)
    res = {"processo": [], "hash": [], "porta": []}
    try:
        for _ in range(repeticoes):
            for tipo in ("processo", "hash", "porta"):
                time.sleep(random.uniform(0.2, 1.2))
                if tipo == "porta":
                    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
                    s.bind(("127.0.0.1", 11434))
                    t0 = time.time_ns()
                    s.listen()
                    msg = r.esperar(lambda m: m.get("tipo") == "porta" and m.get("valor") == "11434")
                    s.close()
                else:
                    t0 = time.time_ns()
                    p = subprocess.Popen([str(ollama if tipo == "processo" else editor), "30"])
                    msg = r.esperar(lambda m, pid=p.pid: m.get("tipo") == tipo and m.get("pid") == pid)
                    p.kill()
                    p.wait()
                res[tipo].append(None if msg is None else (msg["ts_ns"] - t0) / 1e6)
                time.sleep(1.3)
    finally:
        r.parar()
    return res


def resumir(valores):
    ok = [v for v in valores if v is not None]
    return {"mediana_ms": statistics.median(ok) if ok else None, "max_ms": max(ok) if ok else None,
            "pegos": len(ok), "total": len(valores)}


def tabela(resultados):
    def f(v, c=1):
        return "—" if v is None else f"{v:.{c}f}".replace(".", ",")
    linhas = ["| Versão | Ronda (mediana) | Com carga | 1ª ronda | CPU 1 s | CPU 100 ms | CPU 1 s c/ carga | RAM | Alerta (processo/hash/porta) |",
              "|---|---|---|---|---|---|---|---|---|"]
    for nome, r in resultados["versoes"].items():
        lat = " / ".join(f"{f(r['latencia'][t]['mediana_ms'], 0)} ms {r['latencia'][t]['pegos']}/{r['latencia'][t]['total']}"
                         for t in ("processo", "hash", "porta"))
        linhas.append(f"| {nome} | {f(r['rondas']['mediana_ms'])} ms | {f(r.get('rondas_carga', {}).get('mediana_ms'))} ms | "
                      f"{f(r['rondas']['frio_ms'], 0)} ms | {f(r['consumo_1s']['cpu_pct'], 2)} % | "
                      f"{f(r['consumo_100ms']['cpu_pct'], 1)} % | {f(r.get('consumo_1s_carga', {}).get('cpu_pct'), 2)} % | "
                      f"{f(r['consumo_1s']['rss_mb'])} MB | {lat} |")
    return "\n".join(linhas)


def principal():
    leitor = argparse.ArgumentParser()
    leitor.add_argument("--rapido", action="store_true")
    leitor.add_argument("--carga", type=int, default=500, help="processos extras na fase com carga")
    opcoes = leitor.parse_args()
    rondas, segs, reps = (100, 8, 4) if opcoes.rapido else (300, 20, 10)

    with socket.socket() as s:
        if s.connect_ex(("127.0.0.1", 11434)) == 0:
            sys.exit("a porta 11434 já está em uso; feche o Ollama e rode de novo")

    pasta = Path(tempfile.mkdtemp(prefix="atalaia-bench-"))
    lista, ollama, editor = preparar(pasta)
    resultados = {"maquina": {"sistema": platform.platform(), "cpu": platform.processor(),
                              "nucleos": os.cpu_count(), "ram_gb": round(psutil.virtual_memory().total / 2**30, 1),
                              "processos": len(psutil.pids()), "python": platform.python_version(),
                              "psutil": psutil.__version__}, "versoes": {}}
    print(json.dumps(resultados["maquina"], ensure_ascii=False), flush=True)
    try:
        for nome in VERSOES:
            print(f"[{nome}] rondas, consumo e tempo até o alerta…", flush=True)
            r = resultados["versoes"][nome] = {}
            r["rondas"] = medir_rondas(nome, lista, rondas)
            r["consumo_1s"] = medir_consumo(nome, lista, 1000, segs)
            r["consumo_100ms"] = medir_consumo(nome, lista, 100, segs // 2)
            r["latencia"] = {t: resumir(v) for t, v in medir_latencias(nome, lista, ollama, editor, reps).items()}
            print(json.dumps(r, ensure_ascii=False), flush=True)

        print(f"subindo +{opcoes.carga} processos para simular carga…", flush=True)
        carga = [subprocess.Popen([str(AQUI / "dorme.exe"), "900"]) for _ in range(opcoes.carga)]
        try:
            time.sleep(3)
            resultados["maquina"]["processos_com_carga"] = len(psutil.pids())
            for nome in VERSOES:
                print(f"[{nome}] com carga…", flush=True)
                r = resultados["versoes"][nome]
                r["rondas_carga"] = medir_rondas(nome, lista, rondas)
                r["consumo_1s_carga"] = medir_consumo(nome, lista, 1000, segs)
        finally:
            for p in carga:
                p.kill()
            for p in carga:
                p.wait()
    finally:
        shutil.rmtree(pasta, ignore_errors=True)

    (AQUI / "resultados-windows.json").write_text(json.dumps(resultados, indent=2, ensure_ascii=False), encoding="utf-8")
    print()
    print(tabela(resultados))
    print("\npronto: resultados-windows.json")


if __name__ == "__main__":
    principal()
