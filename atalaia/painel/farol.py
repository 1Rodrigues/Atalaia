"""Farol: responde aos agentes que perguntam "onde está o painel?".

Analogia: o agente grita no corredor (broadcast UDP) "tem painel aí?" e o
farol responde só para ele, assinando a resposta com o segredo do
laboratório. Assim o técnico não precisa digitar o IP do professor em
cada máquina, e um computador qualquer não consegue responder no lugar
do painel (a assinatura não bateria).
"""

from __future__ import annotations

import asyncio
import json
import logging

from ..comum import pareamento, protocolo as P

log = logging.getLogger("atalaia.farol")


class Farol(asyncio.DatagramProtocol):
    def __init__(self, token: str, porta_agentes: int):
        self.token, self.porta_agentes = token, porta_agentes
        self.transporte = None

    def connection_made(self, transporte):
        self.transporte = transporte

    def datagram_received(self, dados: bytes, origem):
        try:
            pergunta = json.loads(dados.decode("utf-8"))
            if pergunta.get("atalaia") != P.VERSAO_PROTOCOLO or pergunta.get("q") != "onde":
                return
            nonce = str(pergunta["nonce"])[:64]
        except (ValueError, KeyError, UnicodeDecodeError):
            return                                   # não é para nós: silêncio
        resposta = {"atalaia": P.VERSAO_PROTOCOLO, "porta": self.porta_agentes, "nonce": nonce,
                    "mac": pareamento.assinar(self.token, f"{nonce}|{self.porta_agentes}")}
        self.transporte.sendto(json.dumps(resposta).encode(), origem)


async def iniciar(token: str, porta_agentes: int, porta: int = P.PORTA_DESCOBERTA):
    """Liga o farol; se a porta estiver ocupada, o painel segue sem ele."""
    try:
        transporte, _ = await asyncio.get_running_loop().create_datagram_endpoint(
            lambda: Farol(token, porta_agentes), local_addr=("0.0.0.0", porta))
        return transporte
    except OSError as erro:
        log.warning("farol desligado (porta %s): %s — informe o IP do painel na instalação dos agentes",
                    porta, erro)
        return None
