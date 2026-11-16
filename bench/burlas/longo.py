#!/usr/bin/env python3
"""Deixa cada agente ligado por um tempo (como numa prova longa) e acompanha memória e CPU.

Procura vazamento de memória e custo acumulado. A cada 10 s, abre um "site de IA" (curl) e um
programa proibido para o agente ter trabalho de verdade, como numa sala com 30 alunos.

Uso: python bench/burlas/longo.py --minutos 20 --agentes rust2,python2
"""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rodar  # noqa: E402
from rodar import Laboratorio, Painel  # noqa: E402

AQUI = Path(__file__).resolve().parent


def ler(pids):
    t = rss = ctx = 0
    for pid in pids:
        try:
            for tk in Path(f"/proc/{pid}/task").iterdir():
                c = (tk / "stat").read_text().rsplit(")", 1)[1].split()
                t += int(c[11]) + int(c[12])
                for l in (tk / "status").read_text().splitlines():
                    if l.startswith(("voluntary_ctxt", "nonvoluntary_ctxt")):
                        ctx += int(l.split()[1])
            rss += next(int(l.split()[1]) for l in Path(f"/proc/{pid}/status").read_text().splitlines() if l.startswith("VmRSS"))
        except (OSError, StopIteration):
            pass
    return t / 100, rss / 1024, ctx


def rodar_um(nome, minutos):
    rodar.AGENTE_CMD, rodar.PADRAO_PKILL = rodar.AGENTES[nome]
    lab = Laboratorio()
    amostras = []
    try:
        lab.montar_rede()
        painel = Painel()
        lab.subir_agente()
        painel.esperar(lambda m: m.get("t") == "ola" and m.get("papel") == "vigia", 20)
        time.sleep(3)
        pids = [lab.pid("agente"), lab.pid("vigia")]
        t0, _, c0 = ler(pids)
        inicio = time.monotonic()
        prox_trabalho = prox_amostra = inicio
        n_trab = 0
        while time.monotonic() - inicio < minutos * 60:
            if time.monotonic() >= prox_trabalho:
                prox_trabalho += 10
                n_trab += 1
                subprocess.run(["curl", "-s", "-m", "5", "-o", "/dev/null", "https://claude.ai"], check=False)
                p = subprocess.Popen([str(lab.ollama), "2"])
                p.wait()
            if time.monotonic() >= prox_amostra:
                prox_amostra += 30
                t, rss, c = ler(pids)
                amostras.append({"s": round(time.monotonic() - inicio), "rss_mb": round(rss, 2), "cpu_s": round(t - t0, 2),
                                 "despertares": c - c0})
            time.sleep(0.2)
        t, rss, c = ler(pids)
        dur = time.monotonic() - inicio
        alertas = sum(1 for m in painel.entre(0) if m.get("t") == "evento" and m.get("tipo") in ("site_ia", "processo"))
        return {"agente": nome, "minutos": minutos, "cpu_pct_medio": round(100 * (t - t0) / dur, 3),
                "despertares_por_s": round((c - c0) / dur, 2), "rss_inicio_mb": amostras[0]["rss_mb"] if amostras else None,
                "rss_fim_mb": round(rss, 2), "trabalhos": n_trab, "alertas_recebidos": alertas, "amostras": amostras}
    finally:
        lab.limpar()


def principal():
    leitor = argparse.ArgumentParser()
    leitor.add_argument("--minutos", type=float, default=20)
    leitor.add_argument("--agentes", default="rust2,python2")
    o = leitor.parse_args()
    arq = AQUI / "longo.json"
    res = [x for x in (json.loads(arq.read_text()) if arq.exists() else []) if x["agente"] not in o.agentes.split(",")]
    for nome in o.agentes.split(","):
        print(f"[{nome}] {o.minutos} min…", flush=True)
        r = rodar_um(nome, o.minutos)
        res.append(r)
        arq.write_text(json.dumps(res, indent=2, ensure_ascii=False))
        print(json.dumps({k: v for k, v in r.items() if k != "amostras"}, ensure_ascii=False), flush=True)
    (AQUI / "longo.json").write_text(json.dumps(res, indent=2, ensure_ascii=False))
    print("pronto: bench/burlas/longo.json")


if __name__ == "__main__":
    principal()
