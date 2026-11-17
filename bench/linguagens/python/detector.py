#!/usr/bin/env python3
"""Detector de referência em Python puro (lê /proc direto, sem bibliotecas).

Mesma especificação das versões em Go e Rust:
- a cada ronda, lê nome (comm), executável e linha de comando de cada processo;
- confere os nomes com a lista; se nenhum nome bate, confere o SHA-256 do
  executável (calculado só para processo novo e guardado em cache);
- lê /proc/net/tcp e tcp6 atrás de portas em escuta da lista;
- cada achado sai como uma linha JSON com o horário (ns).

Uso:
    detector.py --lista lista.txt --intervalo-ms 1000
    detector.py --lista lista.txt --bench 300
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import statistics
import sys
import time

INTERPRETADORES = {"python", "python3", "node", "java", "bash", "sh"}


def base(caminho: str) -> str:
    return os.path.basename(caminho.removesuffix(" (deleted)")).lower()


def carregar_lista(caminho: str):
    nomes, hashes, portas = set(), set(), set()
    with open(caminho, encoding="utf-8") as arquivo:
        for linha in arquivo:
            linha = linha.strip()
            if not linha or linha.startswith("#"):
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
    def __init__(self, nomes, hashes, portas):
        self.nomes, self.hashes, self.portas = nomes, hashes, portas
        self.vistos: dict[int, tuple[str, str]] = {}
        self.cache_hash: dict[tuple, str] = {}
        self.portas_abertas: set[int] = set()

    def hash_exe(self, pid: int) -> str | None:
        caminho = f"/proc/{pid}/exe"
        try:
            st = os.stat(caminho)
        except OSError:
            return None
        chave = (st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns)
        valor = self.cache_hash.get(chave)
        if valor is None:
            try:
                with open(caminho, "rb") as arquivo:
                    valor = hashlib.file_digest(arquivo, "sha256").hexdigest()
            except OSError:
                return None
            self.cache_hash[chave] = valor
        return valor

    def varrer(self) -> list[tuple[str, str, int]]:
        achados = []
        atuais = set()
        for entrada in os.scandir("/proc"):
            nome = entrada.name
            if not nome.isdigit():
                continue
            pid = int(nome)
            pasta = "/proc/" + nome
            try:
                exe = os.readlink(pasta + "/exe")
            except OSError:
                exe = ""
            try:
                with open(pasta + "/comm", "rb") as arquivo:
                    comm = arquivo.read().strip().decode(errors="replace")
            except OSError:
                continue
            atuais.add(pid)
            chave = (comm, exe)
            if self.vistos.get(pid) == chave:
                continue
            self.vistos[pid] = chave
            candidatos = {comm.lower()}
            if exe:
                candidatos.add(base(exe))
            try:
                with open(pasta + "/cmdline", "rb") as arquivo:
                    argv = arquivo.read().split(b"\0")
            except OSError:
                argv = []
            if argv and argv[0]:
                a0 = base(argv[0].decode(errors="replace"))
                candidatos.add(a0)
                if len(argv) > 1 and argv[1] and (a0 in INTERPRETADORES or comm.lower() in INTERPRETADORES):
                    candidatos.add(base(argv[1].decode(errors="replace")))
            acerto = candidatos & self.nomes
            if acerto:
                achados.append(("processo", min(acerto), pid))
            elif exe and self.hashes:
                valor = self.hash_exe(pid)
                if valor in self.hashes:
                    achados.append(("hash", valor[:12], pid))
        for pid in [p for p in self.vistos if p not in atuais]:
            del self.vistos[pid]

        abertas = set()
        for caminho in ("/proc/net/tcp", "/proc/net/tcp6"):
            try:
                with open(caminho) as arquivo:
                    next(arquivo)
                    for linha in arquivo:
                        partes = linha.split()
                        if len(partes) < 4 or partes[3] != "0A":
                            continue
                        porta = int(partes[1].rsplit(":", 1)[1], 16)
                        if porta in self.portas:
                            abertas.add(porta)
            except OSError:
                pass
        for porta in sorted(abertas - self.portas_abertas):
            achados.append(("porta", str(porta), 0))
        self.portas_abertas = abertas
        return achados


def emitir(tipo, valor, pid):
    sys.stdout.write(json.dumps({"ts_ns": time.time_ns(), "tipo": tipo, "valor": valor, "pid": pid}) + "\n")
    sys.stdout.flush()


def principal():
    leitor = argparse.ArgumentParser()
    leitor.add_argument("--lista", required=True)
    leitor.add_argument("--intervalo-ms", type=int, default=1000)
    leitor.add_argument("--bench", type=int, default=0)
    opcoes = leitor.parse_args()
    detector = Detector(*carregar_lista(opcoes.lista))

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
