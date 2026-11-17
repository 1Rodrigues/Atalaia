#!/usr/bin/env python3
"""Painel de teste: recebe o agente, imprime tudo com a hora de chegada e acusa silêncio.

Cada linha que chega vira uma linha JSON no stdout com "chegou_ns". Se uma máquina passa
LIMITE segundos sem sinal de vida (de nenhum dos dois processos), sai um alerta "sem_pulso";
quando o sinal volta, sai "voltou". Só biblioteca padrão.
"""

import asyncio
import json
import sys
import time

LIMITE = float(sys.argv[1]) if len(sys.argv) > 1 else 3.0
ultimo: dict[str, float] = {}
calado: set[str] = set()
vistos: set[tuple] = set()


def sair(obj):
    obj["chegou_ns"] = time.time_ns()
    sys.stdout.write(json.dumps(obj, ensure_ascii=False) + "\n")
    sys.stdout.flush()


async def cliente(leitor, escritor):
    while True:
        linha = await leitor.readline()
        if not linha:
            break
        try:
            msg = json.loads(linha)
        except json.JSONDecodeError:
            continue
        maquina = msg.get("maquina", "?")
        ultimo[maquina] = time.monotonic()
        if "seq" in msg:
            try:
                escritor.write(f"ok {msg['seq']}\n".encode())
            except Exception:
                pass
            chave = (maquina, msg.get("papel"), msg.get("pid_inicio"), msg["seq"], msg.get("ts_ns"))
            if msg.get("t") == "evento":
                if chave in vistos:
                    continue  # reenvio de algo que já chegou
                vistos.add(chave)
        if maquina in calado:
            calado.discard(maquina)
            sair({"t": "alerta", "tipo": "voltou", "maquina": maquina})
        if msg.get("t") != "pulso" or msg.get("fila"):
            sair(msg)
    escritor.close()


async def vigiar():
    while True:
        await asyncio.sleep(0.1)
        agora = time.monotonic()
        for maquina, t in ultimo.items():
            if maquina not in calado and agora - t > LIMITE:
                calado.add(maquina)
                sair({"t": "alerta", "tipo": "sem_pulso", "maquina": maquina, "segundos": round(agora - t, 2)})


async def principal():
    servidor = await asyncio.start_server(cliente, "0.0.0.0", 7777)
    sair({"t": "painel_pronto"})
    async with servidor:
        await asyncio.gather(servidor.serve_forever(), vigiar())


asyncio.run(principal())
