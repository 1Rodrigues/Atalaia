"""Executável do agente:  atalaia-agente <comando>  (ou  python -m atalaia.agente).

Um único programa com quatro papéis, escolhidos pelo primeiro argumento:

    configurar   grava o código de pareamento (feito uma vez, na instalação)
    nucleo       o monitor em si (roda como serviço do sistema)
    vigia        o guarda que confere o núcleo (segundo serviço)
    auxiliar     aviso na tela, matrícula e captura (roda na sessão do estudante)
    estado       mostra a situação do agente nesta máquina
"""

from __future__ import annotations

import argparse
import json
import time

from .. import __version__


def principal(argumentos=None):
    leitor = argparse.ArgumentParser(prog="atalaia-agente", description="Agente do estudante do Atalaia.")
    leitor.add_argument("--versao", action="version", version=__version__)
    comandos = leitor.add_subparsers(dest="comando", required=True)
    configurar = comandos.add_parser("configurar", help="gravar o código de pareamento")
    configurar.add_argument("--codigo", required=True, help="código ATL1-... mostrado no painel")
    configurar.add_argument("--painel", help="IP do computador do professor (opcional; "
                                             "sem ele o agente descobre sozinho na rede local)")
    configurar.add_argument("--servico", action="store_true",
                            help="marcar que o agente roda como serviço do sistema")
    for nome, ajuda in (("nucleo", "executar o monitor"), ("vigia", "executar o vigia"),
                        ("auxiliar", "executar o auxiliar de tela"),
                        ("estado", "mostrar a situação do agente")):
        comandos.add_parser(nome, help=ajuda)
    opcoes = leitor.parse_args(argumentos)

    if opcoes.comando == "configurar":
        from . import local
        config = local.configurar(opcoes.codigo, opcoes.painel, opcoes.servico)
        print(f"Agente configurado. Identidade desta máquina: {local.maquina_id(config)}")
    elif opcoes.comando == "nucleo":
        from .nucleo import rodar_nucleo
        rodar_nucleo()
    elif opcoes.comando == "vigia":
        from .vigia import rodar_vigia
        rodar_vigia()
    elif opcoes.comando == "auxiliar":
        from .auxiliar import rodar_auxiliar
        rodar_auxiliar()
    elif opcoes.comando == "estado":
        from . import local, vigia
        bilhete = local.ler_sessao()
        print(json.dumps({
            "versao": __version__,
            "nucleo": vigia.examinar("nucleo")[0], "vigia": vigia.examinar("vigia")[0],
            "avaliacao_em_andamento": bool(bilhete),
            "avaliacao": bilhete["sessao"]["nome"] if bilhete else None,
            "ocorrencias_aguardando_entrega": local.Fila().tamanho(),
            "hora": time.strftime("%d/%m/%Y %H:%M:%S"),
        }, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    principal()
