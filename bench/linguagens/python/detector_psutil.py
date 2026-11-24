#!/usr/bin/env python3
"""Mesma especificação, do jeito que o agente atual faz: psutil.

Espelha atalaia/agente/detectores/processos.py: process_iter com os mesmos
campos a cada ronda e avaliação só de processo novo (pid + hora de criação).
Portas: psutil.net_connections("tcp").
"""

from __future__ import annotations

import argparse
import json
import os
import statistics
import sys
import time

import psutil

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from detector import INTERPRETADORES, Detector, base, carregar_lista, emitir  # noqa: E402

CAMPOS = ["pid", "name", "exe", "cmdline", "username", "create_time"]


class DetectorPsutil(Detector):
    def varrer(self):
        achados = []
        atuais = set()
        for processo in psutil.process_iter(CAMPOS):
            dados = processo.info
            chave = (dados["pid"], dados["create_time"])
            atuais.add(chave)
            if chave in self.vistos:
                continue
            self.vistos[chave] = True
            nome = (dados["name"] or "").lower()
            candidatos = {nome}
            exe = dados["exe"] or ""
            if exe:
                candidatos.add(base(exe))
            argv = dados["cmdline"] or []
            if argv and argv[0]:
                a0 = base(argv[0])
                candidatos.add(a0)
                if len(argv) > 1 and argv[1] and (a0 in INTERPRETADORES or nome in INTERPRETADORES):
                    candidatos.add(base(argv[1]))
            acerto = candidatos & self.nomes
            if acerto:
                achados.append(("processo", min(acerto), dados["pid"]))
            elif exe and self.hashes:
                valor = self.hash_exe(dados["pid"])
                if valor in self.hashes:
                    achados.append(("hash", valor[:12], dados["pid"]))
        for chave in [c for c in self.vistos if c not in atuais]:
            del self.vistos[chave]

        abertas = set()
        try:
            for conexao in psutil.net_connections("tcp"):
                if conexao.status == psutil.CONN_LISTEN and conexao.laddr and conexao.laddr.port in self.portas:
                    abertas.add(conexao.laddr.port)
        except psutil.Error:
            pass
        for porta in sorted(abertas - self.portas_abertas):
            achados.append(("porta", str(porta), 0))
        self.portas_abertas = abertas
        return achados


def principal():
    leitor = argparse.ArgumentParser()
    leitor.add_argument("--lista", required=True)
    leitor.add_argument("--intervalo-ms", type=int, default=1000)
    leitor.add_argument("--bench", type=int, default=0)
    opcoes = leitor.parse_args()
    detector = DetectorPsutil(*carregar_lista(opcoes.lista))

    inicio = time.perf_counter()
    iniciais = detector.varrer()
    frio = (time.perf_counter() - inicio) * 1000

    if opcoes.bench:
        tempos = []
        for _ in range(opcoes.bench):
            t = time.perf_counter()
            detector.varrer()
            tempos.append((time.perf_counter() - t) * 1000)
        tempos.sort()
        print(json.dumps({"frio_ms": frio, "mediana_ms": statistics.median(tempos),
                          "p95_ms": tempos[int(len(tempos) * 0.95) - 1],
                          "media_ms": statistics.fmean(tempos), "n": len(tempos)}))
        return

    print(json.dumps({"pronto": True, "ts_ns": time.time_ns(), "frio_ms": frio}), flush=True)
    for achado in iniciais:
        emitir(*achado)
    intervalo = opcoes.intervalo_ms / 1000
    while True:
        time.sleep(intervalo)
        for achado in detector.varrer():
            emitir(*achado)


if __name__ == "__main__":
    try:
        principal()
    except (KeyboardInterrupt, BrokenPipeError):
        pass
