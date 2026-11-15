"""Cadeia de hash do registro de eventos.

Analogia: um caderno de atas em que cada linha começa repetindo o
"carimbo" da linha anterior. Se alguém arrancar ou reescrever uma linha
no meio, os carimbos seguintes deixam de bater e a adulteração aparece.
"""

from __future__ import annotations

import hashlib
import json

# Carimbo usado antes do primeiro evento (a "capa" do caderno).
HASH_INICIAL = "0" * 64

# Campos do evento que entram no carimbo, sempre nesta ordem.
CAMPOS = ("id", "sessao_id", "maquina_id", "ts", "ts_recebido",
          "tipo", "gravidade", "descricao", "detalhes")


def forma_canonica(registro: dict) -> str:
    """Transforma o registro num texto sempre igual para o mesmo conteúdo.

    Sem isso, {"a":1,"b":2} e {"b":2,"a":1} gerariam carimbos diferentes
    mesmo dizendo a mesma coisa.
    """
    recorte = {campo: registro.get(campo) for campo in CAMPOS}
    return json.dumps(recorte, sort_keys=True, ensure_ascii=False,
                      separators=(",", ":"))


def calcular_hash(hash_anterior: str, registro: dict) -> str:
    """Carimbo desta linha = SHA-256(carimbo anterior + conteúdo da linha)."""
    material = hash_anterior + "\n" + forma_canonica(registro)
    return hashlib.sha256(material.encode("utf-8")).hexdigest()


def verificar(registros: list[dict]) -> tuple[bool, int | None]:
    """Confere o caderno inteiro, linha a linha.

    Devolve (True, None) se tudo bate, ou (False, posição) apontando a
    primeira linha cujo carimbo não confere.
    """
    anterior = HASH_INICIAL
    for posicao, registro in enumerate(registros):
        if registro.get("hash_anterior") != anterior:
            return False, posicao
        if calcular_hash(anterior, registro) != registro.get("hash"):
            return False, posicao
        anterior = registro["hash"]
    return True, None
