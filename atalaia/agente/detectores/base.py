"""Molde comum dos detectores.

Analogia: cada detector é um vigia com uma única tarefa (um olha os
programas, outro a rede, outro os pendrives). Todos seguem a mesma
rotina: recebem as regras no início da avaliação (``iniciar``), fazem
uma ronda periódica (``verificar``) e largam o posto ao final
(``parar``). Fora da avaliação nenhum deles trabalha.
"""

from __future__ import annotations

from ...comum import protocolo as P

# Uma ocorrência: (tipo, gravidade, descrição, detalhes)
Ocorrencia = tuple[str, str, str, dict]


class Detector:
    nome = "detector"
    intervalo = 2.0          # segundos entre uma ronda e outra

    def __init__(self):
        self.politica: dict = {}

    def iniciar(self, politica: dict) -> list[Ocorrencia]:
        """Começo da avaliação: guarda as regras e tira a "foto inicial"."""
        self.politica = politica
        return []

    def atualizar(self, politica: dict):
        """O professor mudou as regras no meio da avaliação."""
        self.politica = politica

    def verificar(self) -> list[Ocorrencia]:
        """Uma ronda. Devolve as ocorrências novas desde a ronda anterior."""
        return []

    def parar(self):
        """Fim da avaliação: solta recursos e esquece o que viu."""


def alerta(tipo, descricao, **detalhes) -> Ocorrencia:
    return (tipo, P.ALERTA, descricao, detalhes)


def aviso(tipo, descricao, **detalhes) -> Ocorrencia:
    return (tipo, P.AVISO, descricao, detalhes)


def info(tipo, descricao, **detalhes) -> Ocorrencia:
    return (tipo, P.INFO, descricao, detalhes)
