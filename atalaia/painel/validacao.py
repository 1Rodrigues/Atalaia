"""Conferência do que chega dos agentes, num lugar só.

Analogia: o balcão de protocolo da torre. Toda ficha que vem de uma
máquina do laboratório passa por aqui antes de ir para o livro ou para a
tela do professor. Ficha com campo no formato errado não entra — e,
principalmente, nunca derruba o balcão.

Um agente pareado pode estar adulterado (o estudante tem a máquina na
mão), então nada do que ele manda é confiável: números podem vir como
NaN, textos como listas, dicionários como números.
"""

from __future__ import annotations

import json
import math
import re

from ..comum import protocolo as P

# Identidade da máquina: hex de 32 caracteres nos agentes oficiais. Aceita
# um pouco mais (letras, números, "-" e "_") para ferramentas de teste,
# mas nunca "/", "." ou espaços — o id vira nome de rota e de arquivo.
FORMATO_MAQUINA = re.compile(r"^[A-Za-z0-9_-]{8,64}$")
FORMATO_SESSAO = re.compile(r"^[0-9a-f]{32}$")
LIMITE_RESUMO = 2048            # bytes do "resumo" serializado (sinal de vida)


class MensagemInvalida(ValueError):
    """A mensagem não segue o protocolo e deve ser ignorada (ou a linha fechada)."""


class _NaoFinito:
    """Marca deixada no lugar de NaN/Infinity: não é número nem é serializável.

    Recusar a mensagem inteira faria o agente reenviar o mesmo lote para
    sempre (nada seria confirmado); com a marca, só o campo estragado
    invalida o evento ou o resumo em que está.
    """
    __slots__ = ()

    def __repr__(self):
        return "<não finito>"


NAO_FINITO = _NaoFinito()


def ler_json(texto) -> dict:
    """``json.loads`` que troca NaN/Infinity por uma marca inválida e exige um objeto."""
    try:
        dados = json.loads(texto, parse_constant=lambda _nome: NAO_FINITO)
    except (TypeError, ValueError) as erro:     # JSONDecodeError e MensagemInvalida
        raise MensagemInvalida(str(erro)) from erro
    if not isinstance(dados, dict):
        raise MensagemInvalida("a mensagem não é um objeto JSON")
    return dados


def texto(valor, limite: int, padrao: str = "") -> str:
    """Texto curto vindo do agente: só aceita str (ou número), cortado no limite."""
    if isinstance(valor, str):
        return valor[:limite]
    if isinstance(valor, (int, float)) and not isinstance(valor, bool) and math.isfinite(valor):
        return str(valor)[:limite]
    return padrao


def numero_finito(valor) -> float:
    if isinstance(valor, bool) or not isinstance(valor, (int, float)):
        raise MensagemInvalida("número esperado")
    valor = float(valor)
    if not math.isfinite(valor):
        raise MensagemInvalida("número não finito")
    return valor


def validar_ola(ola: dict) -> dict:
    """Aperto de mão: devolve só os campos conhecidos, já limpos."""
    maquina_id = ola.get("maquina_id")
    if not isinstance(maquina_id, str) or not FORMATO_MAQUINA.match(maquina_id):
        raise MensagemInvalida("identidade da máquina em formato inválido")
    return {
        "maquina_id": maquina_id,
        "hostname": texto(ola.get("hostname"), 80, "?") or "?",
        "so": texto(ola.get("so"), 80),
        "versao": texto(ola.get("versao"), 20),
        "usuario": texto(ola.get("usuario"), 60) or None,
    }


def validar_resumo(resumo) -> dict:
    """Resumo do sinal de vida: dicionário pequeno, com ``usuario`` em texto."""
    if not isinstance(resumo, dict):
        return {}
    try:
        tamanho = len(json.dumps(resumo, allow_nan=False))
    except (TypeError, ValueError):
        return {}
    if tamanho > LIMITE_RESUMO:
        return {}
    limpo = dict(resumo)
    if "usuario" in limpo:
        limpo["usuario"] = texto(limpo["usuario"], 60) or None
    return limpo


def validar_evento(evento) -> dict:
    """Ficha de ocorrência vinda do agente. Levanta ``MensagemInvalida`` se não servir."""
    if not isinstance(evento, dict):
        raise MensagemInvalida("evento não é objeto")
    ident = evento.get("id")
    if not isinstance(ident, str) or not 1 <= len(ident) <= 64:
        raise MensagemInvalida("id do evento inválido")
    if evento.get("gravidade") not in P.GRAVIDADES:
        raise MensagemInvalida("gravidade inválida")
    if not isinstance(evento.get("tipo"), str) or not isinstance(evento.get("descricao"), str):
        raise MensagemInvalida("tipo e descrição devem ser texto")
    detalhes = evento.get("detalhes")
    if detalhes is None:
        detalhes = {}
    if not isinstance(detalhes, dict):
        raise MensagemInvalida("detalhes devem ser objeto")
    try:
        json.dumps(detalhes, allow_nan=False)
    except (TypeError, ValueError) as erro:
        raise MensagemInvalida("detalhes com valor inválido") from erro
    sessao_id = evento.get("sessao_id")
    if not isinstance(sessao_id, str):
        raise MensagemInvalida("sessão inválida")
    return {"id": ident, "sessao_id": sessao_id, "ts": numero_finito(evento.get("ts")),
            "tipo": evento["tipo"], "gravidade": evento["gravidade"],
            "descricao": evento["descricao"], "detalhes": detalhes}


def id_do_evento(evento) -> str | None:
    """Id a confirmar ao agente, mesmo quando o evento é descartado (para sair da fila)."""
    if isinstance(evento, dict) and isinstance(evento.get("id"), str):
        return evento["id"][:64]
    return None
