"""Gera os executáveis do Atalaia para o sistema em que este script roda.

Analogia: a "embalagem para viagem". O PyInstaller junta o Python, as
bibliotecas e o código num arquivo só, para que os computadores do
laboratório não precisem ter Python instalado.

    python empacotamento/construir.py          # gera dist/atalaia-agente e dist/atalaia-painel
    python empacotamento/construir.py --pacote # ...e monta o .zip/.tar.gz com os instaladores

Rode no Windows para gerar os .exe e no Linux para gerar os binários Linux
(o GitHub Actions faz os dois a cada versão — ver .github/workflows).
"""

from __future__ import annotations

import os
import platform
import shutil
import sys
from pathlib import Path

import PyInstaller.__main__

RAIZ = Path(__file__).resolve().parent.parent
WINDOWS = sys.platform.startswith("win")
SEPARADOR = ";" if WINDOWS else ":"          # o PyInstaller usa ; no Windows e : no resto


def construir(nome: str, entrada: str, extras: list[str]):
    opcoes = [
        str(RAIZ / "empacotamento" / entrada),
        "--name", nome, "--onefile", "--noconfirm", "--clean",
        "--paths", str(RAIZ),
        "--distpath", str(RAIZ / "dist"),
        "--workpath", str(RAIZ / "build"),
        "--specpath", str(RAIZ / "build"),
        *extras,
    ]
    if WINDOWS:
        # Esconde a janela preta quando o programa é iniciado pelo sistema (serviço/tarefa),
        # mas mantém a saída quando alguém roda pelo terminal.
        opcoes += ["--hide-console", "hide-early"]
    PyInstaller.__main__.run(opcoes)


def principal():
    construir("atalaia-agente", "entrada_agente.py",
              ["--hidden-import", "mss", "--hidden-import", "PIL.Image", "--hidden-import", "tkinter"])
    construir("atalaia-painel", "entrada_painel.py",
              ["--add-data", f"{RAIZ / 'atalaia' / 'painel' / 'web'}{SEPARADOR}atalaia/painel/web"])

    if "--pacote" in sys.argv:
        sistema = "windows" if WINDOWS else "linux"
        pasta = RAIZ / "dist" / f"atalaia-{sistema}-{platform.machine().lower()}"
        shutil.rmtree(pasta, ignore_errors=True)
        pasta.mkdir(parents=True)
        sufixo = ".exe" if WINDOWS else ""
        for nome in ("atalaia-agente", "atalaia-painel"):
            shutil.copy2(RAIZ / "dist" / f"{nome}{sufixo}", pasta)
        for arquivo in (RAIZ / "instalacao" / sistema).iterdir():
            shutil.copy2(arquivo, pasta)
        shutil.copy2(RAIZ / "docs" / "instalacao.md", pasta / "LEIA-ME-instalacao.md")
        shutil.copy2(RAIZ / "LICENSE", pasta)
        arquivo = shutil.make_archive(str(pasta), "zip" if WINDOWS else "gztar", pasta.parent, pasta.name)
        print("Pacote pronto:", os.path.relpath(arquivo, RAIZ))


if __name__ == "__main__":
    principal()
