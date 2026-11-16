#!/usr/bin/env python3
"""Quanto pesa o agente enquanto espera a prova começar, e quanto demora para acordar.

Para cada variante: 60 s parado medindo CPU, memória e despertares do processador
(trocas de contexto: cada uma é uma vez que o processo acordou o processador).
Depois sobe 30 agentes de cada tipo, manda "iniciar" para todos e mede o despertar.

Uso: python bench/dormente/medir.py [--segundos 60]
"""

from __future__ import annotations

import argparse
import json
import socket
import statistics
import subprocess
import sys
import threading
import time
from pathlib import Path

AQUI = Path(__file__).resolve().parent
RAIZ = AQUI.parent.parent
PY = str(RAIZ / ".venv" / "bin" / "python")
RS = str(AQUI / "rust" / "target" / "release" / "dormente-rs")
DORM_PY = str(AQUI / "dormente.py")
PORTA_TCP = 7790
TICKS = 100


class PainelFalso:
    """Aceita conexões, lê os sinais de vida e manda "iniciar" quando pedido."""

    def __init__(self):
        self.srv = socket.create_server(("127.0.0.1", PORTA_TCP), reuse_port=True, backlog=256)
        self.conexoes: list[socket.socket] = []
        self.pulsos = 0
        self.lock = threading.Lock()
        threading.Thread(target=self._aceitar, daemon=True).start()

    def _aceitar(self):
        while True:
            c, _ = self.srv.accept()
            with self.lock:
                self.conexoes.append(c)
            threading.Thread(target=self._ler, args=(c,), daemon=True).start()

    def _ler(self, c):
        try:
            while True:
                d = c.recv(256)
                if not d:
                    return
                with self.lock:
                    self.pulsos += d.count(b"pulso")
        except OSError:
            pass

    def iniciar_todos(self):
        with self.lock:
            cs = list(self.conexoes)
        t0 = time.time_ns()
        for c in cs:
            try:
                c.sendall(b"iniciar\n")
            except OSError:
                pass
        return t0

    def fechar_todos(self):
        with self.lock:
            for c in self.conexoes:
                c.close()
            self.conexoes.clear()


def comando(nome, porta_udp=7800):
    lang, modo, pulso, *resto = nome.split(":")
    if lang == "rust":
        base = [RS]
    else:
        base = [PY, DORM_PY]
    if modo == "udp":
        args = base + ["udp", str(porta_udp)]
    else:
        args = base + ["tcp", f"127.0.0.1:{PORTA_TCP}", pulso]
    if "pesado" in resto:
        args.append("--pesado")
    return args


def ler_proc(pid):
    tempo = ctx = 0
    tarefas = Path(f"/proc/{pid}/task")
    for t in tarefas.iterdir():
        try:
            campos = (t / "stat").read_text().rsplit(")", 1)[1].split()
            tempo += int(campos[11]) + int(campos[12])
            for linha in (t / "status").read_text().splitlines():
                if linha.startswith(("voluntary_ctxt_switches", "nonvoluntary_ctxt_switches")):
                    ctx += int(linha.split()[1])
        except OSError:
            pass
    status = Path(f"/proc/{pid}/status").read_text()
    rss = next(int(l.split()[1]) for l in status.splitlines() if l.startswith("VmRSS")) / 1024
    threads = next(int(l.split()[1]) for l in status.splitlines() if l.startswith("Threads"))
    pss = next(int(l.split()[1]) for l in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines() if l.startswith("Pss:")) / 1024
    return tempo / TICKS, ctx, rss, pss, threads


def subir(nome, porta_udp=7800):
    p = subprocess.Popen(comando(nome, porta_udp), stdout=subprocess.PIPE, text=True)
    assert "pronto" in p.stdout.readline()
    return p


def medir_parado(nome, segundos):
    p = subir(nome)
    time.sleep(2)
    t0, c0, *_ = ler_proc(p.pid)
    inicio = time.monotonic()
    time.sleep(segundos)
    t1, c1, rss, pss, threads = ler_proc(p.pid)
    dur = time.monotonic() - inicio
    p.kill()
    p.wait()
    return {"cpu_pct": round(100 * (t1 - t0) / dur, 4), "despertares_por_s": round((c1 - c0) / dur, 3),
            "rss_mb": round(rss, 2), "pss_mb": round(pss, 2), "threads": threads, "segundos": round(dur)}


def medir_despertar(painel, nome, n=30):
    procs = []
    for i in range(n):
        procs.append(subir(nome, 7800 + i))
    time.sleep(3)
    rss_total = sum(ler_proc(p.pid)[2] for p in procs)
    pss_total = sum(ler_proc(p.pid)[3] for p in procs)
    if ":udp:" in nome:
        s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        t0 = time.time_ns()
        for i in range(n):
            s.sendto(b"iniciar", ("127.0.0.1", 7800 + i))
    else:
        t0 = painel.iniciar_todos()
    lat = []
    for p in procs:
        linha = p.stdout.readline()
        try:
            lat.append((json.loads(linha)["acordou_ns"] - t0) / 1e6)
        except (json.JSONDecodeError, KeyError):
            pass
        p.wait(timeout=5)
    painel.fechar_todos()
    return {"agentes": n, "acordaram": len(lat), "mediana_ms": round(statistics.median(lat), 2),
            "max_ms": round(max(lat), 2), "rss_total_mb": round(rss_total, 1), "pss_total_mb": round(pss_total, 1)}


def principal():
    leitor = argparse.ArgumentParser()
    leitor.add_argument("--segundos", type=int, default=60)
    opcoes = leitor.parse_args()
    painel = PainelFalso()
    variantes = ["rust:udp:0", "rust:tcp:0", "rust:tcp:30", "rust:tcp:2",
                 "py:udp:0", "py:tcp:30", "py:tcp:2", "py:tcp:2:pesado"]
    res = {"parado": {}, "despertar": {}}
    for v in variantes:
        print(f"[{v}] parado {opcoes.segundos} s…", flush=True)
        res["parado"][v] = medir_parado(v, opcoes.segundos)
        painel.fechar_todos()
        print(json.dumps(res["parado"][v]), flush=True)
    for v in ["rust:udp:0", "rust:tcp:30", "py:udp:0", "py:tcp:30"]:
        print(f"[{v}] 30 agentes acordando…", flush=True)
        res["despertar"][v] = medir_despertar(painel, v)
        print(json.dumps(res["despertar"][v]), flush=True)
    (AQUI / "resultados.json").write_text(json.dumps(res, indent=2))
    print("pronto: bench/dormente/resultados.json")


if __name__ == "__main__":
    principal()
