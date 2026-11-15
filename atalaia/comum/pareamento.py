"""Pareamento entre o painel e os agentes de um laboratório.

Analogia: a "chave da sala". O painel gera um segredo (token) e um
certificado; o código de pareamento junta os dois num texto único que o
técnico cola na instalação dos agentes. Com ele o agente sabe (1) provar
que pertence àquele laboratório e (2) reconhecer o painel verdadeiro —
como conferir a assinatura de alguém antes de entregar um documento.
"""

from __future__ import annotations

import base64
import hashlib
import hmac
import json
import secrets

PREFIXO = "ATL1-"


def novo_token() -> str:
    """Segredo aleatório do laboratório (64 caracteres hexadecimais)."""
    return secrets.token_hex(32)


def montar_codigo(token: str, impressao_digital: str, porta: int) -> str:
    """Empacota token + impressão digital do certificado + porta."""
    bruto = json.dumps({"t": token, "f": impressao_digital, "p": porta},
                       separators=(",", ":")).encode()
    return PREFIXO + base64.urlsafe_b64encode(bruto).decode().rstrip("=")


def abrir_codigo(codigo: str) -> dict:
    """Desempacota o código colado na instalação do agente."""
    codigo = codigo.strip()
    if not codigo.startswith(PREFIXO):
        raise ValueError("código de pareamento inválido (prefixo)")
    corpo = codigo[len(PREFIXO):]
    corpo += "=" * (-len(corpo) % 4)          # devolve o enchimento do base64
    try:
        dados = json.loads(base64.urlsafe_b64decode(corpo))
        return {"token": str(dados["t"]), "impressao_digital": str(dados["f"]),
                "porta": int(dados["p"])}
    except Exception as erro:                 # qualquer defeito = código ruim
        raise ValueError("código de pareamento inválido") from erro


def assinar(token: str, mensagem: str) -> str:
    """Assinatura HMAC: prova que quem escreveu a mensagem conhece o token."""
    return hmac.new(token.encode(), mensagem.encode(), hashlib.sha256).hexdigest()


def conferir(token: str, mensagem: str, assinatura: str) -> bool:
    """Compara assinaturas em tempo constante (não dá pista a quem chuta)."""
    return hmac.compare_digest(assinar(token, mensagem), str(assinatura))


def tokens_iguais(a: str, b: str) -> bool:
    return hmac.compare_digest(str(a).encode(), str(b).encode())
