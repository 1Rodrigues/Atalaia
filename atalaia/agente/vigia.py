"""Vigia: a dupla que não deixa o agente cair em silêncio (requisito 3.2 c).

Analogia: dois guardas que se revezam conferindo um ao outro. O agente
roda como dois processos — o NÚCLEO (que monitora) e o VIGIA (este
arquivo). Cada um carimba um "pulso" por segundo; cada um confere o pulso
do outro. Se um for encerrado, pausado ou travar, o outro percebe em
poucos segundos, registra a ocorrência e o põe de pé de novo.

Para derrubar o agente sem deixar rastro, o estudante teria de parar os
dois no mesmo instante — e mesmo assim o painel acusa a falta de sinal.
"""

from __future__ import annotations

import os
import subprocess
import sys
import time

import psutil

from ..comum import protocolo as P
from ..comum.caminhos import WINDOWS
from . import local

PULSO_VELHO = 8.0          # pulso mais antigo que isso = parceiro travado
CARENCIA = 10.0            # tempo dado ao parceiro para subir antes de estranhar
ROTULO = {"nucleo": "Núcleo", "vigia": "Vigia"}
SERVICO = {"nucleo": "atalaia-agente", "vigia": "atalaia-vigia"}
TAREFA = {"nucleo": "Atalaia Nucleo", "vigia": "Atalaia Vigia"}


def comando_base() -> list[str]:
    """Como chamar o próprio agente (executável empacotado ou python -m)."""
    if getattr(sys, "frozen", False):
        return [sys.executable]
    return [sys.executable, "-m", "atalaia.agente"]


def examinar(nome: str) -> tuple[str, dict | None]:
    """Estado do parceiro: ok, ausente, morto, pausado ou travado."""
    pulso = local.ler_pulso(nome)
    if pulso is None:
        return "ausente", None
    try:
        processo = psutil.Process(int(pulso["pid"]))
        # Mesmo número de processo E mesma hora de nascimento = é ele mesmo.
        if abs(processo.create_time() - float(pulso["criado"])) > 2:
            return "morto", pulso
        if processo.status() in (psutil.STATUS_STOPPED, psutil.STATUS_ZOMBIE):
            return ("pausado" if processo.status() == psutil.STATUS_STOPPED else "morto"), pulso
    except (psutil.Error, KeyError, ValueError):
        return "morto", pulso
    if time.time() - float(pulso.get("ts", 0)) > PULSO_VELHO:
        return "travado", pulso
    return "ok", pulso


def em_execucao(nome: str) -> bool:
    """Já existe outra cópia viva deste componente? (evita rodar em dobro)"""
    estado, pulso = examinar(nome)
    return estado in ("ok", "pausado", "travado") and pulso and int(pulso["pid"]) != os.getpid()


def sistema_desligando() -> bool:
    """O computador está sendo desligado ou reiniciado?"""
    if WINDOWS:
        return False
    if os.path.exists("/run/nologin") or os.path.exists("/run/systemd/shutdown/scheduled"):
        return True
    try:
        estado = subprocess.run(["systemctl", "is-system-running"], capture_output=True,
                                text=True, timeout=2).stdout.strip()
        return estado == "stopping"
    except (OSError, subprocess.SubprocessError):
        return False


def reerguer(nome: str, servico: bool):
    """Põe o parceiro de pé: pelo gerenciador de serviços, ou direto."""
    try:
        if servico and WINDOWS:
            subprocess.run(["schtasks", "/Run", "/TN", TAREFA[nome]], capture_output=True, timeout=10,
                           creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        elif servico:
            subprocess.run(["systemctl", "start", SERVICO[nome]], capture_output=True, timeout=10)
        else:
            extras = ({"creationflags": 0x00000008 | 0x00000200} if WINDOWS      # desacoplado
                      else {"start_new_session": True})
            subprocess.Popen(comando_base() + [nome], stdin=subprocess.DEVNULL,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, **extras)
    except (OSError, subprocess.SubprocessError):
        pass


def reerguer_auxiliar():
    """Windows: relança o auxiliar de tela na sessão do usuário logado."""
    try:
        subprocess.run(["schtasks", "/Run", "/TN", "Atalaia Auxiliar"], capture_output=True, timeout=10,
                       creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    except (OSError, subprocess.SubprocessError):
        pass


class Ronda:
    """Conferência periódica do parceiro. ``emitir(tipo, gravidade, descricao)``."""

    def __init__(self, parceiro: str, servico: bool, emitir):
        self.parceiro, self.servico, self.emitir = parceiro, servico, emitir
        self.inicio = time.monotonic()
        self.incidente: str | None = None
        self.ultima_acao = 0.0

    def passo(self):
        if local.em_manutencao():
            return                                    # desinstalação em curso: não interfere
        estado, pulso = examinar(self.parceiro)
        agora = time.monotonic()
        rotulo = ROTULO[self.parceiro]
        if estado == "ok":
            if self.incidente:
                self.emitir("agente_recuperado", P.INFO, f"{rotulo} do agente voltou a funcionar")
                self.incidente = None
            return
        if estado == "ausente" and agora - self.inicio < CARENCIA:
            return                                    # ainda subindo
        if self.incidente and agora - self.ultima_acao < CARENCIA:
            return                                    # já agimos; aguarda o efeito
        if sistema_desligando():
            return

        if estado == "pausado":
            try:
                psutil.Process(int(pulso["pid"])).resume()
            except (psutil.Error, KeyError, ValueError):
                pass
            descricao = f"{rotulo} do agente foi pausado (processo suspenso) — retomado automaticamente"
        elif estado == "travado":
            try:
                psutil.Process(int(pulso["pid"])).kill()
            except (psutil.Error, KeyError, ValueError):
                pass
            reerguer(self.parceiro, self.servico)
            descricao = f"{rotulo} do agente parou de responder — reiniciado automaticamente"
        else:
            reerguer(self.parceiro, self.servico)
            como = "recebeu ordem de parada" if (pulso or {}).get("encerrando") else "foi encerrado à força"
            descricao = f"{rotulo} do agente {como} — reiniciado automaticamente"
        if self.incidente is None:                    # uma ocorrência por incidente
            self.emitir("agente_interrompido", P.ALERTA, descricao)
        self.incidente, self.ultima_acao = estado, agora


def rodar_vigia():
    """Processo do vigia: carimba o próprio pulso e confere o núcleo."""
    config = local.carregar_config()
    if em_execucao("vigia"):
        return
    fila = local.Fila()

    def emitir(tipo, gravidade, descricao):
        bilhete = local.ler_sessao()                  # só registra durante a avaliação
        if not bilhete:
            return
        fila.adicionar(P.novo_evento(tipo, gravidade, descricao, {"origem": "vigia"},
                                     bilhete["sessao"]["id"],
                                     time.time() + float(bilhete.get("desvio", 0))))

    ronda = Ronda("nucleo", bool(config.get("servico")), emitir)
    try:
        while not local.em_manutencao():
            local.carimbar_pulso("vigia")
            ronda.passo()
            time.sleep(1)
    except KeyboardInterrupt:
        pass
    finally:
        local.carimbar_pulso("vigia", encerrando=True)
