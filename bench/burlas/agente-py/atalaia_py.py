#!/usr/bin/env python3
"""Agente de teste do Atalaia em Python: o mesmo que agente-rust, para comparar.

  atalaia_py.py agente --painel 10.77.0.1:7777 --lista lista.txt --maquina PC-01 \
                --extensoes DIR[,DIR] --estado DIR

Processos com psutil olhando só PIDs novos (funciona igual no Windows); rede por socket bruto
(DNS e SNI); extensões, interfaces e pendrive por varredura a cada 0,5 s; vigia que reinicia o
agente e vice-versa; painel por TCP em linhas JSON com sinal de vida a cada segundo.
"""

from __future__ import annotations

import collections
import hashlib
import json
import os
import queue
import socket
import struct
import subprocess
import sys
import threading
import time

import psutil

INTERPRETADORES = {"python", "python3", "node", "java", "bash", "sh"}


def argumentos():
    a = sys.argv
    cfg = {"papel": a[1] if len(a) > 1 else "agente", "painel": "127.0.0.1:7777", "lista": "lista.txt",
           "maquina": "PC-01", "extensoes": "", "estado": "/tmp/atalaia-py", "intervalo-ms": "1000"}
    for i in range(2, len(a) - 1, 2):
        cfg[a[i].lstrip("-")] = a[i + 1]
    cfg["extensoes"] = [d for d in cfg["extensoes"].split(",") if d]
    return cfg


def carregar_lista(caminho):
    l = {"nome": set(), "hash": set(), "dominio": [], "extensao": set(), "porta": set(), "doh": [], "permitido": [],
         "opcao": set()}
    for linha in open(caminho, encoding="utf-8"):
        if ":" in linha:
            t, v = linha.strip().split(":", 1)
            v = v.strip().lower()
            if t in ("dominio", "doh", "permitido"):
                l[t].append(v)
            elif t == "porta":
                l[t].add(int(v))
            elif t in l:
                l[t].add(v)
    return l


def ev(tipo, valor, detalhe=""):
    return {"ts_ns": time.time_ns(), "tipo": tipo, "valor": valor, "detalhe": detalhe}


# ------------------------------------------------------------------ envio

def emissor(cfg, fila_in: queue.Queue):
    fila = collections.deque()
    conexao = None
    ultima_tentativa = ultimo_pulso = 0.0
    host, porta = cfg["painel"].rsplit(":", 1)
    while True:
        try:
            fila.append(fila_in.get(timeout=0.1))
        except queue.Empty:
            pass
        while True:
            try:
                fila.append(fila_in.get_nowait())
            except queue.Empty:
                break
        agora = time.monotonic()
        if conexao is None and agora - ultima_tentativa > 0.5:
            ultima_tentativa = agora
            try:
                conexao = socket.create_connection((host, int(porta)), timeout=0.8)
                conexao.settimeout(1)
                conexao.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
                conexao.sendall((json.dumps({"t": "ola", "maquina": cfg["maquina"], "papel": cfg["papel"],
                                             "pid": os.getpid(), "ts_ns": time.time_ns()}) + "\n").encode())
            except OSError:
                conexao = None
        if conexao is not None:
            try:
                if agora - ultimo_pulso >= 1:
                    ultimo_pulso = agora
                    conexao.sendall((json.dumps({"t": "pulso", "maquina": cfg["maquina"], "papel": cfg["papel"],
                                                 "ts_ns": time.time_ns(), "fila": len(fila)}) + "\n").encode())
                while fila:
                    e = fila[0]
                    conexao.sendall((json.dumps({"t": "evento", "maquina": cfg["maquina"], "papel": cfg["papel"], **e},
                                                ensure_ascii=False) + "\n").encode())
                    fila.popleft()
            except OSError:
                conexao = None


# ------------------------------------------------------------------ processos

def base(s):
    return os.path.basename(s.removesuffix(" (deleted)")).lower()


MODELOS = (".gguf", ".ggml", ".safetensors")


def modelo_mapeado(pid):
    try:
        for p in psutil.Process(pid).memory_maps(grouped=True):
            if p.path.lower().endswith(MODELOS):
                return os.path.basename(p.path)
    except psutil.Error:
        pass
    return None


def processos(lista, intervalo, fila):
    vistos = set()
    cache = {}
    idade = {}
    primeira = True
    while True:
        atuais = set(psutil.pids())
        for pid in atuais - vistos:
            vistos.add(pid)
            if not primeira:
                idade[pid] = [time.monotonic(), 0]
            try:
                p = psutil.Process(pid)
                with p.oneshot():
                    nome = (p.name() or "").lower()
                    try:
                        exe = p.exe() or ""
                    except psutil.AccessDenied:
                        exe = ""
                    try:
                        argv = p.cmdline()
                    except psutil.AccessDenied:
                        argv = []
            except psutil.Error:
                continue
            cand = [nome] + ([base(exe)] if exe else [])
            if argv and argv[0]:
                a0 = base(argv[0])
                if len(argv) > 1 and argv[1] and (a0 in INTERPRETADORES or nome in INTERPRETADORES):
                    cand.append(base(argv[1]))
                cand.append(a0)
            achou = next((c for c in cand if c in lista["nome"]), None)
            if achou:
                fila.put(ev("processo", achou, f"pid {pid}"))
            elif exe and lista["hash"]:
                try:
                    st = os.stat(exe)
                    k = (st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns)
                    if k not in cache:
                        with open(exe, "rb") as f:
                            cache[k] = hashlib.file_digest(f, "sha256").hexdigest()
                    if cache[k] in lista["hash"]:
                        fila.put(ev("processo_hash", nome, f"pid {pid} · sha256 {cache[k][:12]}"))
                except OSError:
                    pass
        vistos &= atuais
        for pid in list(idade):
            if pid not in atuais:
                del idade[pid]
                continue
            nasceu, n = idade[pid]
            marcos = (2, 8, 20)
            if n < len(marcos) and time.monotonic() - nasceu >= marcos[n]:
                idade[pid][1] += 1
                arq = modelo_mapeado(pid)
                if arq:
                    fila.put(ev("modelo_ia", arq, f"pid {pid} carregou um modelo de IA"))
                    del idade[pid]
            elif n >= len(marcos):
                del idade[pid]
        primeira = False
        time.sleep(intervalo)


# ------------------------------------------------------------------ rede

def dns_nome(d):
    if len(d) < 13 or struct.unpack("!H", d[4:6])[0] == 0 or d[2] & 0x80:
        return None
    i, partes = 12, []
    while i < len(d):
        n = d[i]
        if n == 0:
            break
        if n & 0xC0 or len(partes) > 40:
            return None
        partes.append(d[i + 1:i + 1 + n].decode(errors="replace").lower())
        i += 1 + n
    return ".".join(partes) or None


def sni(p):
    try:
        if p[0] != 0x16 or p[5] != 1:
            return None
        i = 5 + 4 + 2 + 32
        i += 1 + p[i]
        i += 2 + struct.unpack("!H", p[i:i + 2])[0]
        i += 1 + p[i]
        fim = min(len(p), i + 2 + struct.unpack("!H", p[i:i + 2])[0])
        i += 2
        while i + 4 <= fim:
            tipo, tam = struct.unpack("!HH", p[i:i + 4])
            if tipo == 0 and p[i + 6] == 0:
                n = struct.unpack("!H", p[i + 7:i + 9])[0]
                return p[i + 9:i + 9 + n].decode(errors="replace").lower()
            i += 4 + tam
    except (IndexError, struct.error):
        return None
    return None


def casa(nome, lista):
    return next((d for d in lista if nome == d or nome.endswith("." + d)), None)


def rede(dominios, doh, permitidos, fila, com_quic=False):
    try:
        s = socket.socket(socket.AF_PACKET, socket.SOCK_DGRAM, socket.htons(0x0003))
    except PermissionError:
        fila.put(ev("erro", "rede", "sem permissão para ler a rede"))
        return
    recentes = {}
    leitor_quic = None
    if com_quic:
        sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
        from quic import LeitorQuic
        leitor_quic = LeitorQuic()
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
            n = dns_nome(dados[8:])
            achado = n and (n, "consulta DNS")
        elif leitor_quic and proto == 17 and len(dados) > 1200 and dados[2:4] == b"\x01\xbb":
            n = leitor_quic.ver(dados[8:])
            achado = n and (n, "início do HTTP/3 (QUIC)")
        elif proto == 6 and len(dados) > 20 and dados[2:4] == b"\x01\xbb":
            off = (dados[12] >> 4) * 4
            n = sni(dados[off:])
            achado = n and (n, "início do HTTPS (SNI)")
        if achado:
            nome, como = achado
            if (d := casa(nome, dominios)):
                tipo, valor, espera = "site_ia", d, 3
            elif (d := casa(nome, doh)):
                tipo, valor, espera = "dns_cifrado", d, 30
            elif nome == "cloudflare-ech.com" or (nome.startswith("public.") and "SNI" in como):
                tipo, valor, espera = "ech", nome, 30
            elif permitidos and not casa(nome, permitidos):
                tipo, valor, espera = "site_fora", nome, 1e9
            else:
                continue
            chave = (tipo, valor, como)
            if time.monotonic() - recentes.get(chave, -1e10) > espera:
                recentes[chave] = time.monotonic()
                fila.put(ev(tipo, valor, f"{como}: {nome}"))


# ------------------------------------------------------------------ extensões e dispositivos

def id_extensao(p):
    # "continue.continue-2.0.0-linux-x64" → "continue.continue"
    p = p.lower()
    for i in range(len(p) - 1):
        if p[i] == "-" and p[i + 1].isdigit():
            return p[:i]
    return p


def extensoes(dirs, lista, fila):
    def ler(d):
        try:
            return set(os.listdir(d))
        except OSError:
            return set()
    vistos = {d: ler(d) for d in dirs}
    for d, nomes in vistos.items():
        for n in nomes:
            if id_extensao(n) in lista:
                fila.put(ev("extensao_ia", id_extensao(n), f"já instalada em {d}"))
    while True:
        time.sleep(0.5)
        for d in dirs:
            agora = ler(d)
            for n in agora - vistos[d]:
                if id_extensao(n) in lista:
                    fila.put(ev("extensao_ia", id_extensao(n), f"instalada agora em {d}"))
            vistos[d] = agora


def interfaces():
    return set(os.listdir("/sys/class/net"))


def montagens():
    out = set()
    for l in open("/proc/mounts"):
        m = l.split()[1]
        if m.startswith(("/media/", "/run/media/", "/mnt/")):
            out.add(m)
    return out


def portas_em_escuta():
    out = set()
    for caminho in ("/proc/net/tcp", "/proc/net/tcp6"):
        try:
            with open(caminho) as f:
                next(f)
                for l in f:
                    c = l.split()
                    if len(c) > 3 and c[3] == "0A":
                        out.add(int(c[1].rsplit(":", 1)[1], 16))
        except OSError:
            pass
    return out


def dispositivos(portas, fila):
    ifs, mts = interfaces(), montagens()
    abertas = set()
    while True:
        time.sleep(0.5)
        if portas:
            agora = portas_em_escuta() & portas
            for p in agora - abertas:
                fila.put(ev("porta_ia", str(p), "porta de IA local em escuta"))
            abertas = agora
        agora = interfaces()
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
        agora = montagens()
        for m in agora - mts:
            fila.put(ev("usb", m, "disco removível montado"))
        mts = agora


# ------------------------------------------------------------------ agente e vigia

def pid_de(cfg, papel):
    try:
        return int(open(f"{cfg['estado']}/{papel}.pid").read().strip())
    except (OSError, ValueError):
        return None


def vivo(pid):
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False


def subir(cfg, papel):
    args = [sys.executable, os.path.abspath(__file__), papel, "--painel", cfg["painel"], "--lista", cfg["lista"],
            "--maquina", cfg["maquina"], "--extensoes", ",".join(cfg["extensoes"]), "--estado", cfg["estado"],
            "--intervalo-ms", cfg["intervalo-ms"]]
    subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                     start_new_session=True)


def batimento_velho(cfg, papel):
    try:
        return time.time() - os.path.getmtime(f"{cfg['estado']}/{papel}.vivo") > 2.5
    except OSError:
        return False


def cuidar_do_outro(cfg, outro, fila):
    avisar = False
    n = 0
    meu = f"{cfg['estado']}/{cfg['papel']}.vivo"
    while True:
        n += 1
        if n % 2 == 0:
            open(meu, "w").close()
        p = pid_de(cfg, outro)
        ok = bool(p and vivo(p))
        if ok and avisar and batimento_velho(cfg, outro):
            fila.put(ev(f"{outro}_travado", outro, "está pausado ou travado; encerrando e reiniciando"))
            try:
                os.kill(p, 9)
            except OSError:
                pass
            time.sleep(0.1)
            try:
                os.remove(f"{cfg['estado']}/{outro}.vivo")
            except OSError:
                pass
            ok = False
        if not ok:
            if avisar:
                fila.put(ev(f"{outro}_encerrado", outro, "foi fechado; reiniciando"))
            subir(cfg, outro)
            t = time.monotonic()
            while time.monotonic() - t < 5:
                p = pid_de(cfg, outro)
                if p and vivo(p):
                    break
                time.sleep(0.05)
            if avisar:
                fila.put(ev(f"{outro}_reiniciado", outro, "voltou"))
        avisar = True
        time.sleep(0.25)


def principal():
    import signal
    signal.signal(signal.SIGCHLD, signal.SIG_IGN)  # filhos recolhidos sozinhos: nada de zumbi
    cfg = argumentos()
    os.makedirs(cfg["estado"], exist_ok=True)
    with open(f"{cfg['estado']}/{cfg['papel']}.pid", "w") as f:
        f.write(str(os.getpid()))
    fila: queue.Queue = queue.Queue()
    threading.Thread(target=emissor, args=(cfg, fila), daemon=True).start()
    if cfg["papel"] == "vigia":
        cuidar_do_outro(cfg, "agente", fila)
        return
    lista = carregar_lista(cfg["lista"])
    intervalo = int(cfg["intervalo-ms"]) / 1000
    for alvo, args in ((processos, (lista, intervalo, fila)), (rede, (lista["dominio"], lista["doh"], lista["permitido"], fila, "quic" in lista["opcao"])),
                       (extensoes, (cfg["extensoes"], lista["extensao"], fila)), (dispositivos, (lista["porta"], fila))):
        threading.Thread(target=alvo, args=args, daemon=True).start()
    cuidar_do_outro(cfg, "vigia", fila)


if __name__ == "__main__":
    principal()
