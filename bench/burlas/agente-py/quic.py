"""Lê o SNI do primeiro pacote do HTTP/3 (QUIC v1): mesmo que agente-rust/src/quic.rs.

O pacote Initial é cifrado com chaves derivadas do Destination Connection ID, que vai aberto
(RFC 9001, 5.2). Os pedaços do ClientHello são juntados por conexão até o SNI aparecer.
"""

from __future__ import annotations

import struct
import time

from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives.hmac import HMAC

SAL_V1 = bytes.fromhex("38762cf7f55934b34d179ae6a4c80cadccbb7f0a")


def _hmac(chave, dados):
    h = HMAC(chave, hashes.SHA256())
    h.update(dados)
    return h.finalize()


def _expand_label(segredo, rotulo, tam):
    completo = b"tls13 " + rotulo.encode()
    info = struct.pack("!HB", tam, len(completo)) + completo + b"\x00"
    out, bloco, i = b"", b"", 1
    while len(out) < tam:
        bloco = _hmac(segredo, bloco + info + bytes([i]))
        out += bloco
        i += 1
    return out[:tam]


def _varint(b, i):
    n = 1 << (b[i] >> 6)
    v = b[i] & 0x3F
    for k in range(1, n):
        v = (v << 8) | b[i + k]
    return v, i + n


def abrir_initial(pkt):
    try:
        b0 = pkt[0]
        if b0 & 0xC0 != 0xC0 or (b0 >> 4) & 0x03 != 0 or pkt[1:5] != b"\x00\x00\x00\x01":
            return None
        i = 5
        dl = pkt[i]; dcid = pkt[i + 1:i + 1 + dl]; i += 1 + dl
        sl = pkt[i]; i += 1 + sl
        token, i = _varint(pkt, i); i += token
        tamanho, i = _varint(pkt, i)
        pn_off = i
        if len(pkt) < pn_off + tamanho or tamanho < 20:
            return None
        inicial = _hmac(SAL_V1, dcid)
        cliente = _expand_label(inicial, "client in", 32)
        chave = _expand_label(cliente, "quic key", 16)
        iv = _expand_label(cliente, "quic iv", 12)
        hp = _expand_label(cliente, "quic hp", 16)
        enc = Cipher(algorithms.AES(hp), modes.ECB()).encryptor()
        mascara = enc.update(pkt[pn_off + 4:pn_off + 20]) + enc.finalize()
        cab = bytearray(pkt[:pn_off + 4])
        cab[0] ^= mascara[0] & 0x0F
        pn_len = (cab[0] & 0x03) + 1
        pn = 0
        for k in range(pn_len):
            cab[pn_off + k] ^= mascara[1 + k]
            pn = (pn << 8) | cab[pn_off + k]
        cab = bytes(cab[:pn_off + pn_len])
        nonce = bytearray(iv)
        for k in range(8):
            nonce[11 - k] ^= (pn >> (8 * k)) & 0xFF
        claro = AESGCM(chave).decrypt(bytes(nonce), pkt[pn_off + pn_len:pn_off + tamanho], cab)
    except Exception:  # noqa: BLE001 - qualquer pacote estranho é só ignorado
        return None
    frames, j = [], 0
    try:
        while j < len(claro):
            t = claro[j]
            if t in (0, 1):
                j += 1
            elif t == 6:
                off, j = _varint(claro, j + 1)
                n, j = _varint(claro, j)
                frames.append((off, claro[j:j + n]))
                j += n
            else:
                break
    except IndexError:
        pass
    return dcid, frames


def sni_do_hello(h):
    try:
        if h[0] != 1:
            return None
        i = 4 + 2 + 32
        i += 1 + h[i]
        i += 2 + struct.unpack("!H", h[i:i + 2])[0]
        i += 1 + h[i]
        fim = min(len(h), i + 2 + struct.unpack("!H", h[i:i + 2])[0])
        i += 2
        while i + 4 <= fim:
            tipo, tam = struct.unpack("!HH", h[i:i + 4])
            if tipo == 0 and h[i + 6] == 0:
                n = struct.unpack("!H", h[i + 7:i + 9])[0]
                if i + 9 + n > len(h):
                    return None
                return h[i + 9:i + 9 + n].decode(errors="replace").lower()
            i += 4 + tam
    except (IndexError, struct.error):
        return None
    return None


class LeitorQuic:
    def __init__(self):
        self.conexoes = {}

    def ver(self, udp):
        if len(self.conexoes) > 256:
            agora = time.monotonic()
            self.conexoes = {k: v for k, v in self.conexoes.items() if agora - v[0] < 10}
        r = abrir_initial(udp)
        if not r:
            return None
        dcid, frames = r
        ent = self.conexoes.setdefault(dcid, [time.monotonic(), [], False])
        if ent[2]:
            return None
        ent[1].extend(frames)
        ent[1].sort(key=lambda f: f[0])
        junto = b""
        for off, dados in ent[1]:
            if off > len(junto):
                break
            if off + len(dados) > len(junto):
                junto += dados[len(junto) - off:]
        nome = sni_do_hello(junto)
        if nome:
            ent[2] = True
        return nome
