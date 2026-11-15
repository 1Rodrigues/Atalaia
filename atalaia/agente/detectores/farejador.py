"""Farejador de nomes de sites (parte do requisito obrigatório 3.2 b).

Analogia: o carteiro que lê só o envelope. De cada pacote de rede que sai
da máquina ele olha apenas o DESTINATÁRIO — o nome do site — e nunca
abre a carta. Esse nome aparece em três envelopes:

1. a pergunta DNS ("qual o endereço de chatgpt.com?");
2. o campo SNI do início de uma conexão HTTPS (o nome vai em claro,
   mesmo com o resto cifrado);
3. o cabeçalho Host de um pedido HTTP comum.

Privacidade: nada de URL, conteúdo de página, senha ou mensagem. Só o
nome do domínio — e só enquanto a avaliação estiver em andamento.

No Linux a leitura usa um soquete AF_PACKET; no Windows, um soquete bruto
com SIO_RCVALL. Se nenhum dos dois abrir, cai para a leitura periódica do
cache DNS do Windows.
"""

from __future__ import annotations

import collections
import ipaddress
import select
import socket
import struct
import subprocess
import sys
import threading
import time

METODOS_HTTP = (b"GET ", b"POST ", b"HEAD ", b"PUT ", b"CONNECT ", b"OPTIONS ", b"DELETE ", b"PATCH ")
TIPOS_DNS = (1, 28, 65)          # A, AAAA, HTTPS


# ----------------------------------------------------------------------------
# Leitura de envelopes (funções puras: recebem bytes, devolvem o que acharam)
# ----------------------------------------------------------------------------

def _nome_dns(dados: bytes, pos: int, saltos: int = 0) -> tuple[str, int]:
    """Lê um nome DNS a partir de ``pos``. Devolve (nome, posição seguinte).

    Nomes DNS vêm em pedaços com o tamanho na frente ("3www6google3com0")
    e podem "apontar" para um trecho anterior da mensagem para economizar
    espaço (compressão) — por isso o limite de saltos.
    """
    partes = []
    fim = None
    while True:
        if pos >= len(dados):
            raise ValueError("nome cortado")
        tamanho = dados[pos]
        if tamanho == 0:
            pos += 1
            break
        if tamanho & 0xC0 == 0xC0:                       # ponteiro de compressão
            if saltos > 8 or pos + 1 >= len(dados):
                raise ValueError("compressão inválida")
            if fim is None:
                fim = pos + 2
            pos = ((tamanho & 0x3F) << 8) | dados[pos + 1]
            saltos += 1
            continue
        pos += 1
        partes.append(dados[pos:pos + tamanho].decode("ascii", "replace"))
        pos += tamanho
    return ".".join(partes).lower(), (fim if fim is not None else pos)


def ler_dns(dados: bytes) -> tuple[str, str, list[str]] | None:
    """Mensagem DNS → ("dns" | "dns_resposta", nome perguntado, endereços)."""
    try:
        if len(dados) < 17:
            return None
        _, sinais, perguntas, respostas = struct.unpack("!HHHH", dados[:8])
        if perguntas < 1:
            return None
        nome, pos = _nome_dns(dados, 12)
        tipo = struct.unpack("!H", dados[pos:pos + 2])[0]
        pos += 4
        if not nome or tipo not in TIPOS_DNS:
            return None
        if not sinais & 0x8000:                           # bit QR = 0 → é pergunta
            return "dns", nome, []
        enderecos = []
        for _ in range(min(respostas, 30)):
            _, pos = _nome_dns(dados, pos)
            tipo_r, _, _, tamanho = struct.unpack("!HHIH", dados[pos:pos + 10])
            pos += 10
            if tipo_r == 1 and tamanho == 4:
                enderecos.append(socket.inet_ntoa(dados[pos:pos + 4]))
            elif tipo_r == 28 and tamanho == 16:
                enderecos.append(str(ipaddress.IPv6Address(dados[pos:pos + 16])))
            pos += tamanho
        return "dns_resposta", nome, enderecos
    except (ValueError, struct.error, IndexError):
        return None


def ler_sni(dados: bytes) -> tuple[str | None, bool]:
    """Início de conexão TLS → (nome do site, faltam_bytes).

    O ClientHello é a primeira mensagem de qualquer HTTPS. Os navegadores
    atuais mandam um ClientHello grande, que pode vir em dois pacotes;
    ``faltam_bytes`` avisa que é preciso juntar o próximo antes de desistir.
    """
    if len(dados) < 6 or dados[0] != 0x16 or dados[1] != 0x03 or dados[5] != 0x01:
        return None, False
    total = 5 + struct.unpack("!H", dados[3:5])[0]
    incompleto = len(dados) < total
    try:
        pos = 5 + 4 + 2 + 32                              # registro + handshake + versão + aleatório
        pos += 1 + dados[pos]                             # id de sessão
        pos += 2 + struct.unpack("!H", dados[pos:pos + 2])[0]   # cifras
        pos += 1 + dados[pos]                             # compressão
        fim = pos + 2 + struct.unpack("!H", dados[pos:pos + 2])[0]
        pos += 2
        while pos + 4 <= min(fim, len(dados)):
            tipo, tamanho = struct.unpack("!HH", dados[pos:pos + 4])
            pos += 4
            if tipo == 0:                                 # extensão 0 = server_name
                tamanho_nome = struct.unpack("!H", dados[pos + 3:pos + 5])[0]
                nome = dados[pos + 5:pos + 5 + tamanho_nome]
                if len(nome) == tamanho_nome and tamanho_nome:
                    return nome.decode("ascii", "replace").lower(), False
                return None, True
            pos += tamanho
    except (struct.error, IndexError):
        pass
    return None, incompleto


def ler_http(dados: bytes) -> str | None:
    """Pedido HTTP sem cifra → nome do site (cabeçalho Host ou alvo do CONNECT)."""
    if not dados.startswith(METODOS_HTTP):
        return None
    cabecalho = dados[:2048]
    if cabecalho.startswith(b"CONNECT "):                 # pedido a um proxy: "CONNECT site:443"
        alvo = cabecalho[8:].split(b" ", 1)[0]
    else:
        inicio = cabecalho.lower().find(b"\r\nhost:")
        if inicio < 0:
            return None
        alvo = cabecalho[inicio + 7:].split(b"\r\n", 1)[0].strip()
    nome = alvo.decode("ascii", "replace").lower()
    if nome.startswith("["):
        return None                                       # IPv6 literal
    nome = nome.rsplit(":", 1)[0] if ":" in nome else nome
    return nome if _parece_dominio(nome) else None


def _parece_dominio(nome: str) -> bool:
    if not nome or len(nome) > 253 or "." not in nome:
        return False
    try:
        ipaddress.ip_address(nome)
        return False                                      # é um IP, não um nome
    except ValueError:
        return all(c.isalnum() or c in "-._" for c in nome)


def abrir_ip(pacote: bytes):
    """Pacote IP → (protocolo, origem, destino, conteúdo) ou None."""
    if len(pacote) < 20:
        return None
    versao = pacote[0] >> 4
    if versao == 4:
        cabecalho = (pacote[0] & 0x0F) * 4
        if ((pacote[6] & 0x1F) << 8) | pacote[7]:         # fragmento que não é o primeiro
            return None
        total = struct.unpack("!H", pacote[2:4])[0] or len(pacote)
        return pacote[9], pacote[12:16], pacote[16:20], pacote[cabecalho:total]
    if versao == 6 and len(pacote) >= 40:
        proximo, pos = pacote[6], 40
        while proximo in (0, 43, 60) and pos + 2 <= len(pacote):   # cabeçalhos de extensão
            proximo, pos = pacote[pos], pos + (pacote[pos + 1] + 1) * 8
        return proximo, pacote[8:24], pacote[24:40], pacote[pos:]
    return None


class Analisador:
    """Recebe pacotes IP e devolve observações (via, domínio).

    Guarda também o mapa endereço → nome aprendido nas respostas DNS, que o
    detector de rede usa para dizer QUAL programa falou com QUAL site.
    """

    def __init__(self):
        self.ip_dominio: collections.OrderedDict[str, str] = collections.OrderedDict()
        self._parciais: dict[tuple, tuple[bytes, float]] = {}   # ClientHello pela metade

    def analisar(self, pacote: bytes) -> list[tuple[str, str]]:
        aberto = abrir_ip(pacote)
        if aberto is None:
            return []
        protocolo, origem, destino, conteudo = aberto
        if protocolo == 17 and len(conteudo) > 8:                 # UDP
            porta_origem, porta_destino = struct.unpack("!HH", conteudo[:4])
            if porta_destino == 53 or porta_origem == 53:
                return self._dns(conteudo[8:])
        elif protocolo == 6 and len(conteudo) >= 20:              # TCP
            porta_origem, porta_destino = struct.unpack("!HH", conteudo[:4])
            corpo = conteudo[(conteudo[12] >> 4) * 4:]
            if not corpo:
                return []
            if porta_destino == 53 or porta_origem == 53:
                return self._dns(corpo[2:])                       # DNS por TCP: 2 bytes de tamanho
            return self._tcp((origem, porta_origem, destino, porta_destino), corpo)
        return []

    def _dns(self, mensagem: bytes) -> list[tuple[str, str]]:
        lido = ler_dns(mensagem)
        if lido is None:
            return []
        via, nome, enderecos = lido
        for endereco in enderecos:
            self.ip_dominio[endereco] = nome
            self.ip_dominio.move_to_end(endereco)
        while len(self.ip_dominio) > 4000:
            self.ip_dominio.popitem(last=False)                   # esquece os mais antigos
        return [("dns", nome)] if via == "dns" else []

    def _tcp(self, fluxo: tuple, corpo: bytes) -> list[tuple[str, str]]:
        agora = time.monotonic()
        if fluxo in self._parciais:                               # continuação de um ClientHello
            corpo = self._parciais.pop(fluxo)[0] + corpo
        elif corpo[0] != 0x16:
            nome = ler_http(corpo) if corpo[:1].isalpha() else None
            return [("http", nome)] if nome else []
        nome, falta = ler_sni(corpo)
        if nome and _parece_dominio(nome):
            return [("sni", nome)]
        if falta and len(corpo) < 16384:
            if len(self._parciais) > 256:                         # faxina de fluxos abandonados
                self._parciais = {f: v for f, v in self._parciais.items() if agora - v[1] < 5}
            if len(self._parciais) <= 256:
                self._parciais[fluxo] = (corpo, agora)
        return []


# ----------------------------------------------------------------------------
# Captura (uma linha de execução à parte, ligada só durante a avaliação)
# ----------------------------------------------------------------------------

class Farejador:
    def __init__(self):
        self.analisador = Analisador()
        self.observados: collections.deque = collections.deque(maxlen=5000)
        self.modo = "desligado"          # "pacotes", "cache-dns" ou "indisponivel"
        self.erro = ""
        self._parar = threading.Event()
        self._linha: threading.Thread | None = None
        self._soquetes: list[socket.socket] = []

    @property
    def ip_dominio(self):
        return self.analisador.ip_dominio

    def iniciar(self):
        self._parar.clear()
        try:
            self._soquetes = _abrir_soquetes()
            self.modo = "pacotes"
            alvo = self._laco_pacotes
        except (OSError, AttributeError) as erro:
            self.erro = str(erro)
            if sys.platform.startswith("win"):
                self.modo, alvo = "cache-dns", self._laco_cache_dns
            else:
                self.modo = "indisponivel"
                return
        self._linha = threading.Thread(target=alvo, name="atalaia-farejador", daemon=True)
        self._linha.start()

    def parar(self):
        self._parar.set()
        if self._linha:
            self._linha.join(timeout=3)
        for soquete in self._soquetes:
            try:
                if sys.platform.startswith("win"):
                    soquete.ioctl(socket.SIO_RCVALL, socket.RCVALL_OFF)
                soquete.close()
            except OSError:
                pass
        self._soquetes = []
        self.observados.clear()
        self.analisador = Analisador()                    # esquece tudo que aprendeu
        self.modo = "desligado"

    def colher(self) -> list[tuple[str, str]]:
        """Entrega e esvazia o que foi observado desde a última colheita."""
        saida = []
        while self.observados:
            saida.append(self.observados.popleft())
        return saida

    def _laco_pacotes(self):
        linux = sys.platform.startswith("linux")
        while not self._parar.is_set():
            try:
                prontos, _, _ = select.select(self._soquetes, [], [], 0.5)
            except (OSError, ValueError):
                break
            for soquete in prontos:
                try:
                    pacote, origem = soquete.recvfrom(65535)
                except OSError:
                    continue
                if linux and origem[1] not in (0x0800, 0x86DD):
                    continue                              # não é IPv4 nem IPv6
                for observacao in self.analisador.analisar(pacote):
                    self.observados.append(observacao)

    def _laco_cache_dns(self):
        """Plano B no Windows: pergunta ao sistema quais nomes ele resolveu."""
        vistos: set[str] = set(_cache_dns_windows())      # o que já estava lá não conta
        while not self._parar.wait(4):
            for nome in _cache_dns_windows():
                if nome not in vistos:
                    vistos.add(nome)
                    self.observados.append(("dns", nome))


def _abrir_soquetes() -> list[socket.socket]:
    if sys.platform.startswith("linux"):
        # SOCK_DGRAM entrega o pacote já sem o cabeçalho da placa de rede.
        return [socket.socket(socket.AF_PACKET, socket.SOCK_DGRAM, socket.ntohs(0x0003))]
    if sys.platform.startswith("win"):
        import psutil
        soquetes = []
        for enderecos in psutil.net_if_addrs().values():
            for endereco in enderecos:
                if endereco.family != socket.AF_INET or endereco.address.startswith(("127.", "169.254.")):
                    continue
                try:
                    soquete = socket.socket(socket.AF_INET, socket.SOCK_RAW, socket.IPPROTO_IP)
                    soquete.bind((endereco.address, 0))
                    soquete.setsockopt(socket.IPPROTO_IP, socket.IP_HDRINCL, 1)
                    soquete.ioctl(socket.SIO_RCVALL, socket.RCVALL_ON)   # "ouvir tudo" nesta placa
                    soquetes.append(soquete)
                except OSError:
                    continue
        if not soquetes:
            raise OSError("nenhuma interface aceitou captura")
        return soquetes
    raise OSError("captura de pacotes não suportada neste sistema")


def _cache_dns_windows() -> list[str]:
    try:
        saida = subprocess.run(
            ["powershell", "-NoProfile", "-NonInteractive", "-Command",
             "Get-DnsClientCache | Select-Object -ExpandProperty Entry -Unique"],
            capture_output=True, text=True, timeout=8,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0)).stdout
    except (OSError, subprocess.SubprocessError):
        return []
    return [l.strip().lower().rstrip(".") for l in saida.splitlines() if _parece_dominio(l.strip())]
