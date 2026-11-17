"""Peças compartilhadas pelos testes: pastas temporárias e um painel de verdade
rodando em portas livres (nada de simulação: é o mesmo código do executável)."""

import asyncio
import socket

import pytest
import pytest_asyncio

from atalaia.agente import local
from atalaia.agente.detectores.base import Detector, alerta
from atalaia.agente.nucleo import Nucleo
from atalaia.painel.servidor import Painel


def porta_livre(tipo=socket.SOCK_STREAM) -> int:
    with socket.socket(socket.AF_INET, tipo) as soquete:
        soquete.bind(("127.0.0.1", 0))
        return soquete.getsockname()[1]


@pytest.fixture
def pasta_agente(tmp_path, monkeypatch):
    pasta = tmp_path / "agente"
    monkeypatch.setenv("ATALAIA_DADOS", str(pasta))
    return pasta


@pytest_asyncio.fixture
async def painel(tmp_path):
    painel = Painel(tmp_path / "painel", porta_interface=porta_livre(), porta_agentes=porta_livre(),
                    porta_farol=porta_livre(socket.SOCK_DGRAM), escuta_agentes="127.0.0.1")
    await painel.iniciar()
    yield painel
    await painel.parar()


class DetectorDeTeste(Detector):
    """Detector controlado pelo teste: devolve o que estiver na lista ``proximas``."""
    nome = "teste"
    intervalo = 0.1

    def __init__(self):
        super().__init__()
        self.proximas, self.iniciado, self.parado = [], 0, 0

    def iniciar(self, politica):
        self.iniciado += 1
        return super().iniciar(politica)

    def verificar(self):
        saida, self.proximas = self.proximas, []
        return saida

    def parar(self):
        self.parado += 1


@pytest_asyncio.fixture
async def agente(painel, pasta_agente):
    """Um núcleo de agente real, pareado com o painel do teste."""
    config = local.configurar(painel.central.codigo_pareamento(), painel="127.0.0.1")
    detector = DetectorDeTeste()
    nucleo = Nucleo(config, detectores=[detector], porta_auxiliar=None, com_vigia=False)
    nucleo.detector = detector
    tarefa = asyncio.ensure_future(nucleo.rodar())
    yield nucleo
    nucleo.parar()
    await asyncio.wait_for(tarefa, 10)


async def aguardar(condicao, segundos=8.0, passo=0.05):
    """Espera até a condição valer (ou falha o teste se o tempo acabar)."""
    limite = asyncio.get_running_loop().time() + segundos
    while asyncio.get_running_loop().time() < limite:
        if condicao():
            return
        await asyncio.sleep(passo)
    raise AssertionError("condição não atingida a tempo")


ALERTA_EXEMPLO = alerta("processo_bloqueado", "Abriu assistente de IA: ollama", programa="ollama")
