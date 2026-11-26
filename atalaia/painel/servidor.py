"""Portas de entrada do painel.

Analogia: a torre tem duas portas. A dos fundos (porta 8443, cifrada com
TLS) é por onde chegam os agentes da rede do laboratório. A da frente
(porta 8080) só abre por dentro: escuta apenas em 127.0.0.1, então a
interface só pode ser usada no próprio computador do professor.
"""

from __future__ import annotations

import asyncio
import json
import logging
import re
from pathlib import Path

from aiohttp import WSMsgType, web

from ..comum import protocolo as P
from ..comum.caminhos import garantir_pasta, pasta_web
from . import certificado, farol, relatorio
from .banco import Banco
from .central import Central

log = logging.getLogger("atalaia.painel")


def _json(dados, status=200):
    return web.json_response(dados, status=status, dumps=lambda d: json.dumps(d, ensure_ascii=False, allow_nan=False))


class CorpoInvalido(Exception):
    """O corpo da requisição não é um objeto JSON."""


async def _corpo(request: web.Request) -> dict:
    """Corpo JSON da requisição, exigindo um objeto (senão a rota responde 400)."""
    try:
        dados = await request.json()
    except ValueError as erro:
        raise CorpoInvalido from erro
    if not isinstance(dados, dict):
        raise CorpoInvalido
    return dados


@web.middleware
async def corpo_invalido(request: web.Request, handler):
    try:
        return await handler(request)
    except CorpoInvalido:
        return _json({"erro": "requisição inválida: esperado um objeto JSON"}, 400)


def _nome_seguro(texto: str) -> str:
    """Só letras sem acento, números e "-" (vai para o nome do arquivo baixado)."""
    return re.sub(r"[^A-Za-z0-9-]", "", texto)


def _gerar_relatorio(arquivo: str, formato: str, sessao_id: str, maquina: str | None) -> bytes:
    """Roda numa thread, com conexão própria de leitura: não trava o laço dos agentes."""
    leitor = Banco(arquivo, somente_leitura=True)
    try:
        gerar = relatorio.gerar_pdf if formato == "pdf" else relatorio.gerar_csv
        return gerar(leitor, sessao_id, maquina)
    finally:
        leitor.fechar()


def ler_lista_turma(texto) -> dict[str, str]:
    """Lê a lista da turma colada ou importada (CSV do SUAP, uma pessoa por linha).

    Aceita "matrícula;nome", "matrícula,nome" ou separado por tabulação, em
    qualquer ordem de colunas: a matrícula é o campo só com dígitos.
    """
    lista: dict[str, str] = {}
    for linha in str(texto or "").splitlines()[:2000]:
        campos = [c.strip().strip('"') for c in linha.replace("\t", ";").replace(",", ";").split(";")]
        campos = [c for c in campos if c]
        matricula = next((c for c in campos if c.isdigit() and len(c) >= 6), None)
        if not matricula:
            continue                                   # cabeçalho ou linha vazia
        nome = max((c for c in campos if c != matricula and not c.isdigit()),
                   key=len, default="")
        lista[matricula[:30]] = nome[:120]
    return lista


@web.middleware
async def porteiro(request: web.Request, handler):
    """Barra pedidos que não vêm da própria interface.

    Dois cuidados: (1) o endereço pedido tem de ser local — bloqueia sites
    maliciosos que tentam "apontar" um domínio para 127.0.0.1; (2) toda
    ação que altera algo exige o cabeçalho X-Atalaia, que uma página de
    outro site não consegue enviar.
    """
    nome_host = (request.headers.get("Host") or "").rsplit(":", 1)[0]
    if nome_host not in ("127.0.0.1", "localhost", "[::1]"):
        return web.Response(status=403, text="acesso apenas local")
    if request.method not in ("GET", "HEAD") and request.headers.get("X-Atalaia") != "1":
        return web.Response(status=403, text="pedido recusado")
    resposta = await handler(request)
    resposta.headers["Cache-Control"] = "no-store"
    resposta.headers["X-Content-Type-Options"] = "nosniff"
    return resposta


def app_interface(central: Central) -> web.Application:
    app = web.Application(middlewares=[porteiro, corpo_invalido], client_max_size=2 * 1024 * 1024)
    rotas = web.RouteTableDef()
    web_dir = pasta_web()

    @rotas.get("/")
    async def inicio(_):
        return web.FileResponse(web_dir / "index.html")

    @rotas.get("/api/estado")
    async def estado(_):
        return _json(central.estado())

    @rotas.get("/ws")
    async def tela(request):
        origem = request.headers.get("Origin", "")
        if origem and origem.split("//")[-1].rsplit(":", 1)[0] not in ("127.0.0.1", "localhost"):
            return web.Response(status=403)
        ws = web.WebSocketResponse(heartbeat=20)
        await ws.prepare(request)
        central.telas.add(ws)
        try:
            await ws.send_str(json.dumps({"t": "estado", "estado": central.estado()}, ensure_ascii=False,
                                          allow_nan=False))
            async for mensagem in ws:
                if mensagem.type == WSMsgType.ERROR:
                    break
        finally:
            central.telas.discard(ws)
        return ws

    # --- sessão --------------------------------------------------------------
    @rotas.post("/api/sessao/iniciar")
    async def iniciar(request):
        dados = await _corpo(request)
        nome = str(dados.get("nome", "")).strip()[:120]
        if not nome:
            return _json({"erro": "informe o nome da avaliação"}, 400)
        try:
            duracao = int(dados.get("duracao_min") or 120)
        except (TypeError, ValueError, OverflowError):
            return _json({"erro": "duração inválida: informe os minutos como número inteiro"}, 400)
        try:
            sessao = await central.iniciar_sessao(
                nome, str(dados.get("turma", "")).strip()[:80],
                str(dados.get("professor", "")).strip()[:80],
                duracao, dados.get("politica") or central.banco.politica(),
                ler_lista_turma(dados.get("lista")))
        except ValueError as erro:
            return _json({"erro": str(erro)}, 409)
        return _json({"sessao": sessao})

    @rotas.post("/api/sessao/encerrar")
    async def encerrar(_):
        sessao = await central.encerrar_sessao()
        return _json({"sessao": sessao}) if sessao else _json({"erro": "não há sessão ativa"}, 409)

    @rotas.put("/api/politica")
    async def politica(request):
        return _json({"politica": await central.atualizar_politica(await _corpo(request))})

    @rotas.get("/api/sessoes")
    async def sessoes(_):
        return _json({"sessoes": central.banco.sessoes()})

    @rotas.get("/api/sessoes/{sessao}/eventos")
    async def eventos(request):
        sessao_id = request.match_info["sessao"]
        return _json({"eventos": central.banco.eventos(sessao_id, request.query.get("maquina")),
                      "participantes": central.banco.participantes(sessao_id),
                      "sessao": central.banco.sessao(sessao_id)})

    @rotas.get("/api/sessoes/{sessao}/integridade")
    async def integridade(request):
        sessao_id = request.match_info["sessao"]
        if central.banco.sessao(sessao_id) is None:
            return _json({"erro": "sessão não encontrada"}, 404)   # não dizer "íntegro" do que não existe
        return _json(central.banco.verificar_integridade(sessao_id))

    @rotas.get("/api/sessoes/{sessao}/relatorio.{formato}")
    async def baixar(request):
        sessao_id, formato = request.match_info["sessao"], request.match_info["formato"]
        maquina = request.query.get("maquina") or None
        tipos = {"pdf": "application/pdf", "csv": "text/csv"}
        if formato not in tipos:
            return web.Response(status=404)
        try:
            corpo = await asyncio.to_thread(_gerar_relatorio, central.banco.arquivo, formato,
                                            sessao_id, maquina)
        except KeyError:
            return web.Response(status=404, text="sessão não encontrada")
        tipo = tipos[formato]
        sufixo = _nome_seguro(maquina or "")[:8]
        nome = f"atalaia-{_nome_seguro(sessao_id)[:8]}{'-' + sufixo if sufixo else ''}.{formato}"
        return web.Response(body=corpo, content_type=tipo,
                            headers={"Content-Disposition": f'attachment; filename="{nome}"'})

    # --- máquinas ------------------------------------------------------------
    @rotas.post("/api/maquinas/{maquina}/captura")
    async def captura(request):
        return _json(await central.capturar_tela(request.match_info["maquina"]))

    @rotas.post("/api/maquinas/{maquina}/processos")
    async def processos(request):
        return _json(await central.listar_processos(request.match_info["maquina"]))

    @rotas.post("/api/maquinas/{maquina}/visto")
    async def visto(request):
        await central.marcar_vistos(request.match_info["maquina"])
        return _json({"ok": True})

    @rotas.post("/api/maquinas/{maquina}/identificar")
    async def identificar(request):
        dados = await _corpo(request)
        try:
            await central.identificar(request.match_info["maquina"],
                                      str(dados.get("matricula", "")), str(dados.get("nome", "")))
        except ValueError as erro:
            return _json({"erro": str(erro)}, 409)
        return _json({"ok": True})

    @rotas.post("/api/maquinas/{maquina}/apelido")
    async def apelido(request):
        maquina = central.maquinas.get(request.match_info["maquina"])
        if not maquina:
            return web.Response(status=404)
        maquina.apelido = str((await _corpo(request)).get("apelido", "")).strip()[:40] or None
        central.banco.apelidar(maquina.id, maquina.apelido)
        await central.difundir_maquina(maquina)
        return _json({"ok": True})

    @rotas.delete("/api/maquinas/{maquina}")
    async def esquecer(request):
        await central.esquecer(request.match_info["maquina"])
        return _json({"ok": True})

    @rotas.get("/api/capturas/{captura}")
    async def ver_captura(request):
        registro = central.banco.captura(request.match_info["captura"])
        if not registro or not Path(registro["arquivo"]).exists():
            return web.Response(status=404)
        return web.FileResponse(registro["arquivo"], headers={"Content-Type": "image/jpeg"})

    app.add_routes(rotas)
    app.router.add_static("/", web_dir)            # app.js, estilo.css
    return app


def app_agentes(central: Central) -> web.Application:
    app = web.Application()
    app.router.add_get("/agente", central.tratar_agente)
    return app


class Painel:
    """Liga e desliga o painel inteiro (usado pelo executável e pelos testes)."""

    def __init__(self, pasta: Path, porta_interface=P.PORTA_PAINEL, porta_agentes=P.PORTA_AGENTES,
                 porta_farol=P.PORTA_DESCOBERTA, escuta_agentes="0.0.0.0"):
        self.pasta = garantir_pasta(pasta)
        self.porta_interface, self.porta_agentes = porta_interface, porta_agentes
        self.porta_farol, self.escuta_agentes = porta_farol, escuta_agentes
        self.central = Central(self.pasta, porta_agentes)
        self._executores: list[web.AppRunner] = []
        self._ronda = None
        self._parando = False
        self._farol = None

    async def iniciar(self):
        contexto = certificado.contexto_servidor(self.central.arquivo_cert, self.central.arquivo_chave)
        for app, host, porta, tls in (
                (app_agentes(self.central), self.escuta_agentes, self.porta_agentes, contexto),
                (app_interface(self.central), "127.0.0.1", self.porta_interface, None)):
            executor = web.AppRunner(app, access_log=None)
            await executor.setup()
            await web.TCPSite(executor, host, porta, ssl_context=tls).start()
            self._executores.append(executor)
        if self.porta_farol:
            self._farol = await farol.iniciar(self.central.token, self.porta_agentes, self.porta_farol)
        self._ligar_ronda()
        log.info("painel no ar: interface em http://127.0.0.1:%s, agentes na porta %s",
                 self.porta_interface, self.porta_agentes)

    def _ligar_ronda(self):
        """Põe a ronda no ar e a religa se ela morrer por qualquer motivo."""
        self._ronda = asyncio.ensure_future(self.central.vigiar_sinais())

        def ao_terminar(tarefa: asyncio.Future):
            if tarefa.cancelled() or self._parando:
                return
            log.error("a ronda dos sinais parou (%s); religando", tarefa.exception())
            self._ligar_ronda()
        self._ronda.add_done_callback(ao_terminar)

    async def parar(self):
        self._parando = True
        if self._ronda:
            self._ronda.cancel()
        if self._farol:
            self._farol.close()
        for maquina in self.central.maquinas.values():
            if maquina.ws is not None:
                await maquina.ws.close()
        for executor in self._executores:
            await executor.cleanup()
        self.central.banco.fechar()
