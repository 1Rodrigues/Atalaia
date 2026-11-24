#!/usr/bin/env python3
"""psutil usado do jeito barato: só olha processo NOVO.

A versão "psutil" espelha o agente atual: process_iter pedindo nome, exe,
cmdline, usuário e hora de criação de TODOS os processos a cada ronda.
Aqui a ronda pede só a lista de PIDs (barata) e abre os detalhes apenas dos
PIDs que apareceram desde a ronda anterior. Funciona igual no Windows.

Portas: no Windows, psutil.net_connections é barato (uma chamada ao sistema).
No Linux ele varre os descritores de todos os processos para descobrir o
dono de cada conexão; por isso, no Linux, esta versão lê /proc/net/tcp direto.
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
from detector import INTERPRETADORES, base, carregar_lista, emitir  # noqa: E402
from detector import Detector as _Base  # noqa: E402

LINUX = sys.platform.startswith("linux")


class DetectorPsutilOtimizado(_Base):
    def hash_exe_caminho(self, exe: str) -> str | None:
        import hashlib
        try:
            st = os.stat(exe)
        except OSError:
            return None
        chave = (st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns)
        valor = self.cache_hash.get(chave)
        if valor is None:
            try:
                with open(exe, "rb") as arquivo:
                    valor = hashlib.file_digest(arquivo, "sha256").hexdigest()
            except OSError:
                return None
            self.cache_hash[chave] = valor
        return valor

    def varrer(self):
        achados = []
        atuais = set(psutil.pids())
        for pid in atuais - self.vistos.keys():
            self.vistos[pid] = True
            try:
                p = psutil.Process(pid)
                with p.oneshot():
                    nome = (p.name() or "").lower()
                    try:
                        exe = p.exe() or ""
                    except psutil.AccessDenied:
                        exe = ""
                    try:
                        argv = p.cmdline() or []
                    except psutil.AccessDenied:
                        argv = []
            except (psutil.NoSuchProcess, psutil.ZombieProcess):
                continue
            except psutil.AccessDenied:
                continue
            candidatos = {nome}
            if exe:
                candidatos.add(base(exe))
            if argv and argv[0]:
                a0 = base(argv[0])
                candidatos.add(a0)
                if len(argv) > 1 and argv[1] and (a0 in INTERPRETADORES or nome in INTERPRETADORES):
                    candidatos.add(base(argv[1]))
            acerto = candidatos & self.nomes
            if acerto:
                achados.append(("processo", min(acerto), pid))
            elif exe and self.hashes:
                valor = self.hash_exe(pid) if LINUX else self.hash_exe_caminho(exe)
                if valor in self.hashes:
                    achados.append(("hash", valor[:12], pid))
        for pid in [p for p in self.vistos if p not in atuais]:
            del self.vistos[pid]

        if LINUX:
            abertas = self._portas_proc()
        else:
            abertas = set()
            try:
                for c in psutil.net_connections("tcp"):
                    if c.status == psutil.CONN_LISTEN and c.laddr and c.laddr.port in self.portas:
                        abertas.add(c.laddr.port)
            except psutil.Error:
                pass
        for porta in sorted(abertas - self.portas_abertas):
            achados.append(("porta", str(porta), 0))
        self.portas_abertas = abertas
        return achados

    def _portas_proc(self):
        abertas = set()
        for caminho in ("/proc/net/tcp", "/proc/net/tcp6"):
            try:
                with open(caminho) as arquivo:
                    next(arquivo)
                    for linha in arquivo:
                        partes = linha.split()
                        if len(partes) >= 4 and partes[3] == "0A":
                            porta = int(partes[1].rsplit(":", 1)[1], 16)
                            if porta in self.portas:
                                abertas.add(porta)
            except OSError:
                pass
        return abertas


def principal():
    leitor = argparse.ArgumentParser()
    leitor.add_argument("--lista", required=True)
    leitor.add_argument("--intervalo-ms", type=int, default=1000)
    leitor.add_argument("--bench", type=int, default=0)
    opcoes = leitor.parse_args()
    detector = DetectorPsutilOtimizado(*carregar_lista(opcoes.lista))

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
