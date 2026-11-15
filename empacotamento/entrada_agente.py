"""Ponto de entrada do executável atalaia-agente (usado pelo PyInstaller)."""
from atalaia.agente.__main__ import principal

if __name__ == "__main__":
    principal()
