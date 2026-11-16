#!/usr/bin/env python3
"""Detector em Python + psutil, nos dois jeitos, para medir no Windows.

--modo atual      como o protótipo atual: process_iter pedindo nome, exe, linha de
                  comando, usuário e hora de criação de TODOS os processos a cada ronda.
--modo otimizado  pede só a lista de PIDs e abre os detalhes apenas dos PIDs novos.

Portas: psutil.net_connections("tcp") (no Windows é uma chamada só ao sistema).
Mesma saída das outras versões: linhas JSON {"ts_ns","tipo","valor","pid"}.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import statistics
import sys
import time

import psutil

INTERPRETADORES = {"python", "python3", "pythonw", "node", "java", "javaw", "cmd", "powershell", "pwsh",
                   "wscript", "cscript", "bash", "sh"}
CAMPOS = ["pid", "name", "exe", "cmdline", "username", "create_time"]


def base(caminho: str) -> str:
    nome = os.path.basename(caminho.replace("\\", "/").removesuffix(" (deleted)")).lower()
    return nome.removesuffix(".exe")


def carregar_lista(caminho):
    nomes, hashes, portas = set(), set(), set()
    with open(caminho, encoding="utf-8") as arquivo:
        for linha in arquivo:
            linha = linha.strip()
            if not linha or linha.startswith("#") or ":" not in linha:
                continue
            tipo, valor = linha.split(":", 1)
            if tipo == "nome":
                nomes.add(valor.lower())
            elif tipo == "hash":
                hashes.add(valor.lower())
            elif tipo == "porta":
                portas.add(int(valor))
    return nomes, hashes, portas


class Detector:
    def __init__(self, nomes, hashes, portas, modo):
        self.nomes, self.hashes, self.portas, self.modo = nomes, hashes, portas, modo
        self.vistos: dict = {}
        self.cache: dict = {}
        self.abertas: set[int] = set()

    def hash_arquivo(self, caminho):
        try:
            st = os.stat(caminho)
        except OSError:
            return None
        chave = (caminho.lower(), st.st_size, st.st_mtime_ns)
        valor = self.cache.get(chave)
        if valor is None:
            try:
                with open(caminho, "rb") as arquivo:
                    valor = hashlib.file_digest(arquivo, "sha256").hexdigest()
            except OSError:
                return None
            self.cache[chave] = valor
        return valor

    def avaliar(self, pid, nome, exe, argv, achados):
        nome = base(nome or "")
        candidatos = {nome}
        if exe:
            candidatos.add(base(exe))
        if argv and argv[0]:
            a0 = base(argv[0])
            candidatos.add(a0)
            if len(argv) > 1 and argv[1] and (a0 in INTERPRETADORES or nome in INTERPRETADORES):
                candidatos.add(base(argv[1]))
                candidatos.add(base(argv[1]).removesuffix(".py"))
        acerto = candidatos & self.nomes
        if acerto:
            achados.append(("processo", min(acerto), pid))
        elif exe and self.hashes:
            valor = self.hash_arquivo(exe)
            if valor in self.hashes:
                achados.append(("hash", valor[:12], pid))

    def varrer(self):
        achados = []
        if self.modo == "atual":
            atuais = set()
            for processo in psutil.process_iter(CAMPOS):
                dados = processo.info
                chave = (dados["pid"], dados["create_time"])
                atuais.add(chave)
                if chave in self.vistos:
                    continue
                self.vistos[chave] = True
                self.avaliar(dados["pid"], dados["name"], dados["exe"], dados["cmdline"], achados)
        else:
            atuais = set(psutil.pids())
            for pid in atuais - self.vistos.keys():
                self.vistos[pid] = True
                try:
                    p = psutil.Process(pid)
                    with p.oneshot():
                        nome = p.name()
                        try:
                            exe = p.exe()
                        except psutil.AccessDenied:
                            exe = ""
                        try:
                            argv = p.cmdline()
                        except psutil.AccessDenied:
                            argv = []
                except psutil.Error:
                    continue
                self.avaliar(pid, nome, exe, argv, achados)
        for chave in [c for c in self.vistos if c not in atuais]:
            del self.vistos[chave]

        abertas = set()
        try:
            for c in psutil.net_connections("tcp"):
                if c.status == psutil.CONN_LISTEN and c.laddr and c.laddr.port in self.portas:
                    abertas.add(c.laddr.port)
        except psutil.Error:
            pass
        for porta in sorted(abertas - self.abertas):
            achados.append(("porta", str(porta), 0))
        self.abertas = abertas
        return achados


def emitir(tipo, valor, pid):
    sys.stdout.write(json.dumps({"ts_ns": time.time_ns(), "tipo": tipo, "valor": valor, "pid": pid}) + "\n")
    sys.stdout.flush()


def principal():
    leitor = argparse.ArgumentParser()
    leitor.add_argument("--lista", required=True)
    leitor.add_argument("--modo", choices=("atual", "otimizado"), default="otimizado")
    leitor.add_argument("--intervalo-ms", type=int, default=1000)
    leitor.add_argument("--bench", type=int, default=0)
    opcoes = leitor.parse_args()
    detector = Detector(*carregar_lista(opcoes.lista), opcoes.modo)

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
    while True:
        time.sleep(opcoes.intervalo_ms / 1000)
        for achado in detector.varrer():
            emitir(*achado)


if __name__ == "__main__":
    try:
        principal()
    except (KeyboardInterrupt, BrokenPipeError):
        pass
