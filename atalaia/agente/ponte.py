"""Ponte entre o núcleo e o auxiliar de tela.

Analogia: o núcleo trabalha "no porão" (como serviço do sistema) e não
enxerga a tela nem consegue abrir janelas. O auxiliar trabalha "na sala",
dentro da sessão do estudante. A ponte é o interfone entre os dois: uma
conexão local (127.0.0.1) que nunca sai da máquina.

Como o auxiliar roda na conta do estudante, o núcleo confere QUEM está do
outro lado do interfone: descobre o processo dono da conexão e verifica
se é mesmo o executável do Atalaia. Um programa qualquer que tente se
passar pelo auxiliar (para mandar matrícula falsa ou tela falsa) é
recusado e vira ocorrência.
"""

from __future__ import annotations

import asyncio
import json
import os
import secrets
import sys

import psutil

from ..comum import protocolo as P


def processo_do_par(porta_do_par: int, porta_local: int) -> psutil.Process | None:
    """Acha o processo dono da outra ponta de uma conexão local."""
    try:
        for conexao in psutil.net_connections(kind="tcp4"):
            if (conexao.laddr and conexao.laddr.port == porta_do_par and conexao.raddr
                    and conexao.raddr.port == porta_local and conexao.pid):
                return psutil.Process(conexao.pid)
    except (psutil.Error, OSError):
        pass
    return None


def _invoca_auxiliar(argumentos: list[str]) -> bool:
    """A linha de comando é exatamente a do auxiliar (fora do executável congelado)?

    Aceita ``python -m atalaia.agente auxiliar``, ``python -m atalaia.agente.auxiliar``
    e o script instalado ``atalaia-agente auxiliar``. Antes bastava a palavra
    "atalaia" aparecer em qualquer lugar — até no caminho do ambiente virtual.
    """
    resto = argumentos[1:]
    for posicao in range(len(resto) - 1):
        if resto[posicao] == "-m":
            modulo, depois = resto[posicao + 1], resto[posicao + 2:posicao + 3]
            return modulo == "atalaia.agente.auxiliar" or (modulo == "atalaia.agente" and depois == ["auxiliar"])
    if len(resto) >= 2 and os.path.basename(resto[0]).lower() in ("atalaia-agente", "atalaia-agente.exe"):
        return resto[1] == "auxiliar"
    return False


def par_legitimo(processo: psutil.Process | None) -> bool | None:
    """True = é o Atalaia; False = é outro programa; None = não deu para saber."""
    if processo is None:
        return None
    try:
        mesmo_executavel = os.path.realpath(processo.exe()) == os.path.realpath(sys.executable)
        if getattr(sys, "frozen", False):
            return mesmo_executavel
        return mesmo_executavel and _invoca_auxiliar(processo.cmdline())
    except psutil.Error:
        return None


def nome_do_processo(processo: psutil.Process | None) -> str:
    try:
        return processo.name() if processo is not None else "processo não identificado"
    except psutil.Error:
        return "processo já encerrado"


class PonteAuxiliar:
    def __init__(self, nucleo, porta: int):
        self.nucleo, self.porta = nucleo, porta
        self.escritor: asyncio.StreamWriter | None = None
        self.usuario: str | None = None
        self.pendentes: dict[str, asyncio.Future] = {}

    @property
    def conectado(self) -> bool:
        return self.escritor is not None

    async def rodar(self):
        try:
            servidor = await asyncio.start_server(self._atender, "127.0.0.1", self.porta,
                                                  limit=16 * 1024 * 1024)
        except OSError:
            return                                     # porta ocupada: segue sem auxiliar
        async with servidor:
            await servidor.serve_forever()

    async def _enviar(self, mensagem: dict):
        if self.escritor is None:
            return
        try:
            self.escritor.write(json.dumps(mensagem).encode() + b"\n")
            await self.escritor.drain()
        except (OSError, ConnectionError):
            self.escritor = None

    async def enviar_sessao(self):
        """Conta ao auxiliar se há avaliação — só o mínimo que ele precisa saber."""
        sessao = self.nucleo.sessao
        resumo = None
        if sessao:
            politica = sessao["politica"]
            resumo = {"nome": sessao["nome"], "pedir_matricula": politica.get("pedir_matricula", True),
                      "palavras_janela": politica.get("palavras_janela", []),
                      "permitir_captura": politica.get("permitir_captura", True)}
        await self._enviar({"t": "sessao", "sessao": resumo})

    async def pedir(self, pedido: dict, espera: float = 10.0) -> dict:
        identificador = secrets.token_hex(6)
        futuro = asyncio.get_running_loop().create_future()
        self.pendentes[identificador] = futuro
        await self._enviar({"t": "comando", "id": identificador, **pedido})
        try:
            resposta = await asyncio.wait_for(futuro, espera)
            return {k: v for k, v in resposta.items() if k not in ("t", "id")}
        except asyncio.TimeoutError:
            return {"ok": False, "erro": "o auxiliar de tela não respondeu"}
        finally:
            self.pendentes.pop(identificador, None)

    async def _atender(self, leitor: asyncio.StreamReader, escritor: asyncio.StreamWriter):
        porta_do_par = escritor.get_extra_info("peername")[1]
        processo = await asyncio.to_thread(processo_do_par, porta_do_par, self.porta)
        veredito = par_legitimo(processo)
        if veredito is False:
            self.nucleo.emitir("auxiliar_falso", P.ALERTA,
                               f"Programa desconhecido ({nome_do_processo(processo)}) tentou se passar "
                               "pelo auxiliar de tela do agente")
            escritor.close()
            return
        if veredito is None:
            # Na dúvida, não abre a porta: antes, "não deu para conferir" era aceito.
            self.nucleo.emitir("auxiliar_nao_conferido", P.AVISO,
                               "Não foi possível conferir o programa que se apresentou como auxiliar "
                               "de tela; a conexão foi recusada")
            escritor.close()
            return
        if self.escritor is not None and self.escritor is not escritor:
            self.nucleo.emitir("auxiliar_substituido", P.AVISO,
                               "Uma segunda conexão do auxiliar de tela substituiu a anterior")
            self.escritor.close()
        self.escritor = escritor
        try:
            await self.enviar_sessao()
            while True:
                linha = await leitor.readline()
                if not linha:
                    break
                dados = json.loads(linha)
                tipo = dados.get("t")
                if tipo == "ola":
                    self.usuario = str(dados.get("usuario") or "")[:60] or None
                elif tipo == "resposta":
                    futuro = self.pendentes.get(str(dados.get("id")))
                    if futuro and not futuro.done():
                        futuro.set_result(dados)
                elif tipo == "identificacao":
                    await self.nucleo.identificar(str(dados.get("matricula", ""))[:30],
                                                  str(dados.get("nome", ""))[:120])
                elif tipo == "janela":
                    self.nucleo.emitir(
                        "janela_suspeita", P.ALERTA,
                        f"Janela em foco com \"{str(dados.get('palavra'))[:40]}\" no título: "
                        f"{str(dados.get('titulo'))[:90]}",
                        {"palavra": dados.get("palavra")})
        except (OSError, ValueError, ConnectionError, asyncio.LimitOverrunError):
            pass
        finally:
            if self.escritor is escritor:
                self.escritor = None
            escritor.close()
