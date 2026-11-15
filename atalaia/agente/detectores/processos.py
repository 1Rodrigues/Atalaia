"""Detector de programas não autorizados (requisito obrigatório 3.2 a).

Analogia: o fiscal que confere quem está na sala. A cada ronda ele passa
por todos os processos da máquina e compara com a lista do professor.
Quem está na lista vira ocorrência — uma por programa, e não uma por
processo (um navegador abre dezenas de processos; o professor só precisa
saber que "abriu o Chrome").

Privacidade: só saem da máquina os dados dos programas que estão na
lista. Os demais são conferidos e esquecidos ali mesmo.
"""

from __future__ import annotations

import os

import psutil

from ...comum.listas import ROTULO_CATEGORIA, classificar_processo, normalizar_nome
from .base import Detector, Ocorrencia, alerta, info

CAMPOS = ["pid", "name", "exe", "cmdline", "username", "create_time"]


class DetectorProcessos(Detector):
    nome = "processos"
    intervalo = 1.5

    def __init__(self):
        super().__init__()
        self.avaliados: dict[tuple, tuple | None] = {}   # (pid, nascimento) → veredito
        self.ativos: dict[str, set] = {}                 # programa → processos vivos dele
        self.mortos: set[str] = set()                    # programas que o agente encerrou
        self.primeira_ronda = True
        self.total = 0

    def iniciar(self, politica):
        super().iniciar(politica)
        self.avaliados.clear()
        self.ativos.clear()
        self.mortos.clear()
        self.primeira_ronda = True
        return self.verificar()

    def atualizar(self, politica):
        super().atualizar(politica)
        self.avaliados.clear()               # regras novas: reavalia todo mundo
        self.ativos.clear()

    def verificar(self) -> list[Ocorrencia]:
        ocorrencias: list[Ocorrencia] = []
        vivos = set()
        eu = os.getpid()
        encerrar = bool(self.politica.get("encerrar_processos"))
        for processo in psutil.process_iter(CAMPOS):
            dados = processo.info
            chave = (dados["pid"], dados["create_time"])     # pid + hora de nascimento = único
            vivos.add(chave)
            if chave not in self.avaliados:
                self.avaliados[chave] = self._avaliar(dados, eu)
            veredito = self.avaliados[chave]
            if veredito is None:
                continue                                      # fora da lista: segue a ronda
            categoria, padrao, programa, usuario = veredito
            grupo = self.ativos.setdefault(programa, set())
            novo = not grupo                                  # primeiro processo deste programa
            grupo.add(chave)
            encerrado = False
            if encerrar:
                encerrado = self._encerrar(processo)
                if encerrado:
                    self.mortos.add(programa)
            if novo:
                rotulo = ROTULO_CATEGORIA.get(categoria, "programa não autorizado")
                frase = (f"Já estava aberto no início: {programa} ({rotulo})" if self.primeira_ronda
                         else f"Abriu {rotulo}: {programa}")
                if encerrado:
                    frase += " — encerrado pelo agente"
                ocorrencias.append(alerta(
                    "processo_bloqueado", frase, programa=programa, categoria=categoria,
                    regra=padrao, usuario=usuario, caminho=dados.get("exe") or "",
                    encerrado=encerrado))

        # Quem sumiu desde a última ronda.
        for chave in [c for c in self.avaliados if c not in vivos]:
            del self.avaliados[chave]
        for programa in list(self.ativos):
            self.ativos[programa] &= vivos
            if not self.ativos[programa]:
                del self.ativos[programa]
                if programa in self.mortos:
                    self.mortos.discard(programa)             # já avisamos que foi encerrado
                else:
                    ocorrencias.append(info("processo_fechado", f"Fechou {programa}",
                                            programa=programa))
        self.total = len(vivos)
        self.primeira_ronda = False
        return ocorrencias

    def _avaliar(self, dados: dict, eu: int):
        nome = dados.get("name") or ""
        if dados["pid"] == eu or "atalaia" in nome.lower():
            return None                                       # o próprio agente não conta
        achado = classificar_processo(nome, dados.get("exe"), dados.get("cmdline"),
                                      self.politica.get("processos", {}))
        if achado is None:
            return None
        categoria, padrao = achado
        # Nome mostrado ao professor: o da regra quando ela é exata, senão o do processo.
        programa = padrao if ("*" not in padrao and not padrao.startswith("cmd:")) else normalizar_nome(nome)
        usuario = (dados.get("username") or "").split("\\")[-1]
        return categoria, padrao, programa, usuario

    @staticmethod
    def _encerrar(processo: psutil.Process) -> bool:
        """Bloqueio ativo: encerra o processo e seus filhos."""
        try:
            for filho in processo.children(recursive=True):
                try:
                    filho.kill()
                except psutil.Error:
                    pass
            processo.kill()
            return True
        except psutil.Error:
            return False

    def listar(self) -> list[dict]:
        """Lista sob demanda: só nomes de programas de usuários comuns, com contagem."""
        contagem: dict[str, int] = {}
        for processo in psutil.process_iter(["name", "username"]):
            usuario = (processo.info.get("username") or "").split("\\")[-1].lower()
            if usuario in ("root", "system", "local service", "network service", "") \
                    or usuario.startswith(("_", "systemd-")):
                continue
            nome = normalizar_nome(processo.info.get("name") or "")
            if nome:
                contagem[nome] = contagem.get(nome, 0) + 1
        return [{"nome": nome, "n": n} for nome, n in sorted(contagem.items())]
