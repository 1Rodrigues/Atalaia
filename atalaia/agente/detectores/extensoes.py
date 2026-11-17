"""Detector de extensões e plugins de IA em editores (requisito desejável 3.3 a).

Analogia: conferir a mochila na entrada. VS Code (e derivados como
Cursor e VSCodium) e as IDEs da JetBrains guardam cada extensão numa
pasta com o nome dela. O detector lê só os NOMES dessas pastas, nas
contas de quem está usando a máquina, e compara com a lista de
assistentes de IA.

Duas leituras diferentes para o professor:
- extensão que já estava instalada no início → aviso (pode estar desligada);
- extensão instalada DURANTE a avaliação → alerta.
O uso de verdade (plugin ativo falando com o servidor dele) é pego pelo
detector de rede e pelo de processos.
"""

from __future__ import annotations

import json
import os
import re
from pathlib import Path

import psutil

from ...comum.caminhos import WINDOWS
from ...comum.listas import classificar_extensao
from .base import Detector, Ocorrencia, alerta, aviso, info

# Pastas de extensões, relativas à pasta pessoal do usuário → nome do editor.
PASTAS_VSCODE = {
    ".vscode/extensions": "VS Code",
    ".vscode-insiders/extensions": "VS Code Insiders",
    ".vscode-oss/extensions": "VSCodium",
    ".vscode-server/extensions": "VS Code (remoto)",
    ".cursor/extensions": "Cursor",
    ".windsurf/extensions": "Windsurf",
    ".trae/extensions": "Trae",
    ".antigravity/extensions": "Antigravity",
}
RAIZES_JETBRAINS = (["AppData/Roaming/JetBrains", "AppData/Local/JetBrains"] if WINDOWS
                    else [".local/share/JetBrains", ".config/JetBrains"])
VERSAO = re.compile(r"-\d+(\.\d+)+.*$")            # "github.copilot-1.250.0" → corta "-1.250.0"


def pastas_pessoais() -> dict[str, Path]:
    """Pastas pessoais de quem está usando a máquina agora (usuário → pasta).

    Laboratórios acumulam perfis antigos de outras turmas; olhar todos
    geraria alarme falso. Vale quem está logado ou é dono de algum processo.
    """
    raiz = Path(os.environ.get("SystemDrive", "C:") + "/Users") if WINDOWS else Path("/home")
    usuarios = {u.name.split("\\")[-1] for u in psutil.users()}
    for processo in psutil.process_iter(["username"]):
        nome = (processo.info.get("username") or "").split("\\")[-1]
        if nome:
            usuarios.add(nome)
    saida = {u: raiz / u for u in usuarios if (raiz / u).is_dir()}
    if not saida:                                   # modo desenvolvimento: o próprio usuário
        saida[Path.home().name or "usuario"] = Path.home()
    return saida


def extensoes_instaladas(pasta_pessoal: Path) -> set[tuple[str, str]]:
    """Conjunto de (editor, identificador) encontrados na pasta pessoal."""
    achadas = set()
    for relativa, editor in PASTAS_VSCODE.items():
        pasta = pasta_pessoal / relativa
        if not pasta.is_dir():
            continue
        try:                                        # extensões desinstaladas ficam na ".obsolete"
            obsoletas = set(json.loads((pasta / ".obsolete").read_text(encoding="utf-8")))
        except (OSError, ValueError):
            obsoletas = set()
        try:
            for item in pasta.iterdir():
                if item.is_dir() and item.name not in obsoletas:
                    achadas.add((editor, VERSAO.sub("", item.name.lower())))
        except OSError:
            pass
    for relativa in RAIZES_JETBRAINS:
        raiz = pasta_pessoal / relativa
        if not raiz.is_dir():
            continue
        try:
            for produto in raiz.iterdir():
                # Linux: <produto>/<plugin>;  Windows: <produto>/plugins/<plugin>
                for pasta in (produto, produto / "plugins"):
                    if pasta.is_dir():
                        for item in pasta.iterdir():
                            if item.is_dir():
                                achadas.add((f"JetBrains {produto.name}", item.name.lower()))
        except OSError:
            pass
    return achadas


class DetectorExtensoes(Detector):
    nome = "extensoes"
    intervalo = 6.0

    def __init__(self):
        super().__init__()
        self.conhecidas: set[tuple[str, str, str]] = set()     # (usuário, editor, id)

    def _varrer(self) -> dict[tuple[str, str, str], str]:
        """{(usuário, editor, id): nome legível} só das extensões de IA."""
        regras = self.politica.get("extensoes", {})
        saida = {}
        for usuario, pasta in pastas_pessoais().items():
            for editor, identificador in extensoes_instaladas(pasta):
                rotulo = classificar_extensao(identificador, regras)
                if rotulo:
                    saida[(usuario, editor, identificador)] = rotulo
        return saida

    def iniciar(self, politica) -> list[Ocorrencia]:
        super().iniciar(politica)
        achadas = self._varrer()
        self.conhecidas = set(achadas)
        return [aviso("extensao_ia",
                      f"Extensão de IA já instalada no {editor}: {rotulo} (usuário {usuario})",
                      extensao=identificador, editor=editor, usuario=usuario, momento="inicio")
                for (usuario, editor, identificador), rotulo in sorted(achadas.items())]

    def verificar(self) -> list[Ocorrencia]:
        achadas = self._varrer()
        ocorrencias = []
        for chave, rotulo in achadas.items():
            if chave not in self.conhecidas:
                usuario, editor, identificador = chave
                ocorrencias.append(alerta(
                    "extensao_ia",
                    f"Extensão de IA instalada durante a avaliação no {editor}: {rotulo} (usuário {usuario})",
                    extensao=identificador, editor=editor, usuario=usuario, momento="durante"))
        for usuario, editor, identificador in self.conhecidas - set(achadas):
            ocorrencias.append(info("extensao_removida",
                                    f"Extensão de IA removida do {editor}: {identificador}",
                                    extensao=identificador, editor=editor, usuario=usuario))
        self.conhecidas = set(achadas)
        return ocorrencias
