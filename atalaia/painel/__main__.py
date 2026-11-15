"""Executável do painel do professor:  atalaia-painel  (ou  python -m atalaia.painel)."""

from __future__ import annotations

import argparse
import asyncio
import logging
import webbrowser

from .. import __version__
from ..comum import protocolo as P
from ..comum.caminhos import pasta_painel
from .servidor import Painel


def principal(argumentos=None):
    leitor = argparse.ArgumentParser(prog="atalaia-painel",
                                     description="Painel do professor do Atalaia.")
    leitor.add_argument("--porta", type=int, default=P.PORTA_PAINEL,
                        help="porta da interface (somente 127.0.0.1)")
    leitor.add_argument("--porta-agentes", type=int, default=P.PORTA_AGENTES,
                        help="porta TLS em que os agentes se conectam")
    leitor.add_argument("--sem-navegador", action="store_true",
                        help="não abrir o navegador automaticamente")
    leitor.add_argument("--codigo", action="store_true",
                        help="apenas mostrar o código de pareamento e sair")
    leitor.add_argument("--versao", action="version", version=__version__)
    opcoes = leitor.parse_args(argumentos)

    logging.basicConfig(level=logging.INFO, format="%(asctime)s %(name)s: %(message)s",
                        datefmt="%H:%M:%S")
    painel = Painel(pasta_painel(), opcoes.porta, opcoes.porta_agentes)
    if opcoes.codigo:
        print(painel.central.codigo_pareamento())
        return

    async def rodar():
        await painel.iniciar()
        endereco = f"http://127.0.0.1:{opcoes.porta}"
        print(f"\n  Atalaia {__version__} — painel do professor")
        print(f"  Interface:            {endereco}")
        print(f"  Código de pareamento: {painel.central.codigo_pareamento()}")
        print("  (Ctrl+C para encerrar)\n")
        if not opcoes.sem_navegador:
            webbrowser.open(endereco)
        try:
            await asyncio.Event().wait()             # fica no ar até ser interrompido
        finally:
            await painel.parar()

    try:
        asyncio.run(rodar())
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    principal()
