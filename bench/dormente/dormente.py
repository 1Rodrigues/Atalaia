#!/usr/bin/env python3
"""Agente dormindo em Python, igual ao dormente-rs.

  dormente.py udp <porta> [--pesado]
  dormente.py tcp <painel> <pulso_s> [--pesado]
--pesado importa o que o protótipo atual carrega (aiohttp, psutil, cryptography).
"""
import socket
import sys
import time

if "--pesado" in sys.argv:
    import aiohttp, psutil, cryptography.hazmat.primitives.asymmetric.ed25519  # noqa: F401,E401
    sys.argv.remove("--pesado")


def acordou():
    print('{"acordou_ns": %d}' % time.time_ns(), flush=True)
    sys.exit(0)


print('{"pronto": true}', flush=True)
if sys.argv[1] == "udp":
    s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("0.0.0.0", int(sys.argv[2])))
    while True:
        dados, _ = s.recvfrom(512)
        if dados.startswith(b"iniciar"):
            acordou()
else:
    host, porta = sys.argv[2].rsplit(":", 1)
    pulso = int(sys.argv[3])
    c = socket.create_connection((host, int(porta)))
    c.settimeout(pulso or None)
    arq = c.makefile("rb")
    while True:
        try:
            linha = arq.readline()
        except (TimeoutError, socket.timeout):
            c.sendall(b"pulso\n")
            arq = c.makefile("rb")
            continue
        if not linha:
            sys.exit(1)
        if linha.startswith(b"iniciar"):
            acordou()
