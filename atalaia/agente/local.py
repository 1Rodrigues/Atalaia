"""O que o agente guarda no disco da máquina do estudante.

Analogia: a mochila do vigia. Dentro dela há (1) a credencial do
laboratório (``config.json``), (2) um bloco de ocorrências ainda não
entregues à torre (``fila.db``), (3) o bilhete com as regras da avaliação
em curso (``sessao.json``) e (4) o "pulso" — um papelzinho que cada parte
do agente carimba a cada segundo para provar que está viva.
A mochila fica numa pasta que só o administrador do sistema abre.
"""

from __future__ import annotations

import hashlib
import json
import os
import socket
import sqlite3
import time
import uuid
from pathlib import Path

import psutil

from ..comum import pareamento
from ..comum.caminhos import garantir_pasta, pasta_agente

LIMITE_FILA = 20_000        # teto de ocorrências guardadas sem entrega


def pasta() -> Path:
    return garantir_pasta(pasta_agente())


# --- Credencial ---------------------------------------------------------------

def carregar_config() -> dict:
    arquivo = pasta() / "config.json"
    if not arquivo.exists():
        raise SystemExit("Agente não configurado. Rode:  atalaia-agente configurar --codigo ATL1-...")
    return json.loads(arquivo.read_text(encoding="utf-8"))


def configurar(codigo: str, painel: str | None = None, servico: bool = False) -> dict:
    """Grava a credencial a partir do código de pareamento mostrado no painel."""
    dados = pareamento.abrir_codigo(codigo)
    arquivo = pasta() / "config.json"
    anterior = json.loads(arquivo.read_text(encoding="utf-8")) if arquivo.exists() else {}
    config = {**dados, "painel": painel or None, "servico": bool(servico),
              # identidade da instalação: mantida se o agente for reconfigurado
              "instalacao": anterior.get("instalacao") or uuid.uuid4().hex}
    arquivo.write_text(json.dumps(config, indent=2), encoding="utf-8")
    try:
        os.chmod(arquivo, 0o600)
    except OSError:
        pass
    return config


def maquina_id(config: dict) -> str:
    """Identidade da máquina = instalação + nome do computador.

    Laboratórios costumam clonar o mesmo disco em todas as máquinas; juntar
    o nome do computador evita que dois clones apareçam como um só.
    """
    bruto = f"{config['instalacao']}|{socket.gethostname().lower()}"
    return hashlib.sha256(bruto.encode()).hexdigest()[:32]


# --- Bilhete da sessão ----------------------------------------------------------

def ler_sessao() -> dict | None:
    """Sessão em curso gravada no disco: {"sessao": {...}, "desvio": segundos}."""
    try:
        dados = json.loads((pasta() / "sessao.json").read_text(encoding="utf-8"))
        limite = float(dados["sessao"]["limite"])
    except (OSError, ValueError, KeyError, TypeError):
        return None
    if time.time() + float(dados.get("desvio", 0)) > limite:
        limpar_sessao()                   # prazo vencido: o bilhete perde a validade
        return None
    return dados


def gravar_sessao(sessao: dict, desvio: float):
    arquivo = pasta() / "sessao.json"
    temporario = arquivo.with_suffix(".tmp")
    temporario.write_text(json.dumps({"sessao": sessao, "desvio": desvio}), encoding="utf-8")
    os.replace(temporario, arquivo)       # troca atômica: nunca fica pela metade


def limpar_sessao():
    try:
        (pasta() / "sessao.json").unlink()
    except OSError:
        pass


# --- Bloco de ocorrências (fila que sobrevive a queda de rede e de energia) ---

class Fila:
    def __init__(self):
        self.db = sqlite3.connect(str(pasta() / "fila.db"), timeout=5, check_same_thread=False)
        self.db.execute("PRAGMA journal_mode=WAL")
        self.db.execute("CREATE TABLE IF NOT EXISTS eventos "
                        "(ordem INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT UNIQUE, corpo TEXT)")
        self.db.commit()

    def adicionar(self, evento: dict):
        try:
            self.db.execute("INSERT OR IGNORE INTO eventos (id, corpo) VALUES (?, ?)",
                            (evento["id"], json.dumps(evento, ensure_ascii=False)))
            # Se a fila estourar, descarta as ocorrências mais antigas.
            self.db.execute("DELETE FROM eventos WHERE ordem <= "
                            "(SELECT MAX(ordem) FROM eventos) - ?", (LIMITE_FILA,))
            self.db.commit()
        except sqlite3.Error:
            pass

    def lote(self, quantidade: int = 100) -> list[dict]:
        try:
            linhas = self.db.execute("SELECT corpo FROM eventos ORDER BY ordem LIMIT ?",
                                     (quantidade,)).fetchall()
        except sqlite3.Error:
            return []
        return [json.loads(l[0]) for l in linhas]

    def confirmar(self, ids: list[str]):
        """A torre acusou recebimento: pode riscar do bloco."""
        try:
            self.db.executemany("DELETE FROM eventos WHERE id=?", [(i,) for i in ids])
            self.db.commit()
        except sqlite3.Error:
            pass

    def tamanho(self) -> int:
        try:
            return self.db.execute("SELECT COUNT(*) FROM eventos").fetchone()[0]
        except sqlite3.Error:
            return 0


# --- Pulso ------------------------------------------------------------------------

def carimbar_pulso(nome: str, encerrando: bool = False):
    """Registra "estou vivo agora" para o parceiro conferir."""
    eu = psutil.Process()
    dados = {"pid": eu.pid, "criado": eu.create_time(), "ts": time.time(), "encerrando": encerrando}
    arquivo = pasta() / f"pulso-{nome}.json"
    temporario = arquivo.with_suffix(".tmp")
    try:
        temporario.write_text(json.dumps(dados), encoding="utf-8")
        os.replace(temporario, arquivo)
    except OSError:
        pass


def ler_pulso(nome: str) -> dict | None:
    try:
        return json.loads((pasta() / f"pulso-{nome}.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None


def em_manutencao() -> bool:
    """O desinstalador cria este arquivo para o agente sair sem se reerguer."""
    return (pasta() / "manutencao").exists()
