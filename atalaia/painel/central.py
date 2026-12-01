"""A central do painel: quem está conectado, o que aconteceu, o que avisar.

Analogia: a mesa do vigia na torre. Cada agente tem uma linha direta com
a mesa (uma conexão WebSocket cifrada). A mesa anota tudo no livro
(``banco.py``), mantém um quadro com a situação de cada máquina e repassa
as novidades, na hora, para a tela do professor.
"""

from __future__ import annotations

import asyncio
import base64
import json
import logging
import secrets
import sqlite3
import time
import uuid
from pathlib import Path

from aiohttp import WSMsgType, web

from .. import __version__
from ..comum import pareamento, protocolo as P
from ..comum.listas import normalizar_politica
from . import certificado
from .banco import Banco
from .validacao import (FORMATO_SESSAO, MensagemInvalida, id_do_evento, ler_json, texto, validar_evento, validar_ola,
                        validar_resumo)

log = logging.getLogger("atalaia.painel")

MAQUINA_PAINEL = "painel"       # "máquina" usada nos eventos do próprio painel

# Limites por máquina (um agente adulterado não pode inundar o livro nem a tela).
EVENTOS_POR_SEGUNDO, RAJADA_EVENTOS = 50.0, 500
INTERVALO_IDENTIFICACAO = 5.0   # segundos entre duas identificações aceitas
INTERVALO_AVISO_EXCESSO = 60.0  # no máximo um aviso de "excesso" por minuto

# Conexões que ainda não provaram conhecer o token.
PENDENTES_TOTAL, PENDENTES_POR_IP = 64, 8
PRAZO_OLA = 5.0
TAMANHO_MAXIMO_MENSAGEM = 4 * 1024 * 1024     # capturas são JPEG reduzido, bem abaixo disso


class Balde:
    """Balde de fichas: enche ``taxa`` fichas por segundo até ``capacidade``."""

    def __init__(self, taxa: float, capacidade: float):
        self.taxa, self.capacidade = taxa, capacidade
        self.fichas, self.quando = capacidade, time.monotonic()

    def tirar(self, quantidade: float = 1.0) -> bool:
        agora = time.monotonic()
        self.fichas = min(self.capacidade, self.fichas + (agora - self.quando) * self.taxa)
        self.quando = agora
        if self.fichas >= quantidade:
            self.fichas -= quantidade
            return True
        return False


class Maquina:
    """Ficha viva de um computador do laboratório."""

    def __init__(self, dados: dict):
        self.id = dados["id"]
        self.hostname = dados.get("hostname") or "?"
        self.so = dados.get("so") or ""
        self.versao = dados.get("versao") or ""
        self.apelido = dados.get("apelido")
        self.ip = None
        self.ws = None                   # linha direta com o agente (None = sem linha)
        self.conectada = False
        self.ultimo_sinal = 0.0          # relógio monotônico do último "estou vivo"
        self.caiu_em = None              # hora em que perdeu contato
        self.despedida = None            # motivo informado pelo agente antes de sair
        self.resumo = {}                 # dados leves do último sinal
        self.alertas_pendentes = 0       # alertas que o professor ainda não viu
        self.alertas = 0
        self.avisos = 0
        self.ultimo_evento = None
        self.ultimo_alerta = None        # o que mostrar no cartão enquanto houver alerta pendente
        self.balde = Balde(EVENTOS_POR_SEGUNDO, RAJADA_EVENTOS)
        self.ultima_identificacao = 0.0  # relógio monotônico
        self.ultimo_aviso_excesso = float("-inf")

    def situacao(self) -> str:
        """Exatamente as três situações pedidas no edital."""
        if not self.conectada:
            return P.DESCONECTADA
        return P.EM_ALERTA if self.alertas_pendentes else P.NORMAL

    def zerar_contagem(self):
        self.alertas_pendentes = self.alertas = self.avisos = 0
        self.ultimo_evento = self.ultimo_alerta = None

    def publico(self, participante: dict | None) -> dict:
        return {
            "id": self.id, "hostname": self.hostname, "apelido": self.apelido,
            "so": self.so, "versao": self.versao, "ip": self.ip,
            "situacao": self.situacao(), "conectada": self.conectada,
            "caiu_em": self.caiu_em, "resumo": self.resumo,
            "alertas_pendentes": self.alertas_pendentes,
            "alertas": self.alertas, "avisos": self.avisos,
            "ultimo_evento": self.ultimo_evento, "ultimo_alerta": self.ultimo_alerta,
            "participante": participante,
        }


class Central:
    def __init__(self, pasta: Path, porta_agentes: int = P.PORTA_AGENTES):
        self.pasta = pasta
        self.porta_agentes = porta_agentes
        self.banco = Banco(pasta / "atalaia.db")
        self.token = self.banco.token()
        self.arquivo_cert, self.arquivo_chave = certificado.garantir(pasta)
        self.impressao = certificado.impressao_digital(self.arquivo_cert)
        self.maquinas: dict[str, Maquina] = {
            m["id"]: Maquina(m) for m in self.banco.maquinas()}
        self.sessao: dict | None = self.banco.sessao_ativa()   # retoma após reinício do painel
        self.telas: set[web.WebSocketResponse] = set()         # abas do professor abertas
        self.pendentes: dict[str, tuple[str, asyncio.Future]] = {}   # comando → (máquina, resposta)
        self._janelas_sessao: dict[str, tuple[float, float | None] | None] = {}
        self._pendentes_ip: dict[str, int] = {}                # conexões ainda sem pareamento
        if self.sessao:
            self._recontar()

    # ------------------------------------------------------------------ util
    def codigo_pareamento(self) -> str:
        return pareamento.montar_codigo(self.token, self.impressao, self.porta_agentes)

    def _recontar(self):
        """Refaz os contadores a partir do livro (usado ao retomar uma sessão).

        A contagem é agregada no banco: carregar a lista de eventos limitava
        a conta aos primeiros 5000 e deixava os alertas pendentes errados.
        """
        for maquina in self.maquinas.values():
            maquina.zerar_contagem()
        for maquina_id, conta in self.banco.contagem(self.sessao["id"]).items():
            maquina = self.maquinas.get(maquina_id)
            if maquina is None:
                continue
            maquina.alertas, maquina.avisos = conta["alertas"], conta["avisos"]
            maquina.alertas_pendentes = conta["pendentes"]
            maquina.ultimo_evento, maquina.ultimo_alerta = conta["ultimo"], conta["ultimo_alerta"]

    def _contabilizar(self, evento: dict):
        maquina = self.maquinas.get(evento["maquina_id"])
        if not maquina:
            return
        if evento["gravidade"] == P.ALERTA:
            maquina.alertas += 1
            if not evento.get("visto"):
                maquina.alertas_pendentes += 1
        elif evento["gravidade"] == P.AVISO:
            maquina.avisos += 1
        maquina.ultimo_evento = {"descricao": evento["descricao"], "ts": evento["ts"],
                                 "gravidade": evento["gravidade"]}
        if evento["gravidade"] == P.ALERTA:
            maquina.ultimo_alerta = maquina.ultimo_evento

    def _participantes(self) -> dict:
        return self.banco.participantes(self.sessao["id"]) if self.sessao else {}

    def maquina_publica(self, maquina: Maquina) -> dict:
        participante = (self.banco.participante(self.sessao["id"], maquina.id)
                        if self.sessao else None)
        return maquina.publico(participante)

    def estado(self) -> dict:
        """Retrato completo, enviado quando a tela do professor abre."""
        participantes = self._participantes()
        return {
            "versao": __version__, "agora": time.time(),
            "sessao": self.sessao,
            "maquinas": [m.publico(participantes.get(m.id)) for m in self.maquinas.values()],
            "politica": self.banco.politica(),
            "pareamento": {"codigo": self.codigo_pareamento(), "porta": self.porta_agentes,
                           "enderecos": enderecos_locais()},
            "eventos": self.banco.eventos_recentes(self.sessao["id"], 400) if self.sessao else [],
        }

    async def difundir(self, mensagem: dict):
        """Manda a novidade para todas as abas do painel abertas."""
        try:
            texto = json.dumps(mensagem, ensure_ascii=False, allow_nan=False)
        except ValueError:                      # segunda barreira: NaN quebraria o JSON.parse
            log.error("mensagem com valor não finito não foi difundida: %s", mensagem.get("t"))
            return
        for tela in list(self.telas):
            try:
                await tela.send_str(texto)
            except Exception:
                self.telas.discard(tela)

    async def difundir_maquina(self, maquina: Maquina):
        await self.difundir({"t": "maquina", "maquina": self.maquina_publica(maquina)})

    # ---------------------------------------------------------------- eventos
    async def registrar(self, maquina_id: str, tipo: str, gravidade: str, descricao: str,
                        detalhes: dict | None = None):
        """Evento gerado pelo próprio painel (queda de conexão, início de sessão...)."""
        if not self.sessao:
            return None
        evento = P.novo_evento(tipo, gravidade, descricao, detalhes, self.sessao["id"])
        return await self._gravar(evento, maquina_id)

    async def _gravar(self, evento: dict, maquina_id: str):
        gravado = self.banco.gravar_evento(evento, maquina_id)
        if gravado is None:
            return None
        if self.sessao and gravado["sessao_id"] == self.sessao["id"]:
            self._contabilizar(gravado)
            maquina = self.maquinas.get(maquina_id)
            await self.difundir({"t": "evento", "evento": gravado,
                                 "maquina": self.maquina_publica(maquina) if maquina else None})
        return gravado

    def _janela(self, sessao_id: str):
        """(início, fim) da sessão, com memória para não consultar o banco toda hora.

        Só guarda sessões que existem: ids inventados por um agente não
        ocupam memória, e os que nem têm o formato certo nem vão ao banco.
        """
        if self.sessao and sessao_id == self.sessao["id"]:
            return self.sessao["inicio"], None
        if sessao_id in self._janelas_sessao:
            return self._janelas_sessao[sessao_id]
        if not FORMATO_SESSAO.match(sessao_id):
            return None
        sessao = self.banco.sessao(sessao_id)
        if sessao is None or sessao["fim"] is None:
            return None
        self._janelas_sessao[sessao_id] = (sessao["inicio"], sessao["fim"])
        return self._janelas_sessao[sessao_id]

    async def _receber_eventos(self, maquina: Maquina, lote: list) -> list[str]:
        """Confere e grava o lote vindo de um agente; devolve os ids a confirmar."""
        confirmados = []
        with self.banco.lote():                        # um commit por lote, não um por evento
            await self._gravar_lote(maquina, lote[:500], confirmados)
        return confirmados

    async def _gravar_lote(self, maquina: Maquina, lote: list, confirmados: list):
        excesso = 0
        for bruto in lote:
            if not maquina.balde.tirar():
                # Acima do limite: NÃO confirma. O agente honesto guarda e reenvia
                # depois (nada se perde após uma queda de rede); o que inunda fica no teto.
                excesso += 1
                continue
            ident = id_do_evento(bruto)
            if ident is not None:
                confirmados.append(ident)              # confirma mesmo se descartar: sai da fila
            try:
                evento = validar_evento(bruto)
                janela = self._janela(evento["sessao_id"])
                if janela is None:
                    continue                           # sessão desconhecida: descarta
                inicio, fim = janela
                ts = evento["ts"]
                # Só vale o que aconteceu DENTRO da avaliação (privacidade):
                if ts < inicio - 5 or (fim is not None and ts > fim + P.TOLERANCIA_FIM):
                    continue
                if fim is not None:
                    # Sessão já encerrada: só aceita a entrega atrasada de quem estava
                    # na prova (agente sem rede), dentro do prazo, e deixa isso marcado.
                    # Sem isso, quem conhece o id da prova de ontem escrevia nela hoje.
                    if (time.time() > fim + P.PRAZO_ENTREGA_POS_FIM
                            or not self.banco.participou(evento["sessao_id"], maquina.id)):
                        continue
                    evento["detalhes"] = {**evento["detalhes"], "chegou_apos_fim": True}
                evento["ts"] = min(ts, time.time() + 5)   # relógio adiantado não "viaja" ao futuro
                await self._gravar(evento, maquina.id)
            except (MensagemInvalida, KeyError, TypeError, ValueError, sqlite3.Error) as erro:
                log.debug("evento descartado de %s: %s", maquina.id[:8], erro)
                continue                               # ficha mal preenchida: ignora
        if excesso and time.monotonic() - maquina.ultimo_aviso_excesso > INTERVALO_AVISO_EXCESSO:
            maquina.ultimo_aviso_excesso = time.monotonic()
            await self.registrar(maquina.id, "excesso_eventos", P.AVISO,
                                 f"Excesso de eventos: a máquina mandou mais de {EVENTOS_POR_SEGUNDO:.0f} "
                                 "por segundo; o excedente ficou para depois")

    # ---------------------------------------------------------------- agentes
    async def tratar_agente(self, request: web.Request):
        """Atende a linha direta de um agente, do aperto de mão ao adeus."""
        # Antes da prova do token, qualquer um da rede chega aqui: limita quantos
        # podem ficar esperando (no total e por endereço) e por quanto tempo.
        ip = request.remote or "?"
        if (sum(self._pendentes_ip.values()) >= PENDENTES_TOTAL
                or self._pendentes_ip.get(ip, 0) >= PENDENTES_POR_IP):
            return web.Response(status=503, text="muitas conexões pendentes")
        self._pendentes_ip[ip] = self._pendentes_ip.get(ip, 0) + 1
        pendente = True

        def liberar():
            nonlocal pendente
            if pendente:
                pendente = False
                self._pendentes_ip[ip] -= 1
                if not self._pendentes_ip[ip]:
                    del self._pendentes_ip[ip]

        ws = web.WebSocketResponse(max_msg_size=TAMANHO_MAXIMO_MENSAGEM)
        maquina = None
        try:
            await ws.prepare(request)
            # 1) Desafio: o agente prova que conhece o segredo sem revelá-lo.
            desafio = secrets.token_hex(16)
            await ws.send_json({"t": "desafio", "nonce": desafio, "v": P.VERSAO_PROTOCOLO})
            try:
                ola = ler_json(await ws.receive_str(timeout=PRAZO_OLA))
                dados_ola = validar_ola(ola)
            except (MensagemInvalida, TypeError):
                await ws.close(code=4400, message=b"mensagem invalida")
                return ws
            maquina_id = dados_ola["maquina_id"]
            assinatura = ola.get("assinatura")
            if (ola.get("t") != "ola" or ola.get("v") != P.VERSAO_PROTOCOLO
                    or maquina_id == MAQUINA_PAINEL or not isinstance(assinatura, str)
                    or not pareamento.conferir(self.token, f"{desafio}|{maquina_id}", assinatura)):
                await ws.close(code=4401, message=b"pareamento invalido")
                return ws
            liberar()                                  # pareada: não conta mais como pendente

            # 2) Cadastro (ou reencontro) da máquina.
            self.banco.registrar_maquina(maquina_id, dados_ola["hostname"], dados_ola["so"],
                                         dados_ola["versao"])
            maquina = self.maquinas.get(maquina_id)
            if maquina is None:
                maquina = self.maquinas[maquina_id] = Maquina({"id": maquina_id})
            ip_anterior = maquina.ip
            if maquina.ws is not None and not maquina.ws.closed:
                # Mesmo id com a linha antiga de pé: pode ser o agente reiniciado, mas
                # também alguém usando o token de outra máquina. Nunca em silêncio.
                antiga, maquina.ws = maquina.ws, None
                await antiga.close(code=4409, message=b"substituida")   # linha antiga cai
                await self.registrar(maquina_id, "conexao_substituida", P.AVISO,
                                     f"Nova conexão com a identidade desta máquina derrubou a anterior "
                                     f"(de {ip_anterior or '?'} para {request.remote or '?'})")
            elif self.sessao and ip_anterior and request.remote and ip_anterior != request.remote:
                await self.registrar(maquina_id, "ip_mudou", P.AVISO,
                                     f"A máquina voltou de outro endereço: {ip_anterior} → {request.remote}")
            maquina.hostname, maquina.so = dados_ola["hostname"], dados_ola["so"]
            maquina.versao = dados_ola["versao"]
            maquina.ip = request.remote
            maquina.ws, maquina.conectada = ws, True
            maquina.ultimo_sinal = time.monotonic()
            maquina.resumo = {"usuario": dados_ola["usuario"]}
            fora = (time.time() - maquina.caiu_em) if maquina.caiu_em else None
            maquina.caiu_em = maquina.despedida = None

            await ws.send_json({"t": "bemvindo", "hora": time.time(),
                                "sessao": self._sessao_para_agente()})
            if self.sessao:
                if dados_ola["usuario"]:
                    self.banco.identificar(self.sessao["id"], maquina.id, usuario_so=dados_ola["usuario"])
                if fora is not None:
                    await self.registrar(maquina.id, "reconectou", P.INFO,
                                         f"Voltou a responder após {fora:.0f} s fora do ar")
            await self.difundir_maquina(maquina)

            # 3) Conversa.
            async for mensagem in ws:
                if mensagem.type == WSMsgType.TEXT:
                    await self.tratar_mensagem(maquina, ws, mensagem.data)
        except (asyncio.TimeoutError, TypeError, ConnectionError):
            pass
        except Exception:                              # nunca deixar uma ficha derrubar a mesa
            log.exception("erro inesperado na conversa com o agente %s",
                          maquina.id[:8] if maquina else "?")
        finally:
            liberar()
            if maquina is not None and maquina.ws is ws:
                motivo = (f"Agente avisou antes de sair: {maquina.despedida}" if maquina.despedida
                          else "Conexão caiu de repente (agente encerrado, máquina desligada ou rede cortada)")
                await self._marcar_desconectada(maquina, motivo)
        return ws

    async def tratar_mensagem(self, maquina: Maquina, ws, texto_bruto: str):
        """Uma mensagem de um agente já pareado. Nada do que vier aqui derruba a linha."""
        try:
            dados = ler_json(texto_bruto)
        except MensagemInvalida:
            return                                     # mensagem fora do protocolo: ignora
        tipo = dados.get("t")
        maquina.ultimo_sinal = time.monotonic()
        if tipo == "sinal":
            resumo = validar_resumo(dados.get("resumo"))
            mudou = resumo != maquina.resumo
            maquina.resumo = resumo
            if mudou:
                await self.difundir_maquina(maquina)
        elif tipo == "eventos":
            lote = dados.get("lote")
            ids = await self._receber_eventos(maquina, lote if isinstance(lote, list) else [])
            await ws.send_json({"t": "recebido", "ids": ids})
        elif tipo == "resposta":
            # Só a máquina que recebeu o comando pode respondê-lo.
            pendente = self.pendentes.get(texto(dados.get("id"), 64))
            if pendente and pendente[0] == maquina.id:
                del self.pendentes[dados["id"]]
                if not pendente[1].done():
                    pendente[1].set_result(dados)
        elif tipo == "identificacao" and self.sessao:
            if time.monotonic() - maquina.ultima_identificacao < INTERVALO_IDENTIFICACAO:
                return                                 # repetição em rajada: ignora
            maquina.ultima_identificacao = time.monotonic()
            matricula = texto(dados.get("matricula"), 30).strip()
            nome = texto(dados.get("nome"), 120).strip()
            nome = await self._conferir_matricula(maquina, matricula, nome)
            self.banco.identificar(self.sessao["id"], maquina.id, matricula, nome)
            await self.registrar(maquina.id, "identificacao", P.INFO,
                                 f"Estudante identificou-se: {nome or '—'} (matrícula {matricula or '—'})")
            await self.difundir_maquina(maquina)
        elif tipo == "despedida":
            maquina.despedida = texto(dados.get("motivo"), 200)

    async def _conferir_matricula(self, maquina: Maquina, matricula: str, nome: str) -> str:
        """Confere a matrícula digitada com a lista da turma (importada do SUAP).

        É a chamada da prova: se a matrícula está na lista, vale o nome da
        lista; se não está, ou se já foi usada em outra máquina, o
        professor é avisado.
        """
        lista = self.sessao.get("lista") or {}
        if lista:
            if matricula in lista:
                nome = lista[matricula]
            else:
                await self.registrar(maquina.id, "matricula_desconhecida", P.AVISO,
                                     f"Matrícula {matricula or '(vazia)'} não consta na lista da turma")
        for outra, participante in self._participantes().items():
            if matricula and outra != maquina.id and participante.get("matricula") == matricula:
                await self.registrar(maquina.id, "matricula_repetida", P.AVISO,
                                     f"Matrícula {matricula} já foi informada em outra máquina "
                                     f"({self.maquinas[outra].hostname if outra in self.maquinas else outra[:8]})")
        return nome

    async def _marcar_desconectada(self, maquina: Maquina, descricao: str):
        if not maquina.conectada:
            return
        maquina.conectada, maquina.ws = False, None
        maquina.caiu_em = time.time()
        await self.registrar(maquina.id, "desconectada", P.ALERTA, descricao)
        await self.difundir_maquina(maquina)

    async def vigiar_sinais(self):
        """Ronda: quem ficou calado por mais de LIMITE_SEM_SINAL é dado como fora.

        Uma falha numa volta não pode matar a ronda: sem ela, nenhuma queda
        seria mais detectada e a sessão esquecida não se encerraria.
        """
        while True:
            await asyncio.sleep(1)
            try:
                await self._ronda()
            except Exception:
                log.exception("falha na ronda dos sinais (segue na próxima volta)")

    async def _ronda(self):
        """Uma volta da ronda: sinais atrasados e prazo máximo da sessão."""
        agora = time.monotonic()
        for maquina in list(self.maquinas.values()):
            if maquina.conectada and agora - maquina.ultimo_sinal > P.LIMITE_SEM_SINAL:
                ws = maquina.ws
                await self._marcar_desconectada(
                    maquina, f"Sem sinal há {P.LIMITE_SEM_SINAL:.0f} s "
                             "(rede desconectada, máquina travada ou desligada)")
                if ws is not None:
                    asyncio.ensure_future(ws.close())
        # Sessão esquecida aberta: encerra sozinha no prazo máximo.
        if self.sessao and time.time() > self.sessao["limite"]:
            await self.encerrar_sessao(automatico=True)

    async def _enviar(self, maquina: Maquina, mensagem: dict) -> bool:
        if maquina.ws is None or maquina.ws.closed:
            return False
        try:
            await maquina.ws.send_json(mensagem)
            return True
        except Exception:
            return False

    async def comando(self, maquina_id: str, acao: str, espera: float = 12.0, **extra) -> dict:
        """Pede algo ao agente (captura, lista de processos) e aguarda a resposta."""
        maquina = self.maquinas.get(maquina_id)
        if maquina is None or not maquina.conectada:
            return {"ok": False, "erro": "máquina desconectada"}
        comando_id = secrets.token_hex(8)
        futuro = asyncio.get_running_loop().create_future()
        self.pendentes[comando_id] = (maquina_id, futuro)
        if not await self._enviar(maquina, {"t": "comando", "id": comando_id, "acao": acao, **extra}):
            self.pendentes.pop(comando_id, None)
            return {"ok": False, "erro": "falha ao enviar o comando"}
        try:
            return await asyncio.wait_for(futuro, espera)
        except asyncio.TimeoutError:
            self.pendentes.pop(comando_id, None)
            return {"ok": False, "erro": "o agente não respondeu a tempo"}

    # ---------------------------------------------------------------- sessões
    def _sessao_para_agente(self) -> dict | None:
        if not self.sessao:
            return None
        # A lista da turma NÃO vai para as máquinas dos estudantes.
        return {chave: self.sessao[chave] for chave in ("id", "nome", "inicio", "limite", "politica")}

    async def iniciar_sessao(self, nome, turma, professor, duracao_min, politica, lista=None) -> dict:
        if self.sessao:
            raise ValueError("já existe uma sessão em andamento")
        politica = normalizar_politica(politica)
        self.sessao = self.banco.criar_sessao(nome, turma, professor, duracao_min, politica, lista)
        for maquina in self.maquinas.values():
            maquina.zerar_contagem()
            usuario = maquina.resumo.get("usuario") if isinstance(maquina.resumo, dict) else None
            if maquina.conectada and isinstance(usuario, str) and usuario:
                try:                                   # a falha de uma máquina não trava a prova
                    self.banco.identificar(self.sessao["id"], maquina.id, usuario_so=usuario[:60])
                except sqlite3.Error:
                    log.exception("não consegui anotar o usuário de %s", maquina.id[:8])
        conectadas = sum(m.conectada for m in self.maquinas.values())
        await self.registrar(MAQUINA_PAINEL, "sessao_iniciada", P.INFO,
                             f"Sessão iniciada: {nome} ({conectadas} máquina(s) conectada(s))")
        for maquina in self.maquinas.values():
            await self._enviar(maquina, {"t": "sessao", "estado": "iniciada",
                                         "sessao": self._sessao_para_agente()})
        await self.difundir({"t": "estado", "estado": self.estado()})
        return self.sessao

    async def atualizar_politica(self, politica) -> dict:
        politica = normalizar_politica(politica)
        if self.sessao:
            self.sessao["politica"] = politica
            self.banco.atualizar_politica_sessao(self.sessao["id"], politica)
            await self.registrar(MAQUINA_PAINEL, "politica_alterada", P.INFO,
                                 "Regras da sessão alteradas pelo professor")
            for maquina in self.maquinas.values():
                await self._enviar(maquina, {"t": "sessao", "estado": "iniciada",
                                             "sessao": self._sessao_para_agente()})
        else:
            self.banco.salvar_config("politica", politica)
        await self.difundir({"t": "estado", "estado": self.estado()})
        return politica

    async def encerrar_sessao(self, automatico: bool = False) -> dict | None:
        if not self.sessao:
            return None
        await self.registrar(MAQUINA_PAINEL, "sessao_encerrada", P.INFO,
                             "Sessão encerrada automaticamente (prazo máximo atingido)"
                             if automatico else "Sessão encerrada pelo professor")
        encerrada = self.sessao
        encerrada["fim"] = self.banco.encerrar_sessao(encerrada["id"])
        encerrada.update(self.banco.lacre(encerrada["id"]))      # hash final para o professor guardar
        self._janelas_sessao[encerrada["id"]] = (encerrada["inicio"], encerrada["fim"])
        self.sessao = None
        for maquina in self.maquinas.values():
            await self._enviar(maquina, {"t": "sessao", "estado": "encerrada", "id": encerrada["id"]})
            maquina.zerar_contagem()
        await self.difundir({"t": "estado", "estado": self.estado()})
        return encerrada

    # ------------------------------------------------------- ações do professor
    async def capturar_tela(self, maquina_id: str) -> dict:
        """Captura sob demanda — só existe durante a sessão e fica registrada."""
        if not self.sessao:
            return {"ok": False, "erro": "captura só é permitida durante uma sessão"}
        if not self.sessao["politica"].get("permitir_captura", True):
            return {"ok": False, "erro": "captura desativada nas regras desta sessão"}
        resposta = await self.comando(maquina_id, "captura", espera=15)
        if not resposta.get("ok"):
            await self.registrar(maquina_id, "captura_tela", P.INFO,
                                 f"Captura de tela pedida pelo professor falhou: {resposta.get('erro', '?')}")
            return resposta
        imagem = _imagem_jpeg(resposta.get("imagem"))
        if imagem is None:
            await self.registrar(maquina_id, "captura_tela", P.INFO,
                                 "Captura de tela pedida pelo professor falhou: imagem inválida")
            return {"ok": False, "erro": "o agente mandou uma imagem inválida"}
        pasta = self.pasta / "capturas" / self.sessao["id"]
        pasta.mkdir(parents=True, exist_ok=True)
        arquivo = pasta / f"{uuid.uuid4().hex}.jpg"       # nunca o id vindo do agente
        arquivo.write_bytes(imagem)
        captura_id = self.banco.gravar_captura(self.sessao["id"], maquina_id, str(arquivo))
        await self.registrar(maquina_id, "captura_tela", P.INFO,
                             "Captura de tela feita a pedido do professor", {"captura": captura_id})
        return {"ok": True, "captura": captura_id}

    async def listar_processos(self, maquina_id: str) -> dict:
        if not self.sessao:
            return {"ok": False, "erro": "consulta só é permitida durante uma sessão"}
        resposta = await self.comando(maquina_id, "processos")
        if resposta.get("ok"):
            resposta = {"ok": True, "processos": _lista_de_processos(resposta.get("processos"))}
            await self.registrar(maquina_id, "processos_consultados", P.INFO,
                                 "Lista de programas abertos consultada pelo professor")
        return resposta

    async def identificar(self, maquina_id: str, matricula: str, nome: str):
        if not self.sessao or maquina_id not in self.maquinas:
            raise ValueError("sem sessão ativa ou máquina desconhecida")
        matricula, nome = matricula.strip()[:30], nome.strip()[:120]
        nome = nome or (self.sessao.get("lista") or {}).get(matricula, "")
        self.banco.identificar(self.sessao["id"], maquina_id, matricula, nome)
        await self.registrar(maquina_id, "identificacao", P.INFO,
                             f"Professor associou a máquina a {nome.strip() or '—'} "
                             f"(matrícula {matricula.strip() or '—'})")
        await self.difundir_maquina(self.maquinas[maquina_id])

    async def marcar_vistos(self, maquina_id: str):
        if not self.sessao or maquina_id not in self.maquinas:
            return
        self.banco.marcar_vistos(self.sessao["id"], maquina_id)
        maquina = self.maquinas[maquina_id]
        maquina.alertas_pendentes = 0
        await self.difundir({"t": "vistos", "maquina": self.maquina_publica(maquina)})

    async def esquecer(self, maquina_id: str):
        """Tira a máquina da sala.

        A linha é desligada ANTES de fechar, para o encerramento da conversa
        não gravar um alerta "desconectada" nem devolver a máquina à tela.
        Se o agente continuar rodando, ele reconecta e aparece como máquina
        nova (a interface avisa isso ao professor).
        """
        maquina = self.maquinas.pop(maquina_id, None)
        if maquina is not None:
            ws, maquina.ws, maquina.conectada = maquina.ws, None, False
            if ws is not None and not ws.closed:
                await ws.close(code=4410, message=b"removida")
        self.banco.esquecer_maquina(maquina_id)
        await self.difundir({"t": "estado", "estado": self.estado()})


LIMITE_CAPTURA = 8 * 1024 * 1024


def _lista_de_processos(bruta) -> list[dict]:
    """Programas abertos no formato da tela: [{"nome": str, "n": int}], agrupados por nome.

    O agente Python já manda agrupado; o Rust manda um item por processo
    (com pid). Qualquer outra coisa é descartada.
    """
    contagem: dict[str, int] = {}
    for item in bruta if isinstance(bruta, list) else []:
        if not isinstance(item, dict):
            continue
        nome = texto(item.get("nome"), 80)
        n = item.get("n", 1)
        if not isinstance(n, int) or isinstance(n, bool) or not 0 < n < 10_000:
            n = 1
        if nome and (nome in contagem or len(contagem) < 500):
            contagem[nome] = contagem.get(nome, 0) + n
    return [{"nome": nome, "n": n} for nome, n in sorted(contagem.items(), key=lambda x: x[0].lower())]


def _imagem_jpeg(texto) -> bytes | None:
    """Bytes da captura, se forem mesmo um JPEG de tamanho razoável."""
    if not isinstance(texto, str) or len(texto) > LIMITE_CAPTURA * 4 // 3 + 4:
        return None
    try:
        imagem = base64.b64decode(texto, validate=True)
    except ValueError:                                 # binascii.Error
        return None
    if not imagem.startswith(b"\xff\xd8\xff") or len(imagem) > LIMITE_CAPTURA:
        return None
    return imagem


def enderecos_locais() -> list[str]:
    """Endereços IPv4 deste computador na rede (para mostrar no pareamento)."""
    import socket

    import psutil
    saida = []
    for enderecos in psutil.net_if_addrs().values():
        for endereco in enderecos:
            if endereco.family == socket.AF_INET and not endereco.address.startswith("127."):
                saida.append(endereco.address)
    return saida
