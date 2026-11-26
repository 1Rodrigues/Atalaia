"""Detector de rede (requisito obrigatório 3.2 b e parte do 2.3 d).

Analogia: o porteiro do prédio. Ele faz três conferências:

1. o prédio ainda está ligado à rua? (cabo de rede / Wi-Fi);
2. abriram alguma porta nova? (interface de rede nova: celular
   compartilhando internet por USB, VPN, hotspot);
3. quem saiu para a rua, e para onde? — juntando os nomes vistos pelo
   farejador com a tabela de conexões do sistema, que diz qual programa
   é dono de cada conexão.

As três camadas se cobrem: se o navegador esconder a pergunta DNS (DNS
cifrado), o nome ainda aparece no SNI; se esconder os dois, a conexão
direta com um endereço público aparece na tabela de conexões.
"""

from __future__ import annotations

import socket
import time

import psutil

from ...comum.listas import ROTULO_DOMINIO, classificar_dominio, dominio_em, ip_publico
from .base import Detector, Ocorrencia, alerta, aviso, info
from .farejador import Farejador

ESPERA_ATRIBUICAO = 1.0     # segundos que um nome aguarda até a conexão aparecer na tabela
SILENCIO = 120.0            # não repete a mesma ocorrência antes disso
SEGUNDO_NIVEL = {"com", "net", "org", "gov", "edu", "co", "ac"}
ROTULO_VIA = {"dns": "consulta DNS", "sni": "conexão HTTPS", "http": "pedido HTTP"}


def dominio_base(dominio: str) -> str:
    """"api.x.exemplo.com.br" → "exemplo.com.br" (agrupa subdomínios do mesmo site)."""
    partes = dominio.split(".")
    if len(partes) >= 3 and len(partes[-1]) == 2 and partes[-2] in SEGUNDO_NIVEL:
        return ".".join(partes[-3:])
    return ".".join(partes[-2:])


def interfaces_ativas() -> dict[str, list[str]]:
    """Placas de rede ligadas e com endereço (fora a interna "lo")."""
    estados = psutil.net_if_stats()
    saida = {}
    for nome, enderecos in psutil.net_if_addrs().items():
        estado = estados.get(nome)
        if estado is None or not estado.isup:
            continue
        ips = [e.address for e in enderecos
               if e.family == socket.AF_INET and not e.address.startswith(("127.", "169.254."))]
        if ips:
            saida[nome] = ips
    return saida


class DetectorRede(Detector):
    nome = "rede"
    intervalo = 1.5

    def __init__(self):
        super().__init__()
        self.farejador = Farejador()
        self.interfaces: dict[str, list[str]] = {}
        self.rede_ativa = True
        self.caiu_em = 0.0
        self.recentes: dict[tuple, float] = {}      # ocorrência → quando foi emitida
        self.espera: list[tuple[float, str, str]] = []   # (quando, via, domínio)

    def iniciar(self, politica):
        super().iniciar(politica)
        self.interfaces = interfaces_ativas()
        self.rede_ativa = bool(self.interfaces)
        self.recentes.clear()
        self.espera.clear()
        self.farejador.iniciar()
        if self.farejador.modo == "indisponivel":
            return [info("farejador", "Leitura de nomes de sites indisponível nesta máquina "
                                      f"({self.farejador.erro}); usando só a tabela de conexões")]
        return []

    def parar(self):
        self.farejador.parar()

    # ------------------------------------------------------------------ ronda
    def verificar(self) -> list[Ocorrencia]:
        ocorrencias: list[Ocorrencia] = []
        agora = time.monotonic()
        self._conferir_interfaces(ocorrencias, agora)
        if self.politica.get("internet") == "ignorar" and not any(
                self.politica.get("dominios", {}).values()):
            self.farejador.colher()
            return ocorrencias

        conexoes = self._conexoes_publicas()
        mapa = self.farejador.ip_dominio
        programas_por_dominio: dict[str, set[str]] = {}
        for ip, _, programa in conexoes:
            dominio = mapa.get(ip)
            if dominio:
                programas_por_dominio.setdefault(dominio, set()).add(programa)

        # Nomes vistos pelo farejador aguardam um instante para ganhar "dono".
        for via, dominio in self.farejador.colher():
            self.espera.append((agora, via, dominio))
        maduros = [item for item in self.espera if agora - item[0] >= ESPERA_ATRIBUICAO]
        self.espera = [item for item in self.espera if agora - item[0] < ESPERA_ATRIBUICAO]
        for _, via, dominio in maduros:
            self._avaliar_dominio(ocorrencias, agora, dominio, via,
                                  programas_por_dominio.get(dominio, set()))

        # Conexões com a internet sem nome conhecido (DNS cifrado, IP digitado à mão...).
        for ip, porta, programa in conexoes:
            dominio = mapa.get(ip)
            if dominio:
                self._avaliar_dominio(ocorrencias, agora, dominio, "conexão", {programa})
            else:
                self._avaliar_ip(ocorrencias, agora, ip, porta, programa)

        if len(self.recentes) > 3000:                     # faxina da memória de repetição
            self.recentes = {k: v for k, v in self.recentes.items() if agora - v < SILENCIO}
        return ocorrencias

    def _conferir_interfaces(self, ocorrencias, agora):
        atuais = interfaces_ativas()
        ativa = bool(atuais)
        if ativa != self.rede_ativa:
            self.rede_ativa = ativa
            if not ativa:
                self.caiu_em = agora
                ocorrencias.append(alerta("rede_caiu",
                                          "Rede da máquina desconectada (cabo removido, Wi-Fi ou placa desligados)"))
            else:
                ocorrencias.append(info("rede_voltou",
                                        f"Rede da máquina reconectada após {agora - self.caiu_em:.0f} s"))
        for nome, ips in atuais.items():
            if nome not in self.interfaces:
                ocorrencias.append(aviso(
                    "interface_nova",
                    f"Nova interface de rede ativa: {nome} ({', '.join(ips)}) — "
                    "possível celular compartilhando internet, hotspot ou VPN",
                    interface=nome, enderecos=ips))
        if ativa:
            self.interfaces = atuais

    def _conexoes_publicas(self) -> list[tuple[str, int, str]]:
        """(endereço, porta, programa) de cada conexão para fora da rede local."""
        try:
            conexoes = psutil.net_connections(kind="inet")
        except (psutil.Error, OSError):
            return []
        nomes: dict[int, str] = {}
        saida = []
        for conexao in conexoes:
            if not conexao.raddr or not ip_publico(conexao.raddr.ip):
                continue
            pid = conexao.pid or 0
            if pid not in nomes:
                try:
                    nomes[pid] = psutil.Process(pid).name() if pid else "?"
                except psutil.Error:
                    nomes[pid] = "?"
            if "atalaia" in nomes[pid].lower():
                continue
            saida.append((conexao.raddr.ip, conexao.raddr.port, nomes[pid]))
        return saida

    def _silenciado(self, chave: tuple, agora: float) -> bool:
        ultimo = self.recentes.get(chave)
        if ultimo is not None and agora - ultimo < SILENCIO:
            return True
        self.recentes[chave] = agora
        return False

    def _avaliar_dominio(self, ocorrencias, agora, dominio, via, programas: set[str]):
        veredito, categoria = classificar_dominio(dominio, self.politica)
        if veredito == "liberado":
            return
        programas = {p for p in programas if p != "?"}
        por = f" pelo programa {', '.join(sorted(programas))}" if programas else ""
        origem = ROTULO_VIA.get(via, via)
        if veredito == "bloqueado":
            entrada = dominio_em(dominio, self.politica["dominios"][categoria]) or dominio
            if self._silenciado(("bloqueado", entrada), agora):
                return
            ocorrencias.append(alerta(
                "dominio_bloqueado",
                f"Tentou acessar {ROTULO_DOMINIO.get(categoria, 'site não autorizado')}: {dominio}{por}",
                dominio=dominio, categoria=categoria, via=origem, programas=sorted(programas)))
            return
        regra = self.politica.get("internet", "avisar")
        if regra == "ignorar" or self._silenciado(("internet", dominio_base(dominio)), agora):
            return
        fabrica = alerta if regra in ("alertar", "permitidos") else aviso
        ocorrencias.append(fabrica("acesso_internet", f"Acesso à internet: {dominio}{por}",
                                   dominio=dominio, via=origem, programas=sorted(programas)))

    def _avaliar_ip(self, ocorrencias, agora, ip, porta, programa):
        regra = self.politica.get("internet", "avisar")
        if regra == "ignorar" or self._silenciado(("ip", ip), agora):
            return
        fabrica = alerta if regra in ("alertar", "permitidos") else aviso
        ocorrencias.append(fabrica(
            "conexao_direta",
            f"Conexão com a internet sem nome de site: {ip}:{porta}"
            + (f" pelo programa {programa}" if programa != "?" else ""),
            ip=ip, porta=porta, programas=[programa]))
