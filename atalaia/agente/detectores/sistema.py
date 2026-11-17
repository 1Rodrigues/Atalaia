"""Detectores do ambiente: USB, máquina virtual, troca de usuário, relógio
e integridade do próprio agente (requisitos desejáveis 3.3 d e parte do 2.3 c).

Analogia: a ronda pelo entorno. Não olha o que o estudante faz, e sim se
o "terreno" mudou: plugaram algo, entrou outra pessoa na máquina,
mexeram no relógio, sumiu alguma peça do agente.
"""

from __future__ import annotations

import os
import subprocess
import sys
import time
from pathlib import Path

import psutil

from ...comum.caminhos import WINDOWS
from .base import Detector, Ocorrencia, alerta, aviso, info

MARCAS_VM = ("virtualbox", "vmware", "kvm", "qemu", "hyper-v", "virtual machine",
             "xen", "parallels", "bochs", "bhyve")


# --- Dispositivos USB e armazenamento removível -------------------------------

def dispositivos_usb() -> dict[str, str]:
    """{identificador: nome} dos dispositivos USB presentes."""
    saida: dict[str, str] = {}
    if sys.platform.startswith("linux"):
        raiz = Path("/sys/bus/usb/devices")
        if raiz.is_dir():
            for item in raiz.iterdir():
                produto = item / "product"
                if not produto.exists():
                    continue                         # interface interna, não é um aparelho
                try:
                    nome = produto.read_text().strip()
                    fabricante = (item / "manufacturer").read_text().strip() \
                        if (item / "manufacturer").exists() else ""
                    serie = (item / "serial").read_text().strip() if (item / "serial").exists() else item.name
                except OSError:
                    continue
                if "host controller" in nome.lower() or "root hub" in nome.lower():
                    continue
                saida[f"{item.name}:{serie}"] = f"{fabricante} {nome}".strip()
    elif WINDOWS:
        try:
            texto = subprocess.run(
                ["powershell", "-NoProfile", "-NonInteractive", "-Command",
                 "Get-PnpDevice -PresentOnly | Where-Object { $_.InstanceId -like 'USB*' } | "
                 "ForEach-Object { $_.InstanceId + '|' + $_.FriendlyName }"],
                capture_output=True, text=True, timeout=10,
                creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0)).stdout
            for linha in texto.splitlines():
                if "|" in linha:
                    identificador, nome = linha.split("|", 1)
                    saida[identificador.strip()] = nome.strip() or "dispositivo USB"
        except (OSError, subprocess.SubprocessError):
            pass
    return saida


def volumes_removiveis() -> dict[str, str]:
    """{ponto de montagem: descrição} de pendrives, HDs externos e afins."""
    saida = {}
    try:
        particoes = psutil.disk_partitions(all=False)
    except (psutil.Error, OSError):
        return saida
    for particao in particoes:
        ponto = particao.mountpoint
        if WINDOWS:
            removivel = "removable" in particao.opts or "cdrom" in particao.opts
        else:
            removivel = ponto.startswith(("/media/", "/run/media/"))
        if removivel:
            saida[ponto] = f"{particao.device} ({particao.fstype or 'sem formato'})"
    return saida


class DetectorDispositivos(Detector):
    nome = "dispositivos"
    intervalo = 3.0

    def __init__(self):
        super().__init__()
        self.usb: dict[str, str] = {}
        self.volumes: dict[str, str] = {}

    def iniciar(self, politica):
        super().iniciar(politica)
        self.usb, self.volumes = dispositivos_usb(), volumes_removiveis()
        return [aviso("armazenamento", f"Armazenamento removível já conectado no início: {ponto} — {descricao}",
                      ponto=ponto, momento="inicio") for ponto, descricao in self.volumes.items()]

    def verificar(self) -> list[Ocorrencia]:
        ocorrencias = []
        volumes = volumes_removiveis()
        for ponto, descricao in volumes.items():
            if ponto not in self.volumes:
                ocorrencias.append(alerta("armazenamento",
                                          f"Armazenamento removível conectado: {ponto} — {descricao}",
                                          ponto=ponto, momento="durante"))
        for ponto in self.volumes.keys() - volumes.keys():
            ocorrencias.append(info("armazenamento_removido", f"Armazenamento removível retirado: {ponto}"))
        self.volumes = volumes

        usb = dispositivos_usb()
        for identificador, nome in usb.items():
            if identificador not in self.usb:
                ocorrencias.append(aviso("usb", f"Dispositivo USB conectado: {nome}", dispositivo=nome))
        for identificador in self.usb.keys() - usb.keys():
            ocorrencias.append(info("usb_removido", f"Dispositivo USB retirado: {self.usb[identificador]}"))
        self.usb = usb
        return ocorrencias


# --- Máquina virtual, usuários, relógio e peças do agente -----------------------

def dentro_de_vm() -> str | None:
    """Nome do hipervisor se ESTA máquina for virtual; None se for física."""
    textos = []
    if sys.platform.startswith("linux"):
        for arquivo in ("product_name", "sys_vendor", "board_vendor", "bios_vendor"):
            try:
                textos.append(Path("/sys/class/dmi/id", arquivo).read_text().strip())
            except OSError:
                pass
    elif WINDOWS:
        try:
            import winreg
            with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\BIOS") as chave:
                for campo in ("SystemProductName", "SystemManufacturer", "BIOSVendor"):
                    try:
                        textos.append(str(winreg.QueryValueEx(chave, campo)[0]))
                    except OSError:
                        pass
        except (ImportError, OSError):
            pass
    junto = " ".join(textos).lower()
    for marca in MARCAS_VM:
        if marca in junto:
            return marca
    return None


def usuarios_conectados() -> dict[tuple[str, str], str]:
    """{(usuário, terminal): origem} das sessões abertas na máquina."""
    saida = {}
    try:
        for usuario in psutil.users():
            saida[(usuario.name.split("\\")[-1], usuario.terminal or "")] = usuario.host or ""
    except (psutil.Error, OSError):
        pass
    return saida


class DetectorSistema(Detector):
    nome = "sistema"
    intervalo = 3.0

    def __init__(self, arquivos_vigiados: list[str] | None = None):
        super().__init__()
        self.arquivos = [Path(a) for a in (arquivos_vigiados or [])]
        self.usuarios: dict = {}
        self.diferenca_relogio = 0.0
        self.ausentes: set[Path] = set()

    def iniciar(self, politica):
        super().iniciar(politica)
        self.usuarios = usuarios_conectados()
        self.diferenca_relogio = time.time() - time.monotonic()
        self.ausentes = set()
        ocorrencias = []
        hipervisor = dentro_de_vm()
        if hipervisor:
            ocorrencias.append(aviso("maquina_virtual",
                                     f"Esta máquina é virtual ({hipervisor}): o estudante pode estar "
                                     "usando o computador hospedeiro por fora", hipervisor=hipervisor))
        for (usuario, terminal), origem in self.usuarios.items():
            if _remota(origem):
                ocorrencias.append(alerta("sessao_remota",
                                          f"Sessão remota já aberta no início: {usuario} a partir de {origem}",
                                          usuario=usuario, origem=origem))
        return ocorrencias

    def verificar(self) -> list[Ocorrencia]:
        ocorrencias = []

        # 1) Quem está na máquina.
        atuais = usuarios_conectados()
        for chave, origem in atuais.items():
            if chave in self.usuarios:
                continue
            usuario, terminal = chave
            if _remota(origem):
                ocorrencias.append(alerta("sessao_remota",
                                          f"Sessão remota aberta: {usuario} a partir de {origem}",
                                          usuario=usuario, origem=origem))
            elif usuario not in {u for u, _ in self.usuarios}:
                ocorrencias.append(alerta("troca_usuario",
                                          f"Outro usuário entrou na máquina: {usuario}",
                                          usuario=usuario, terminal=terminal))
            else:
                ocorrencias.append(info("novo_terminal", f"Novo terminal aberto por {usuario} ({terminal})"))
        for usuario, terminal in self.usuarios.keys() - atuais.keys():
            if usuario not in {u for u, _ in atuais}:
                ocorrencias.append(aviso("usuario_saiu", f"Usuário saiu da máquina: {usuario}", usuario=usuario))
        self.usuarios = atuais

        # 2) Relógio: a hora "de parede" andou diferente do cronômetro interno?
        diferenca = time.time() - time.monotonic()
        salto = diferenca - self.diferenca_relogio
        if abs(salto) > 30:
            ocorrencias.append(aviso("relogio_alterado",
                                     f"Relógio do sistema alterado em {salto:+.0f} s", salto=round(salto)))
            self.diferenca_relogio = diferenca

        # 3) Peças do agente (executável, serviço): sumiu alguma?
        for arquivo in self.arquivos:
            existe = arquivo.exists()
            if not existe and arquivo not in self.ausentes:
                self.ausentes.add(arquivo)
                ocorrencias.append(alerta("agente_adulterado",
                                          f"Arquivo do agente removido: {arquivo} (tentativa de desinstalar?)",
                                          arquivo=str(arquivo)))
            elif existe:
                self.ausentes.discard(arquivo)
        return ocorrencias


def _remota(origem: str) -> bool:
    """A sessão veio de outro computador (SSH, área de trabalho remota)?"""
    origem = (origem or "").strip().lower()
    return bool(origem) and origem not in ("localhost", "127.0.0.1", "::1", "0.0.0.0") \
        and not origem.startswith(":")               # ":0" = monitor local no Linux


def arquivos_do_agente(servico: bool) -> list[str]:
    """Peças cuja remoção indica tentativa de desinstalar (só quando instalado como serviço)."""
    if not servico or not getattr(sys, "frozen", False):
        return []
    arquivos = [os.path.realpath(sys.executable)]
    if sys.platform.startswith("linux"):
        arquivos += ["/etc/systemd/system/atalaia-agente.service",
                     "/etc/systemd/system/atalaia-vigia.service"]
    return arquivos
