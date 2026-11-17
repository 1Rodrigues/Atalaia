"""O agente novo (Rust, pasta ``agente/``) conversando com o painel de verdade.

Roda quando o executável existe (``cargo build --release --manifest-path agente/Cargo.toml``);
sem ele os testes são pulados. No Linux o agente usa a camada de desenvolvimento (processos pelo
``/proc``): o que se confere aqui é o que é igual em todos os sistemas — pareamento, TLS com
certificado fixado, modo de sessão, fila em disco e retomada.
"""

import asyncio
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

import pytest

from conftest import aguardar

RAIZ = Path(__file__).resolve().parent.parent
SUFIXO = ".exe" if sys.platform.startswith("win") else ""
AGENTE = RAIZ / "agente" / "target" / "release" / f"atalaia-agente{SUFIXO}"
ATOR = RAIZ / "bench" / "banca" / "ator" / "target" / "release" / f"banca-ator{SUFIXO}"

pytestmark = pytest.mark.skipif(not AGENTE.exists() or not ATOR.exists(),
                                reason="agente Rust ou programa-ator não compilados")


class AgenteRust:
    def __init__(self, painel, pasta: Path):
        self.painel, self.pasta = painel, pasta
        self.ambiente = dict(os.environ, ATALAIA_DADOS=str(pasta / "dados"), HOME=str(pasta / "casa"),
                             USERPROFILE=str(pasta / "casa"))
        (pasta / "casa").mkdir(parents=True, exist_ok=True)
        self.processo = None

    def configurar(self, codigo=None):
        return subprocess.run([str(AGENTE), "configurar", "--codigo",
                               codigo or self.painel.central.codigo_pareamento(), "--painel", "127.0.0.1"],
                              env=self.ambiente, capture_output=True, text=True)

    def ligar(self):
        self.processo = subprocess.Popen([str(AGENTE), "nucleo", "--console"], env=self.ambiente,
                                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def matar(self):
        if self.processo and self.processo.poll() is None:
            self.processo.kill()
            self.processo.wait(5)

    def fila(self) -> int:
        pasta = self.pasta / "dados" / "fila"
        return len(list(pasta.glob("*.ev"))) if pasta.exists() else 0


@pytest.fixture
def agente_rust(painel, tmp_path):
    agente = AgenteRust(painel, tmp_path)
    assert agente.configurar().returncode == 0
    agente.ligar()
    yield agente
    agente.matar()


def unica(painel):
    return next(iter(painel.central.maquinas.values()))


def ator(tmp_path: Path, nome: str) -> Path:
    destino = tmp_path / f"{nome}{SUFIXO}"
    shutil.copy2(ATOR, destino)
    return destino


async def test_fora_de_sessao_nada_e_observado(painel, agente_rust, tmp_path):
    central = painel.central
    await aguardar(lambda: central.maquinas and unica(painel).conectada, 15)
    assert unica(painel).versao == "0.2.0"
    programa = subprocess.Popen([str(ator(tmp_path, "ollama")), "dorme", "3"])
    await asyncio.sleep(2.5)
    programa.wait(5)
    assert agente_rust.fila() == 0                       # nenhuma ocorrência anotada
    assert not (tmp_path / "dados" / "sessao.json").exists()


async def test_avaliacao_completa_com_programa_bloqueado(painel, agente_rust, tmp_path):
    central = painel.central
    await aguardar(lambda: central.maquinas and unica(painel).conectada, 15)
    sessao = await central.iniciar_sessao("Prova", "ADS", "Prof.", 60, None)
    eventos = lambda: central.banco.eventos(sessao["id"], unica(painel).id)   # noqa: E731
    await aguardar(lambda: any(e["tipo"] == "monitoramento_iniciado" for e in eventos()), 15)

    programa = subprocess.Popen([str(ator(tmp_path, "ollama")), "dorme", "4"])
    await aguardar(lambda: any(e["tipo"] == "processo_bloqueado" and "ollama" in e["descricao"]
                               for e in eventos()), 15)
    programa.wait(8)
    await aguardar(lambda: agente_rust.fila() == 0, 10)   # tudo entregue e confirmado
    assert central.banco.verificar_integridade(sessao["id"])["integro"]

    await central.encerrar_sessao()
    await aguardar(lambda: not (tmp_path / "dados" / "sessao.json").exists(), 10)
    # depois do fim, o mesmo programa não gera mais nada
    antes = len(central.banco.eventos(sessao["id"]))
    subprocess.Popen([str(ator(tmp_path, "ollama")), "dorme", "2"]).wait(6)
    await asyncio.sleep(1.5)
    assert len(central.banco.eventos(sessao["id"])) <= antes + 1     # no máximo o "encerrado"


async def test_agente_morto_a_forca_volta_e_conta_quanto_tempo_ficou_fora(painel, agente_rust):
    central = painel.central
    await aguardar(lambda: central.maquinas and unica(painel).conectada, 15)
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    eventos = lambda: central.banco.eventos(sessao["id"])   # noqa: E731
    await aguardar(lambda: any(e["tipo"] == "monitoramento_iniciado" for e in eventos()), 15)
    await asyncio.sleep(1.5)                              # pelo menos um pulso em disco
    agente_rust.matar()
    await aguardar(lambda: any(e["tipo"] == "desconectada" for e in eventos()), 10)
    await asyncio.sleep(2)
    agente_rust.ligar()
    await aguardar(lambda: any(e["tipo"] == "agente_retomado" for e in eventos()), 15)
    retomado = next(e for e in eventos() if e["tipo"] == "agente_retomado")
    assert retomado["gravidade"] == "alerta" and retomado["detalhes"]["motivo"] == "encerrado"
    assert 2 <= retomado["detalhes"]["segundos"] <= 15


async def test_prazo_maximo_encerra_sozinho_mesmo_sem_painel(painel, agente_rust, tmp_path):
    central = painel.central
    await aguardar(lambda: central.maquinas and unica(painel).conectada, 15)
    await central.iniciar_sessao("Prova", "", "", 60, None)
    bilhete = tmp_path / "dados" / "sessao.json"
    await aguardar(bilhete.exists, 10)
    # Painel some (professor fechou o computador) e o prazo da sessão vence.
    agente_rust.matar()
    dados = json.loads(bilhete.read_text(encoding="utf-8"))
    dados["sessao"]["limite"] = dados["sessao"]["inicio"] + 1
    bilhete.write_text(json.dumps(dados), encoding="utf-8")
    agente_rust.ambiente["ATALAIA_DADOS"] = str(tmp_path / "dados")
    await painel.parar()
    agente_rust.ligar()
    await aguardar(lambda: not bilhete.exists(), 10)      # o bilhete vencido é descartado na partida
    painel.central.banco = type("B", (), {"fechar": lambda self: None})()   # o fixture para de novo


def test_codigo_de_pareamento_invalido_e_recusado(painel, tmp_path):
    agente = AgenteRust(painel, tmp_path)
    resposta = agente.configurar("ATL1-isto-nao-e-um-codigo")
    assert resposta.returncode != 0 and "inválido" in resposta.stderr


async def test_painel_com_outro_certificado_e_recusado(painel, tmp_path):
    """Código com a impressão digital errada: o agente não entrega nada a esse painel."""
    from atalaia.comum import pareamento
    falso = pareamento.montar_codigo(painel.central.token, "ab" * 32, painel.porta_agentes)
    agente = AgenteRust(painel, tmp_path)
    assert agente.configurar(falso).returncode == 0
    agente.ligar()
    try:
        await asyncio.sleep(4)
        assert not painel.central.maquinas
    finally:
        agente.matar()
