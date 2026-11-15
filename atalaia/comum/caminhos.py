"""Onde cada parte do Atalaia guarda seus arquivos.

Analogia: o "endereço do armário" de cada um. O agente guarda as coisas
num armário trancado do sistema (só o administrador abre); o painel guarda
na pasta do próprio professor. A variável ``ATALAIA_DADOS`` troca o
endereço — usada nos testes e no modo de desenvolvimento.
"""

from __future__ import annotations

import os
import sys
from pathlib import Path

WINDOWS = sys.platform.startswith("win")


def pasta_agente() -> Path:
    """Pasta de dados do agente (configuração, fila de eventos, pulsos)."""
    if os.environ.get("ATALAIA_DADOS"):
        return Path(os.environ["ATALAIA_DADOS"])
    if WINDOWS:
        return Path(os.environ.get("ProgramData", r"C:\ProgramData")) / "Atalaia" / "agente"
    return Path("/var/lib/atalaia-agente")


def pasta_painel() -> Path:
    """Pasta de dados do painel (banco de eventos, certificado, capturas)."""
    if os.environ.get("ATALAIA_DADOS"):
        return Path(os.environ["ATALAIA_DADOS"])
    if WINDOWS:
        base = os.environ.get("LOCALAPPDATA") or str(Path.home() / "AppData" / "Local")
        return Path(base) / "Atalaia" / "painel"
    base = os.environ.get("XDG_DATA_HOME") or str(Path.home() / ".local" / "share")
    return Path(base) / "atalaia-painel"


def garantir_pasta(pasta: Path, privada: bool = True) -> Path:
    """Cria a pasta se faltar; ``privada`` fecha o acesso a outros usuários."""
    pasta.mkdir(parents=True, exist_ok=True)
    if privada and not WINDOWS:
        try:
            os.chmod(pasta, 0o700)           # só o dono entra (rwx------)
        except OSError:
            pass
    return pasta


def pasta_web() -> Path:
    """Arquivos da interface (HTML/CSS/JS), também dentro do executável."""
    base = getattr(sys, "_MEIPASS", None)    # PyInstaller desempacota aqui
    if base:
        return Path(base) / "atalaia" / "painel" / "web"
    return Path(__file__).resolve().parent.parent / "painel" / "web"
