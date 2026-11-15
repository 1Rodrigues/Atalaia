"""Núcleo do agente do estudante.

Analogia: o vigia de plantão em cada computador. Ele mantém uma linha
direta e cifrada com a torre (o painel), diz "estou vivo" a cada dois
segundos e, SOMENTE enquanto houver avaliação em andamento, coordena os
detectores e anota o que eles encontram num bloco que sobrevive a queda
de rede e de energia. Quando a linha volta, entrega tudo com a hora em
que cada coisa aconteceu.

Fora de uma avaliação o núcleo não observa nada: apenas espera o chamado.
"""

from __future__ import annotations

import asyncio
import json
import logging
import os
import platform
import secrets
import signal
import socket
import sys
import time

import aiohttp
import psutil

from .. import __version__
from ..comum import pareamento, protocolo as P
from ..comum.listas import normalizar_politica
from . import local, vigia
from .detectores.base import Detector
from .detectores.extensoes import DetectorExtensoes
from .detectores.processos import DetectorProcessos
from .detectores.rede import DetectorRede, interfaces_ativas
from .detectores.sistema import DetectorDispositivos, DetectorSistema, _remota, arquivos_do_agente

log = logging.getLogger("atalaia.agente")


def detectores_padrao(config: dict) -> list[Detector]:
    return [DetectorProcessos(), DetectorRede(), DetectorExtensoes(), DetectorDispositivos(),
            DetectorSistema(arquivos_do_agente(bool(config.get("servico"))))]


def usuario_principal() -> str | None:
    """Quem está sentado na máquina (primeira sessão local aberta)."""
    try:
        for usuario in psutil.users():
            if not _remota(usuario.host):
                return usuario.name.split("\\")[-1]
    except (psutil.Error, OSError):
        pass
    return None


async def descobrir_painel(token: str, porta_descoberta: int = P.PORTA_DESCOBERTA,
                           espera: float = 2.0) -> tuple[str, int] | None:
    """Pergunta na rede local "onde está o painel?" e confere a assinatura da resposta."""
    nonce = secrets.token_hex(8)
    pergunta = json.dumps({"atalaia": P.VERSAO_PROTOCOLO, "q": "onde", "nonce": nonce}).encode()
    laco = asyncio.get_running_loop()
    achado: asyncio.Future = laco.create_future()

    class Escuta(asyncio.DatagramProtocol):
        def datagram_received(self, dados, origem):
            try:
                resposta = json.loads(dados.decode())
                porta = int(resposta["porta"])
                if resposta.get("nonce") == nonce and pareamento.conferir(
                        token, f"{nonce}|{porta}", resposta.get("mac", "")) and not achado.done():
                    achado.set_result((origem[0], porta))
            except (ValueError, KeyError, TypeError):
                pass                                   # resposta de outro: ignora

    soquete = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    soquete.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
    soquete.setblocking(False)
    soquete.bind(("0.0.0.0", 0))
    transporte, _ = await laco.create_datagram_endpoint(Escuta, sock=soquete)
    try:
        destinos = {"255.255.255.255", "127.0.0.1"}
        for enderecos in psutil.net_if_addrs().values():
            destinos.update(e.broadcast for e in enderecos
                            if e.family == socket.AF_INET and e.broadcast)
        for destino in destinos:
            try:
                transporte.sendto(pergunta, (destino, porta_descoberta))
            except OSError:
                pass
        return await asyncio.wait_for(achado, espera)
    except asyncio.TimeoutError:
        return None
    finally:
        transporte.close()


class Nucleo:
    def __init__(self, config: dict, detectores: list[Detector] | None = None,
                 porta_descoberta: int = P.PORTA_DESCOBERTA,
                 porta_auxiliar: int | None = P.PORTA_AUXILIAR, com_vigia: bool = True):
        self.config = config
        self.maquina_id = local.maquina_id(config)
        self.detectores = detectores if detectores is not None else detectores_padrao(config)
        self.porta_descoberta, self.porta_auxiliar = porta_descoberta, porta_auxiliar
        self.com_vigia = com_vigia
        self.fila = local.Fila()
        self.sessao: dict | None = None
        self.desvio = 0.0                    # diferença entre o relógio do painel e o daqui
        self.ws = None
        self.painel_conhecido: tuple[str, int] | None = None
        self._proxima_ronda: dict[str, float] = {}
        self._recebido = asyncio.Event()
        self._parar = asyncio.Event()
        self._sem_painel_desde: float | None = None
        self._identificacao: dict | None = None      # matrícula aguardando entrega
        self.auxiliar = None                          # ponte com o auxiliar de tela
        self._auxiliar_ausente_desde: float | None = None
        self._auxiliar_avisado = False

    # ------------------------------------------------------------------ util
    def agora(self) -> float:
        """Hora acertada pelo relógio do painel (todas as máquinas na mesma régua)."""
        return time.time() + self.desvio

    def emitir(self, tipo: str, gravidade: str, descricao: str, detalhes: dict | None = None):
        """Anota uma ocorrência no bloco. Fora de avaliação, não anota nada."""
        if not self.sessao:
            return
        self.fila.adicionar(P.novo_evento(tipo, gravidade, descricao, detalhes,
                                          self.sessao["id"], self.agora()))

    # ---------------------------------------------------------------- sessão
    async def _aplicar_sessao(self, sessao: dict | None):
        if sessao:
            sessao["politica"] = normalizar_politica(sessao.get("politica"))
        if sessao and (not self.sessao or self.sessao["id"] != sessao["id"]):
            if self.sessao:
                await self._encerrar_sessao()
            await self._iniciar_sessao(sessao)
        elif sessao:                                  # mesma sessão: regras podem ter mudado
            if sessao["politica"] != self.sessao["politica"]:
                self.sessao = sessao
                local.gravar_sessao(sessao, self.desvio)
                for detector in self.detectores:
                    detector.atualizar(sessao["politica"])
                await self._avisar_auxiliar()
        elif self.sessao:
            await self._encerrar_sessao()

    async def _iniciar_sessao(self, sessao: dict, retomada: bool = False):
        self.sessao = sessao
        local.gravar_sessao(sessao, self.desvio)
        if not retomada:
            self.emitir("monitoramento_iniciado", P.INFO,
                        f"Monitoramento iniciado ({platform.system()} {platform.release()}, "
                        f"agente {__version__})", {"usuario": usuario_principal()})
        for detector in self.detectores:
            try:
                for tipo, gravidade, descricao, detalhes in await asyncio.to_thread(
                        detector.iniciar, sessao["politica"]):
                    if retomada:        # o agente caiu e voltou: é uma reconferência, não o início
                        descricao = (descricao.replace("Já estava aberto no início", "Aberto quando o agente voltou")
                                     .replace("no início", "quando o agente voltou"))
                    self.emitir(tipo, gravidade, descricao, detalhes)
            except Exception as erro:                 # um detector com defeito não derruba os outros
                log.exception("detector %s falhou ao iniciar", detector.nome)
                self.emitir("detector_indisponivel", P.INFO,
                            f"Detector de {detector.nome} indisponível: {erro}")
            self._proxima_ronda[detector.nome] = time.monotonic() + detector.intervalo
        self._auxiliar_ausente_desde, self._auxiliar_avisado = None, False
        await self._avisar_auxiliar()

    async def _encerrar_sessao(self):
        self.emitir("monitoramento_encerrado", P.INFO, "Monitoramento encerrado nesta máquina")
        for detector in self.detectores:
            try:
                await asyncio.to_thread(detector.parar)
            except Exception:
                log.exception("detector %s falhou ao parar", detector.nome)
        self.sessao = None
        self._identificacao = None
        local.limpar_sessao()
        await self._avisar_auxiliar()

    async def _avisar_auxiliar(self):
        if self.auxiliar:
            await self.auxiliar.enviar_sessao()

    # --------------------------------------------------------------- conexão
    async def _conexao(self):
        """Mantém a linha com o painel; se cair, tenta de novo indefinidamente."""
        impressao = aiohttp.Fingerprint(bytes.fromhex(self.config["impressao_digital"]))
        while not self._parar.is_set():
            destino = await self._localizar()
            if destino is None:
                self._registrar_queda()
                await self._dormir(2)
                continue
            host, porta = destino
            try:
                # trust_env=False: ignora proxy do sistema; a conversa é só na rede local.
                async with aiohttp.ClientSession(trust_env=False) as http:
                    async with http.ws_connect(
                            f"wss://{host}:{porta}/agente", ssl=impressao, heartbeat=None,
                            max_msg_size=4 * 1024 * 1024,
                            timeout=aiohttp.ClientWSTimeout(ws_close=3)) as ws:
                        await self._conversar(ws, destino)
            except aiohttp.ServerFingerprintMismatch:
                self.painel_conhecido = None
                self.emitir("painel_falso", P.AVISO,
                            f"Um computador em {host} tentou se passar pelo painel (certificado diferente)")
            except (aiohttp.ClientError, asyncio.TimeoutError, OSError, ValueError, KeyError):
                self.painel_conhecido = None
            finally:
                self.ws = None
            if not self._parar.is_set():
                self._registrar_queda()
                await self._dormir(1.5)

    async def _localizar(self) -> tuple[str, int] | None:
        if self.painel_conhecido:
            return self.painel_conhecido
        if self.config.get("painel"):                 # IP fixo informado na instalação
            return self.config["painel"], int(self.config["porta"])
        return await descobrir_painel(self.config["token"], self.porta_descoberta)

    def _registrar_queda(self):
        """Primeira falha de contato de uma série: anota como a rede estava."""
        if self._sem_painel_desde is None:
            self._sem_painel_desde = time.monotonic()
            rede = "com rede ativa" if interfaces_ativas() else "sem rede"
            self.emitir("painel_inacessivel", P.AVISO, f"Perdeu contato com o painel (máquina {rede})")

    async def _conversar(self, ws, destino):
        desafio = await ws.receive_json(timeout=10)
        if desafio.get("t") != "desafio" or desafio.get("v") != P.VERSAO_PROTOCOLO:
            raise ValueError("painel fala outra versão do protocolo")
        await ws.send_json({
            "t": "ola", "v": P.VERSAO_PROTOCOLO, "maquina_id": self.maquina_id,
            "hostname": socket.gethostname(), "so": f"{platform.system()} {platform.release()}",
            "versao": __version__, "usuario": self._usuario(),
            "assinatura": pareamento.assinar(self.config["token"],
                                             f"{desafio['nonce']}|{self.maquina_id}")})
        bemvindo = await ws.receive_json(timeout=10)
        if bemvindo.get("t") != "bemvindo":
            raise ValueError("pareamento recusado")
        self.desvio = float(bemvindo["hora"]) - time.time()
        self.painel_conhecido = destino              # lembra o endereço para reconectar rápido
        await self._aplicar_sessao(bemvindo.get("sessao"))
        if self._sem_painel_desde is not None:
            self.emitir("painel_reencontrado", P.INFO,
                        f"Contato com o painel restabelecido após "
                        f"{time.monotonic() - self._sem_painel_desde:.0f} s")
            self._sem_painel_desde = None
        self.ws = ws
        if self._identificacao:
            await ws.send_json(self._identificacao)

        async for mensagem in ws:
            if mensagem.type != aiohttp.WSMsgType.TEXT:
                continue
            dados = json.loads(mensagem.data)
            tipo = dados.get("t")
            if tipo == "recebido":
                self.fila.confirmar([str(i) for i in dados.get("ids") or []])
                self._recebido.set()
            elif tipo == "sessao":
                await self._aplicar_sessao(dados.get("sessao") if dados.get("estado") == "iniciada" else None)
            elif tipo == "comando":
                asyncio.ensure_future(self._comando(ws, dados))

    def _usuario(self) -> str | None:
        return usuario_principal() or (self.auxiliar.usuario if self.auxiliar else None)

    async def _comando(self, ws, dados: dict):
        """Pedidos do professor. Só valem durante a avaliação."""
        resposta = {"t": "resposta", "id": dados.get("id"), "ok": False}
        try:
            if not self.sessao:
                resposta["erro"] = "não há avaliação em andamento nesta máquina"
            elif dados.get("acao") == "captura":
                if not self.sessao["politica"].get("permitir_captura", True):
                    resposta["erro"] = "captura desativada nas regras da sessão"
                else:
                    resposta.update(await self._capturar())
            elif dados.get("acao") == "processos":
                detector = next((d for d in self.detectores if isinstance(d, DetectorProcessos)), None)
                lista = await asyncio.to_thread(detector.listar) if detector else []
                resposta.update(ok=True, processos=lista)
            else:
                resposta["erro"] = "comando desconhecido"
        except Exception as erro:
            resposta["erro"] = str(erro)
        try:
            await ws.send_json(resposta)
        except Exception:
            pass

    async def _capturar(self) -> dict:
        if self.auxiliar and self.auxiliar.conectado:
            return await self.auxiliar.pedir({"acao": "captura"})
        if not self.config.get("servico"):            # modo desenvolvimento: captura direto
            from .auxiliar import capturar_tela
            try:
                return {"ok": True, "imagem": await asyncio.to_thread(capturar_tela)}
            except Exception as erro:
                return {"ok": False, "erro": f"não foi possível capturar a tela: {erro}"}
        return {"ok": False, "erro": "auxiliar de tela não conectado (ninguém logado na máquina?)"}

    async def identificar(self, matricula: str, nome: str):
        """Matrícula digitada pelo estudante: guarda e entrega ao painel."""
        self._identificacao = {"t": "identificacao", "matricula": matricula, "nome": nome}
        if self.ws is not None:
            try:
                await self.ws.send_json(self._identificacao)
            except Exception:
                pass

    # ------------------------------------------------------------- rotinas
    async def _dormir(self, segundos: float):
        try:
            await asyncio.wait_for(self._parar.wait(), segundos)
        except asyncio.TimeoutError:
            pass

    async def _sinais(self):
        """O "estou vivo" periódico, com um resumo leve do estado do agente."""
        while not self._parar.is_set():
            if self.ws is not None:
                rede = next((d for d in self.detectores if isinstance(d, DetectorRede)), None)
                resumo = {"usuario": self._usuario(), "em_sessao": bool(self.sessao),
                          "auxiliar": bool(self.auxiliar and self.auxiliar.conectado),
                          "farejador": rede.farejador.modo if rede else None}
                try:
                    await self.ws.send_json({"t": "sinal", "ts": self.agora(), "resumo": resumo})
                except Exception:
                    pass
            await self._dormir(P.INTERVALO_SINAL)

    async def _entregas(self):
        """Esvazia o bloco de ocorrências sempre que a linha estiver de pé."""
        while not self._parar.is_set():
            lote = self.fila.lote(100) if self.ws is not None else []
            if not lote:
                await self._dormir(0.4)
                continue
            self._recebido.clear()
            try:
                await self.ws.send_json({"t": "eventos", "lote": lote})
                await asyncio.wait_for(self._recebido.wait(), 5)   # espera o "recebido"
            except Exception:
                await self._dormir(1)

    async def _rondas(self):
        """Dispara cada detector no seu intervalo — só durante a avaliação."""
        while not self._parar.is_set():
            if self.sessao:
                if self.agora() > float(self.sessao["limite"]):
                    # Fusível de privacidade: sem painel para encerrar, para sozinho no prazo.
                    await self._encerrar_sessao()
                    continue
                agora = time.monotonic()
                for detector in self.detectores:
                    if agora < self._proxima_ronda.get(detector.nome, 0):
                        continue
                    self._proxima_ronda[detector.nome] = agora + detector.intervalo
                    try:
                        for ocorrencia in await asyncio.to_thread(detector.verificar):
                            self.emitir(*ocorrencia)
                    except Exception:
                        log.exception("detector %s falhou na ronda", detector.nome)
                self._conferir_auxiliar()
            await self._dormir(0.5)

    def _conferir_auxiliar(self):
        """O auxiliar roda na conta do estudante; se sumir, avisa e tenta reerguer."""
        if not self.auxiliar or not self.config.get("servico") or not usuario_principal():
            return
        if self.auxiliar.conectado:
            if self._auxiliar_avisado:
                self.emitir("auxiliar_voltou", P.INFO, "Auxiliar de tela voltou a funcionar")
            self._auxiliar_ausente_desde, self._auxiliar_avisado = None, False
            return
        agora = time.monotonic()
        if self._auxiliar_ausente_desde is None:
            self._auxiliar_ausente_desde = agora
        elif agora - self._auxiliar_ausente_desde > 15 and not self._auxiliar_avisado:
            self._auxiliar_avisado = True
            self.emitir("auxiliar_ausente", P.AVISO,
                        "Auxiliar de tela não está em execução (encerrado pelo estudante?) — "
                        "captura de tela e aviso na tela indisponíveis")
            if sys.platform.startswith("win"):
                vigia.reerguer_auxiliar()

    async def _pulso(self):
        """Carimba o próprio pulso e confere o do vigia."""
        ronda = vigia.Ronda("vigia", bool(self.config.get("servico")), self.emitir) \
            if self.com_vigia else None
        while not self._parar.is_set():
            local.carimbar_pulso("nucleo")
            if local.em_manutencao():
                self.emitir("agente_interrompido", P.ALERTA,
                            "Agente em manutenção ou desinstalação pelo administrador")
                self._parar.set()
                break
            if ronda:
                await asyncio.to_thread(ronda.passo)
            await self._dormir(1)

    def _conferir_retomada(self):
        """Ao ligar: havia avaliação em curso? Então o agente esteve fora — por quê?"""
        bilhete = local.ler_sessao()
        pulso = local.ler_pulso("nucleo")
        if not bilhete:
            return None
        self.desvio = float(bilhete.get("desvio", 0))
        parado = time.time() - float(pulso["ts"]) if pulso else None
        return bilhete["sessao"], parado, pulso

    async def rodar(self):
        retomada = self._conferir_retomada()
        if retomada:
            sessao, parado, pulso = retomada
            await self._iniciar_sessao(sessao, retomada=True)
            if parado is not None and parado > 4:
                if psutil.boot_time() > float(pulso["ts"]):
                    frase = f"Máquina foi desligada ou reiniciada durante a avaliação (fora do ar por {parado:.0f} s)"
                elif pulso.get("encerrando"):
                    frase = f"Agente recebeu ordem de parada e ficou fora do ar por {parado:.0f} s"
                else:
                    frase = f"Agente foi encerrado à força e ficou fora do ar por {parado:.0f} s"
                self.emitir("agente_retomado", P.ALERTA, frase, {"segundos": round(parado)})

        tarefas = [self._conexao(), self._sinais(), self._entregas(), self._rondas(), self._pulso()]
        if self.porta_auxiliar:
            from .ponte import PonteAuxiliar
            self.auxiliar = PonteAuxiliar(self, self.porta_auxiliar)
            tarefas.append(self.auxiliar.rodar())
        tarefas = [asyncio.ensure_future(t) for t in tarefas]
        await self._parar.wait()
        await self._despedir()
        for tarefa in tarefas:
            tarefa.cancel()
        await asyncio.gather(*tarefas, return_exceptions=True)
        for detector in self.detectores:
            detector.parar()
        local.carimbar_pulso("nucleo", encerrando=True)

    async def _despedir(self):
        """Últimos instantes: avisa o painel do motivo e entrega o que der."""
        if local.em_manutencao():
            motivo = "manutenção ou desinstalação pelo administrador"
        elif vigia.sistema_desligando():
            motivo = "computador sendo desligado ou reiniciado"
        else:
            motivo = "serviço do agente parado manualmente"
        self.emitir("agente_parando", P.ALERTA, f"Agente está saindo do ar: {motivo}")
        ws = self.ws
        if ws is None:
            return
        try:
            lote = self.fila.lote(200)
            if lote:
                self._recebido.clear()
                await ws.send_json({"t": "eventos", "lote": lote})
                await asyncio.wait_for(self._recebido.wait(), 1.5)
            await ws.send_json({"t": "despedida", "motivo": motivo})
            await asyncio.wait_for(ws.close(), 1.5)
        except Exception:
            pass

    def parar(self):
        self._parar.set()


def rodar_nucleo():
    config = local.carregar_config()
    if vigia.em_execucao("nucleo"):
        return
    logging.basicConfig(level=os.environ.get("ATALAIA_LOG", "WARNING"),
                        format="%(asctime)s %(name)s: %(message)s")
    nucleo = Nucleo(config)

    async def principal():
        laco = asyncio.get_running_loop()
        for sinal in (signal.SIGTERM, signal.SIGINT):
            try:
                laco.add_signal_handler(sinal, nucleo.parar)   # parada educada (Linux)
            except (NotImplementedError, RuntimeError):
                pass
        await nucleo.rodar()

    try:
        asyncio.run(principal())
    except KeyboardInterrupt:
        pass
