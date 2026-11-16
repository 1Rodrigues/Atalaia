#!/usr/bin/env python3
"""Agente Python, versão eficiente: dorme até o sistema avisar (mesmas técnicas da v2 em Rust).

  processo novo   conector de processos do kernel (netlink CN_PROC)
  pasta nova      inotify (via ctypes)
  interface nova  netlink de rotas
  pendrive        poll() em /proc/self/mounts
  outro processo  os.pidfd_open + poll
  rede            filtro BPF no kernel + leitura do HTTP/3
  painel          confirmações por linha; o que não foi confirmado é reenviado
Reaproveita a lógica de detecção de atalaia_py.py.
"""

from __future__ import annotations

import collections
import ctypes
import json
import os
import queue
import select
import signal
import socket
import struct
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import atalaia_py as v1  # noqa: E402
from quic import LeitorQuic  # noqa: E402

ev = v1.ev
LIBC = ctypes.CDLL("libc.so.6", use_errno=True)
BPF = [(0x30, 0, 0, 0x00000000), (0x54, 0, 0, 0x000000f0), (0x15, 0, 7, 0x00000060), (0x30, 0, 0, 0x00000006),
       (0x15, 0, 2, 0x00000011), (0x28, 0, 0, 0x0000002a), (0x15, 27, 13, 0x00000035), (0x15, 0, 27, 0x00000006),
       (0x28, 0, 0, 0x0000002a), (0x15, 24, 25, 0x000001bb), (0x30, 0, 0, 0x00000000), (0x54, 0, 0, 0x000000f0),
       (0x15, 0, 22, 0x00000040), (0x30, 0, 0, 0x00000009), (0x15, 0, 6, 0x00000011), (0x28, 0, 0, 0x00000006),
       (0x45, 18, 0, 0x00001fff), (0xb1, 0, 0, 0x00000000), (0x48, 0, 0, 0x00000002), (0x15, 14, 0, 0x00000035),
       (0x15, 13, 14, 0x000001bb), (0x15, 0, 13, 0x00000006), (0x28, 0, 0, 0x00000006), (0x45, 11, 0, 0x00001fff),
       (0xb1, 0, 0, 0x00000000), (0x48, 0, 0, 0x00000002), (0x15, 0, 8, 0x000001bb), (0x50, 0, 0, 0x0000000c),
       (0x54, 0, 0, 0x000000f0), (0x74, 0, 0, 0x00000002), (0xc, 0, 0, 0x00000000), (0x7, 0, 0, 0x00000000),
       (0x50, 0, 0, 0x00000000), (0x15, 0, 1, 0x00000016), (0x6, 0, 0, 0x00040000), (0x6, 0, 0, 0x00000000)]


def esperar(fd, eventos, timeout_ms):
    p = select.poll()
    p.register(fd, eventos)
    r = p.poll(timeout_ms)
    return r[0][1] if r else 0


# ------------------------------------------------------------------ envio com confirmação

def emissor(cfg, fila_in: queue.Queue):
    seq = 0
    fila, pendentes = collections.deque(), collections.deque()
    conexao = None
    ultima_tentativa = ultimo_pulso = 0.0
    ultima_conf = time.monotonic()
    resto = b""
    host, porta = cfg["painel"].rsplit(":", 1)

    def linha(obj):
        nonlocal seq
        seq += 1
        return seq, (json.dumps({"seq": seq, **obj}, ensure_ascii=False) + "\n").encode()

    while True:
        agora = time.monotonic()
        espera = max(0.02, 1 - (agora - ultimo_pulso)) if conexao else 0.5
        try:
            e = fila_in.get(timeout=espera)
            fila.append(linha({"t": "evento", "maquina": cfg["maquina"], "papel": cfg["papel"], **e}))
        except queue.Empty:
            pass
        while True:
            try:
                e = fila_in.get_nowait()
            except queue.Empty:
                break
            fila.append(linha({"t": "evento", "maquina": cfg["maquina"], "papel": cfg["papel"], **e}))
        agora = time.monotonic()
        if conexao is None and agora - ultima_tentativa > 0.5:
            ultima_tentativa = agora
            try:
                c = socket.create_connection((host, int(porta)), timeout=0.8)
                c.settimeout(1)
                c.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
                c.sendall((json.dumps({"t": "ola", "maquina": cfg["maquina"], "papel": cfg["papel"],
                                       "pid": os.getpid(), "ts_ns": time.time_ns()}) + "\n").encode())
                while pendentes:
                    fila.appendleft(pendentes.pop())
                conexao, ultima_conf, resto = c, time.monotonic(), b""
            except OSError:
                conexao = None
        if conexao is None:
            continue
        try:
            while select.select([conexao], [], [], 0)[0]:
                d = conexao.recv(4096)
                if not d:
                    raise OSError("fechou")
                resto += d
                while b"\n" in resto:
                    l, resto = resto.split(b"\n", 1)
                    if l.startswith(b"ok "):
                        n = int(l[3:])
                        ultima_conf = time.monotonic()
                        while pendentes and pendentes[0][0] <= n:
                            pendentes.popleft()
        except BlockingIOError:
            pass
        except (OSError, ValueError):
            conexao = None
            continue
        try:
            if time.monotonic() - ultima_conf > 2.5:
                raise OSError("sem confirmação")
            if time.monotonic() - ultimo_pulso >= 1:
                ultimo_pulso = time.monotonic()
                conexao.sendall(linha({"t": "pulso", "maquina": cfg["maquina"], "papel": cfg["papel"],
                                       "ts_ns": time.time_ns(), "fila": len(fila) + len(pendentes)})[1])
            while fila:
                item = fila[0]
                conexao.sendall(item[1])
                pendentes.append(fila.popleft())
        except OSError:
            conexao = None


# ------------------------------------------------------------------ processos por evento do kernel

def abrir_conector():
    try:
        s = socket.socket(socket.AF_NETLINK, socket.SOCK_DGRAM, 11)
        s.setsockopt(socket.SOL_SOCKET, 33, 1 << 20)  # SO_RCVBUFFORCE
        s.bind((0, 1))
        msg = struct.pack("=IHHII", 40, 3, 0, 0, 0) + struct.pack("=IIIIHH", 1, 1, 0, 0, 4, 0) + struct.pack("=I", 1)
        s.send(msg)
        s.setblocking(False)
        return s
    except OSError:
        return None


MODELOS_B = tuple(m.encode() for m in v1.MODELOS)


def ler_conector(s):
    out = []
    while True:
        try:
            d = s.recv(65536)
        except BlockingIOError:
            return out
        i = 0
        while i + 16 <= len(d):
            tam = struct.unpack_from("=I", d, i)[0]
            if tam < 16:
                break
            off = i + 36
            if off + 24 <= i + tam:
                what = struct.unpack_from("=I", d, off)[0]
                if what in (0x2, 0x200):
                    out.append(struct.unpack_from("=i", d, off + 20)[0])
            i += (tam + 3) & ~3


def ler_proc(pid):
    """Nome, executável e argv lidos direto do /proc (sem psutil: é o caminho quente)."""
    try:
        with open(f"/proc/{pid}/comm", "rb") as f:
            nome = f.read().strip().decode(errors="replace").lower()
        with open(f"/proc/{pid}/cmdline", "rb") as f:
            argv = [a.decode(errors="replace") for a in f.read().split(b"\0") if a]
    except OSError:
        return None
    try:
        exe = os.readlink(f"/proc/{pid}/exe")
    except OSError:
        exe = ""
    return nome, exe, argv


def avaliar(pid, lista, cache, fila):
    r = ler_proc(pid)
    if r is None:
        return
    nome, exe, argv = r
    cand = [nome] + ([v1.base(exe)] if exe else [])
    if argv and argv[0]:
        a0 = v1.base(argv[0])
        if len(argv) > 1 and argv[1] and (a0 in v1.INTERPRETADORES or nome in v1.INTERPRETADORES):
            cand.append(v1.base(argv[1]))
        cand.append(a0)
    achou = next((c for c in cand if c in lista["nome"]), None)
    if achou:
        fila.put(ev("processo", achou, f"pid {pid}"))


def modelo_mapeado(pid):
    """Arquivo de modelo (.gguf etc.) mapeado na memória, lendo /proc/pid/maps (barato; smaps é caro)."""
    try:
        with open(f"/proc/{pid}/maps", "rb") as f:
            for l in f:
                i = l.find(b"/")
                if i >= 0 and l.rstrip().lower().endswith(MODELOS_B):
                    return os.path.basename(l[i:].rstrip().decode(errors="replace"))
    except OSError:
        pass
    return None


def pastas_do_editor(pid):
    """Pasta de extensões fora do padrão que um editor está usando (--extensions-dir ou VS Code portátil)."""
    out = []
    r = ler_proc(pid)
    if r is None or not r[1]:
        return out
    _, exe, argv = r
    if not any(a.startswith("--extensions-dir") for a in argv) and not os.path.isdir(os.path.join(os.path.dirname(exe), "data", "extensions")):
        return out
    try:
        cwd = os.readlink(f"/proc/{pid}/cwd")
    except OSError:
        cwd = "/"
    for i, a in enumerate(argv):
        if a == "--extensions-dir" and i + 1 < len(argv):
            out.append(argv[i + 1])
        elif a.startswith("--extensions-dir="):
            out.append(a.split("=", 1)[1])
    if exe:
        portatil = os.path.join(os.path.dirname(exe), "data", "extensions")
        if os.path.isdir(portatil):
            out.append(portatil)
    return [d if os.path.isabs(d) else os.path.join(cwd, d) for d in out if d]


def processos(lista, fila):
    cache = {}
    pastas_extra, ja_avisadas = [], set()

    def seguir_editor(pid):
        for d in pastas_do_editor(pid):
            if d not in pastas_extra:
                pastas_extra.append(d)
            idx = pastas_extra.index(d)
            agora = time.monotonic()
            for atraso in (0, 1, 2, 3, 5, 8, 15, 45, 120):
                agenda.append((agora + atraso, idx, 101))

    for pid in v1.psutil.pids():
        avaliar(pid, lista, cache, fila)
    abertas = set()

    def portas():
        nonlocal abertas
        if not lista["porta"]:
            return
        agora = v1.portas_em_escuta() & lista["porta"]
        for p in agora - abertas:
            fila.put(ev("porta_ia", str(p), "porta de IA local em escuta"))
        abertas = agora

    portas()
    s = abrir_conector()
    if s is None:
        return v1.processos(lista, 1.0, fila)
    agenda = []  # (quando, pid, passo); passo 100 = conferir portas, 101 = pasta de extensões de um editor
    ultima_porta = time.monotonic()
    for pid in v1.psutil.pids():
        seguir_editor(pid)
    while True:
        prox = min((a[0] for a in agenda), default=time.monotonic() + 10)
        timeout = max(0, int((prox - time.monotonic()) * 1000))
        if esperar(s.fileno(), select.POLLIN, min(timeout, 10000)):
            agora = time.monotonic()
            for pid in ler_conector(s):
                avaliar(pid, lista, cache, fila)
                seguir_editor(pid)
                agenda.append((agora + 2, pid, 0))
                if lista["porta"] and not any(a[2] == 100 for a in agenda):
                    agenda += [(agora + 1, 0, 100), (agora + 4, 0, 100)]
        agora = time.monotonic()
        vencidos = [a for a in agenda if a[0] <= agora]
        agenda = [a for a in agenda if a[0] > agora]
        fez_portas = False
        for _, pid, passo in vencidos:
            if passo == 101:
                d = pastas_extra[pid]
                vigiar_pasta_extra(d)  # daqui em diante o inotify avisa na hora
                try:
                    for n in os.listdir(d):
                        i = v1.id_extensao(n)
                        if i in lista["extensao"] and (d, i) not in ja_avisadas:
                            ja_avisadas.add((d, i))
                            fila.put(ev("extensao_ia", i, f"em pasta fora do padrão: {d}"))
                except OSError:
                    pass
                continue
            if passo == 100:
                if not fez_portas:
                    portas()
                    ultima_porta = time.monotonic()
                    fez_portas = True
                continue
            arq = modelo_mapeado(pid)
            if arq:
                fila.put(ev("modelo_ia", arq, f"pid {pid} carregou um modelo de IA"))
            elif passo < 2 and os.path.exists(f"/proc/{pid}"):
                agenda.append((agora + (6 if passo == 0 else 12), pid, passo + 1))
        if time.monotonic() - ultima_porta > 10:
            portas()
            ultima_porta = time.monotonic()


# ------------------------------------------------------------------ rede com filtro BPF

def rede(lista, fila):
    try:
        s = socket.socket(socket.AF_PACKET, socket.SOCK_DGRAM, socket.htons(0x0003))
    except PermissionError:
        fila.put(ev("erro", "rede", "sem permissão para ler a rede"))
        return
    prog = b"".join(struct.pack("HBBI", *f) for f in BPF)
    buf = ctypes.create_string_buffer(prog)
    fprog = struct.pack("HxxxxxxQ", len(BPF), ctypes.addressof(buf))
    s.setsockopt(socket.SOL_SOCKET, 26, fprog)  # SO_ATTACH_FILTER
    dominios, doh, permitidos = lista["dominio"], lista["doh"], lista["permitido"]
    quic = LeitorQuic()
    recentes = {}
    while True:
        pkt = s.recv(65536)
        if not pkt:
            continue
        v = pkt[0] >> 4
        if v == 4:
            ihl = (pkt[0] & 0x0F) * 4
            proto, dados = pkt[9], pkt[ihl:struct.unpack("!H", pkt[2:4])[0]]
        elif v == 6 and len(pkt) > 40:
            proto, dados = pkt[6], pkt[40:]
        else:
            continue
        achado = None
        if proto == 17 and len(dados) > 8 and dados[2:4] == b"\x00\x35":
            n = v1.dns_nome(dados[8:]); achado = n and (n, "consulta DNS")
        elif proto == 17 and len(dados) > 1200 and dados[2:4] == b"\x01\xbb":
            n = quic.ver(dados[8:]); achado = n and (n, "início do HTTP/3 (QUIC)")
        elif proto == 6 and len(dados) > 20 and dados[2:4] == b"\x01\xbb":
            n = v1.sni(dados[(dados[12] >> 4) * 4:]); achado = n and (n, "início do HTTPS (SNI)")
        if not achado:
            continue
        nome, como = achado
        if (d := v1.casa(nome, dominios)):
            tipo, valor, espera = "site_ia", d, 3
        elif (d := v1.casa(nome, doh)):
            tipo, valor, espera = "dns_cifrado", d, 30
        elif nome == "cloudflare-ech.com":
            tipo, valor, espera = "ech", nome, 30
        elif permitidos and not v1.casa(nome, permitidos):
            tipo, valor, espera = "site_fora", nome, 1e9
        else:
            continue
        chave = (tipo, valor, como)
        if time.monotonic() - recentes.get(chave, -1e10) > espera:
            recentes[chave] = time.monotonic()
            fila.put(ev(tipo, valor, f"{como}: {nome}"))


# ------------------------------------------------------------------ extensões, interfaces, pendrive

INOTIFY = -1  # a thread de processos acrescenta aqui a pasta de um editor fora do padrão


def vigiar_pasta_extra(d):
    if INOTIFY >= 0:
        LIBC.inotify_add_watch(INOTIFY, d.encode(), 0x100 | 0x80)


def extensoes(dirs, lista, fila):
    for d in dirs:
        try:
            for n in os.listdir(d):
                if v1.id_extensao(n) in lista:
                    fila.put(ev("extensao_ia", v1.id_extensao(n), f"já instalada em {d}"))
        except OSError:
            pass
    global INOTIFY
    fd = LIBC.inotify_init1(0o2000000)
    INOTIFY = fd
    vigiadas, faltando = {}, []
    for d in dirs:
        wd = LIBC.inotify_add_watch(fd, d.encode(), 0x100 | 0x80)  # IN_CREATE | IN_MOVED_TO
        if wd >= 0:
            vigiadas[wd] = d
        else:
            faltando.append(d)
    while True:
        if esperar(fd, select.POLLIN, 5000 if faltando else -1):
            d = os.read(fd, 16384)
            i = 0
            while i + 16 <= len(d):
                wd, _, _, tam = struct.unpack_from("iIII", d, i)
                nome = d[i + 16:i + 16 + tam].rstrip(b"\0").decode(errors="replace")
                if v1.id_extensao(nome) in lista:
                    fila.put(ev("extensao_ia", v1.id_extensao(nome), f"instalada agora em {vigiadas.get(wd, 'pasta fora do padrão de um editor')}"))
                i += 16 + tam
        for d in list(faltando):
            wd = LIBC.inotify_add_watch(fd, d.encode(), 0x100 | 0x80)
            if wd >= 0:
                vigiadas[wd] = d
                faltando.remove(d)


def interfaces(fila):
    ifs = v1.interfaces()
    s = socket.socket(socket.AF_NETLINK, socket.SOCK_RAW, socket.NETLINK_ROUTE)
    s.bind((0, 1))  # RTMGRP_LINK
    while True:
        s.recv(65536)
        agora = v1.interfaces()
        for i in agora - ifs:
            try:
                tipo = open(f"/sys/class/net/{i}/type").read().strip()
            except OSError:
                tipo = ""
            if os.path.exists(f"/sys/class/net/{i}/tun_flags") or tipo == "65534":
                fila.put(ev("vpn", i, "interface de túnel (VPN)"))
            elif i.startswith(("usb", "enx", "rndis", "wwan")):
                fila.put(ev("celular_usb", i, "rede pelo USB (celular ou modem)"))
            else:
                fila.put(ev("rede_nova", i, "interface de rede nova"))
        ifs = agora


def montagens(fila):
    f = open("/proc/self/mounts")
    f.read()
    mts = v1.montagens()
    while True:
        if esperar(f.fileno(), select.POLLPRI, -1):
            f.seek(0)
            f.read()
            agora = v1.montagens()
            for m in agora - mts:
                fila.put(ev("usb", m, "disco removível montado"))
            mts = agora


# ------------------------------------------------------------------ agente e vigia

def subir(cfg, papel):
    args = [sys.executable, os.path.abspath(__file__), papel, "--painel", cfg["painel"], "--lista", cfg["lista"],
            "--maquina", cfg["maquina"], "--extensoes", ",".join(cfg["extensoes"]), "--estado", cfg["estado"]]
    subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                     start_new_session=True)


def cuidar_do_outro(cfg, outro, fila):
    meu = f"{cfg['estado']}/{cfg['papel']}.vivo"
    avisar = False
    atual = None  # (pid, pidfd)
    ultimo_bate = 0.0
    while True:
        if time.monotonic() - ultimo_bate >= 1:
            open(meu, "w").close()
            ultimo_bate = time.monotonic()
        pid = v1.pid_de(cfg, outro)
        if pid and not v1.vivo(pid):
            pid = None
        if atual and pid != atual[0]:
            os.close(atual[1]); atual = None
        if atual is None and pid:
            try:
                atual = (pid, os.pidfd_open(pid))
            except OSError:
                atual = None
        morto = pid is None
        if atual:
            if esperar(atual[1], select.POLLIN, 1000):
                morto = True
            elif avisar and v1.batimento_velho(cfg, outro):
                fila.put(ev(f"{outro}_travado", outro, "está pausado ou travado; encerrando e reiniciando"))
                try:
                    os.kill(atual[0], 9)
                except OSError:
                    pass
                esperar(atual[1], select.POLLIN, 1000)
                try:
                    os.remove(f"{cfg['estado']}/{outro}.vivo")
                except OSError:
                    pass
                morto = True
            if morto:
                os.close(atual[1]); atual = None
        elif not morto:
            time.sleep(0.25)
        if morto:
            if avisar:
                fila.put(ev(f"{outro}_encerrado", outro, "foi fechado; reiniciando"))
            subir(cfg, outro)
            t = time.monotonic()
            while time.monotonic() - t < 5:
                p = v1.pid_de(cfg, outro)
                if p and v1.vivo(p):
                    break
                time.sleep(0.05)
            open(f"{cfg['estado']}/{outro}.vivo", "w").close()
            if avisar:
                fila.put(ev(f"{outro}_reiniciado", outro, "voltou"))
        avisar = True


def principal():
    signal.signal(signal.SIGCHLD, signal.SIG_IGN)
    cfg = v1.argumentos()
    os.makedirs(cfg["estado"], exist_ok=True)
    with open(f"{cfg['estado']}/{cfg['papel']}.pid", "w") as f:
        f.write(str(os.getpid()))
    fila: queue.Queue = queue.Queue()
    threading.Thread(target=emissor, args=(cfg, fila), daemon=True).start()
    if cfg["papel"] == "vigia":
        cuidar_do_outro(cfg, "agente", fila)
        return
    lista = v1.carregar_lista(cfg["lista"])
    for alvo, args in ((processos, (lista, fila)), (rede, (lista, fila)), (extensoes, (cfg["extensoes"], lista["extensao"], fila)),
                       (interfaces, (fila,)), (montagens, (fila,))):
        threading.Thread(target=alvo, args=args, daemon=True).start()
    cuidar_do_outro(cfg, "vigia", fila)


if __name__ == "__main__":
    principal()
