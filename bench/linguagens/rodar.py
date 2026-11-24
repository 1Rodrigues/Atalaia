#!/usr/bin/env python3
"""Compara o mesmo detector em Python, Python+psutil, Go e Rust.

Mede, para cada versão:
- tamanho do que precisa ir para o PC do aluno;
- tempo da primeira ronda (fria: calcula o hash de todos os executáveis);
- tempo de uma ronda normal (quente), com a máquina como está e com +500 processos;
- CPU e memória com ronda a cada 1 s e a cada 100 ms;
- tempo até o alerta (ronda a cada 1 s) para três burlas reais:
    * programa da lista ("ollama", cópia do sleep com esse nome),
    * programa renomeado (cópia única do sleep, nome inocente "editor", pego pelo hash),
    * porta de IA local aberta (11434).

Uso:  python bench/linguagens/rodar.py            (≈ 10 min)
      python bench/linguagens/rodar.py --rapido   (≈ 3 min, menos repetições)
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import platform
import queue
import random
import shutil
import socket
import statistics
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

AQUI = Path(__file__).resolve().parent
RAIZ = AQUI.parent.parent
PY = str(RAIZ / ".venv" / "bin" / "python") if (RAIZ / ".venv").exists() else sys.executable
TICKS = os.sysconf("SC_CLK_TCK")

VERSOES = {
    "python": [PY, str(AQUI / "python" / "detector.py")],
    "python-psutil": [PY, str(AQUI / "python" / "detector_psutil.py")],
    "python-psutil-otimizado": [PY, str(AQUI / "python" / "detector_psutil_otimizado.py")],
    "node": ["node", str(AQUI / "node" / "detector.mjs")],
    "java": ["java", "-cp", str(AQUI / "java"), "Detector"],
    "csharp": [str(AQUI / "csharp" / "out-jit" / "detector-cs")],
    "csharp-aot": [str(AQUI / "csharp" / "out-aot" / "detector-cs")],
    "go": [str(AQUI / "go" / "detector-go")],
    "c": [str(AQUI / "c" / "detector-c")],
    "rust": [str(AQUI / "rust" / "target" / "release" / "detector-rust")],
    "rust-so-novos": [str(AQUI / "rust" / "target" / "release" / "detector-rust"), "--so-novos"],
}

NOMES = """chatgpt claude gemini copilot perplexity deepseek grok lechat poe phind qwen kimi blackbox
cursor windsurf codeium tabnine continue cody supermaven amazonq cline aider
ollama lmstudio lm-studio gpt4all jan llama-server llama-cli koboldcpp
ngrok cloudflared tmate anydesk teamviewer rustdesk code-tunnel
whatsapp telegram telegram-desktop discord signal slack
virtualbox vboxmanage vmware vmplayer qemu-system-x86_64""".split()


def compilar():
    subprocess.run(["go", "build", "-trimpath", "-ldflags", "-s -w", "-o", "detector-go", "."],
                   cwd=AQUI / "go", check=True, env={**os.environ, "CGO_ENABLED": "0"})
    subprocess.run(["cargo", "build", "--release", "--quiet"], cwd=AQUI / "rust", check=True,
                   env={**os.environ, "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER": "cc"})
    subprocess.run(["cc", "-O2", "-o", "detector-c", "detector.c", "-lcrypto"], cwd=AQUI / "c", check=True)
    subprocess.run(["javac", "-d", ".", "Detector.java"], cwd=AQUI / "java", check=True)
    dotnet = {**os.environ, "DOTNET_CLI_TELEMETRY_OPTOUT": "1", "DOTNET_NOLOGO": "1"}
    subprocess.run(["dotnet", "publish", "-c", "Release", "-o", "out-jit", "-v", "q"], cwd=AQUI / "csharp",
                   check=True, env=dotnet, stdout=subprocess.DEVNULL)
    subprocess.run(["dotnet", "publish", "-c", "Release", "-r", "linux-x64", "-p:PublishAot=true",
                    "-p:StripSymbols=true", "-o", "out-aot", "-v", "q"], cwd=AQUI / "csharp",
                   check=True, env=dotnet, stdout=subprocess.DEVNULL)


def preparar(pasta: Path):
    """Cria os 'programas proibidos' de teste e a lista."""
    sleep = shutil.which("sleep")
    ollama = pasta / "ollama"
    shutil.copy(sleep, ollama)
    editor = pasta / "editor"                     # binário único: o hash só bate com ele
    editor.write_bytes(Path(sleep).read_bytes() + os.urandom(64))
    os.chmod(editor, 0o755)
    hash_editor = hashlib.sha256(editor.read_bytes()).hexdigest()
    lista = pasta / "lista.txt"
    linhas = [f"nome:{n}" for n in NOMES] + [f"hash:{hash_editor}", "porta:11434", "porta:1234"]
    lista.write_text("\n".join(linhas) + "\n")
    return lista, ollama, editor


class Rodando:
    """Um detector no ar, com a saída lida numa thread."""

    def __init__(self, nome, lista, intervalo_ms):
        self.proc = subprocess.Popen(VERSOES[nome] + ["--lista", str(lista), "--intervalo-ms", str(intervalo_ms)],
                                     stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, bufsize=1)
        self.fila: queue.Queue = queue.Queue()
        threading.Thread(target=self._ler, daemon=True).start()
        t0 = time.perf_counter()
        pronto = self.esperar(lambda m: m.get("pronto"), 180)
        if not pronto:
            raise RuntimeError(f"{nome} não ficou pronto")
        self.inicio_ms = (time.perf_counter() - t0) * 1000
        self.frio_ms = pronto["frio_ms"]

    def _ler(self):
        for linha in self.proc.stdout:
            try:
                self.fila.put(json.loads(linha))
            except json.JSONDecodeError:
                pass

    def esperar(self, condicao, prazo=10.0):
        fim = time.monotonic() + prazo
        while time.monotonic() < fim:
            try:
                msg = self.fila.get(timeout=max(0.01, fim - time.monotonic()))
            except queue.Empty:
                return None
            if condicao(msg):
                return msg
        return None

    def cpu_s(self):
        campos = Path(f"/proc/{self.proc.pid}/stat").read_text().rsplit(")", 1)[1].split()
        return (int(campos[11]) + int(campos[12])) / TICKS        # utime + stime

    def memoria_mb(self):
        dados = {}
        for linha in Path(f"/proc/{self.proc.pid}/status").read_text().splitlines():
            if linha.startswith(("VmRSS", "VmHWM")):
                chave, valor = linha.split(":")
                dados[chave] = int(valor.split()[0]) / 1024
        return dados

    def parar(self):
        self.proc.kill()
        self.proc.wait()


def medir_rondas(nome, lista, n):
    saida = subprocess.run(VERSOES[nome] + ["--lista", str(lista), "--bench", str(n)],
                           capture_output=True, text=True, timeout=900, check=True).stdout
    return json.loads(saida.strip().splitlines()[-1])


def medir_consumo(nome, lista, intervalo_ms, segundos):
    r = Rodando(nome, lista, intervalo_ms)
    try:
        time.sleep(1)
        c0, t0 = r.cpu_s(), time.monotonic()
        time.sleep(segundos)
        c1, t1 = r.cpu_s(), time.monotonic()
        mem = r.memoria_mb()
        return {"cpu_pct": 100 * (c1 - c0) / (t1 - t0), "rss_mb": mem["VmRSS"], "pico_mb": mem["VmHWM"],
                "inicio_ms": r.inicio_ms}
    finally:
        r.parar()


def medir_latencias(nome, lista, ollama, editor, repeticoes):
    r = Rodando(nome, lista, 1000)
    res = {"processo": [], "hash": [], "porta": []}
    try:
        for _ in range(repeticoes):
            for tipo in ("processo", "hash", "porta"):
                time.sleep(random.uniform(0.2, 1.2))           # desencontra da fase da ronda
                t0 = time.time_ns()
                if tipo == "porta":
                    s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
                    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
                    s.bind(("127.0.0.1", 11434))
                    t0 = time.time_ns()
                    s.listen()
                    msg = r.esperar(lambda m: m.get("tipo") == "porta" and m.get("valor") == "11434")
                    s.close()
                else:
                    prog = ollama if tipo == "processo" else editor
                    p = subprocess.Popen([str(prog), "30"])
                    msg = r.esperar(lambda m, pid=p.pid: m.get("tipo") == tipo and m.get("pid") == pid)
                    p.kill()
                    p.wait()
                res[tipo].append(None if msg is None else (msg["ts_ns"] - t0) / 1e6)
                time.sleep(1.3)                                # deixa o detector esquecer
    finally:
        r.parar()
    return res


def resumir(valores):
    ok = [v for v in valores if v is not None]
    return {"mediana_ms": statistics.median(ok) if ok else None, "max_ms": max(ok) if ok else None,
            "pegos": len(ok), "total": len(valores)}


def tamanho_pasta(pasta: Path, padrao="*"):
    return sum(a.stat().st_size for a in pasta.rglob(padrao) if a.is_file()) / 1e6


def tamanho(nome):
    """Só o que é do projeto; o runtime (Python, Node, JVM, .NET) é contado à parte no relatório."""
    if nome.startswith("python"):
        return tamanho_pasta(AQUI / "python", "*.py")
    if nome == "node":
        return (AQUI / "node" / "detector.mjs").stat().st_size / 1e6
    if nome == "java":
        return tamanho_pasta(AQUI / "java", "*.class")
    if nome == "csharp":
        return tamanho_pasta(AQUI / "csharp" / "out-jit")
    return Path(VERSOES[nome][0]).stat().st_size / 1e6


INTERVALOS_EXTRA = (250, 500, 2000)


def maquina():
    modelo = next((l.split(":", 1)[1].strip() for l in Path("/proc/cpuinfo").read_text().splitlines()
                   if l.startswith("model name")), "?")
    return {"cpu": modelo, "nucleos": os.cpu_count(), "kernel": platform.release(),
            "processos": sum(1 for d in os.listdir("/proc") if d.isdigit()),
            "python": subprocess.run([PY, "--version"], capture_output=True, text=True).stdout.strip(),
            "go": subprocess.run(["go", "version"], capture_output=True, text=True).stdout.split()[2],
            "rust": subprocess.run(["rustc", "--version"], capture_output=True, text=True).stdout.split()[1]}


def refazer_latencia(opcoes, reps):
    resultados = json.loads((AQUI / "resultados.json").read_text())
    pasta = Path(tempfile.mkdtemp(prefix="atalaia-bench-"))
    lista, ollama, editor = preparar(pasta)
    try:
        for nome in opcoes.versoes.split(","):
            print(f"[{nome}] refazendo os testes de alerta…", flush=True)
            r = resultados["versoes"][nome]
            lat = medir_latencias(nome, lista, ollama, editor, reps)
            r["latencia"] = {tipo: resumir(v) for tipo, v in lat.items()}
            r["latencia_testes"] = lat
            print(json.dumps(r["latencia"], ensure_ascii=False), flush=True)
    finally:
        shutil.rmtree(pasta, ignore_errors=True)
    resultados["maquina"]["latencia_refeita"] = time.strftime("%Y-%m-%d %H:%M")
    (AQUI / "resultados.json").write_text(json.dumps(resultados, indent=2, ensure_ascii=False))
    print("pronto: bench/linguagens/resultados.json", flush=True)


def refazer_consumo(opcoes, rondas, segs):
    resultados = json.loads((AQUI / "resultados.json").read_text())
    pasta = Path(tempfile.mkdtemp(prefix="atalaia-bench-"))
    lista, _, _ = preparar(pasta)
    try:
        for nome in opcoes.versoes.split(","):
            print(f"[{nome}] refazendo rondas e consumo…", flush=True)
            r = resultados["versoes"][nome]
            r["rondas"] = medir_rondas(nome, lista, rondas)
            r["consumo_1s"] = medir_consumo(nome, lista, 1000, segs)
            r["consumo_100ms"] = medir_consumo(nome, lista, 100, segs // 2)
            if nome in opcoes.intervalos.split(","):
                r["consumo_intervalos"] = {str(ms): medir_consumo(nome, lista, ms, segs // 2)
                                           for ms in INTERVALOS_EXTRA}
            print(json.dumps({k: r[k] for k in ("rondas", "consumo_1s")}, ensure_ascii=False), flush=True)
    finally:
        shutil.rmtree(pasta, ignore_errors=True)
    resultados["maquina"]["consumo_refeito"] = time.strftime("%Y-%m-%d %H:%M")
    (AQUI / "resultados.json").write_text(json.dumps(resultados, indent=2, ensure_ascii=False))
    print("pronto: bench/linguagens/resultados.json", flush=True)


def principal():
    leitor = argparse.ArgumentParser()
    leitor.add_argument("--rapido", action="store_true")
    leitor.add_argument("--versoes", default=",".join(VERSOES))
    leitor.add_argument("--intervalos", default="python,python-psutil-otimizado,rust,rust-so-novos",
                        help="versões medidas também com ronda de 250 ms, 500 ms e 2 s")
    leitor.add_argument("--refazer-consumo", action="store_true",
                        help="mantém resultados.json e refaz só rondas, CPU e memória (máquina parada)")
    leitor.add_argument("--refazer-latencia", action="store_true",
                        help="mantém resultados.json e refaz só os testes de alerta, guardando cada um")
    opcoes = leitor.parse_args()
    rondas, segs, reps = (100, 8, 4) if opcoes.rapido else (300, 20, 10)
    if opcoes.refazer_latencia:
        refazer_latencia(opcoes, reps)
        return
    if opcoes.refazer_consumo:
        refazer_consumo(opcoes, rondas, segs)
        return
    versoes = opcoes.versoes.split(",")

    with socket.socket() as s:
        if s.connect_ex(("127.0.0.1", 11434)) == 0:
            sys.exit("a porta 11434 já está em uso nesta máquina; feche o Ollama e rode de novo")

    print("compilando Go e Rust…", flush=True)
    compilar()
    pasta = Path(tempfile.mkdtemp(prefix="atalaia-bench-"))
    lista, ollama, editor = preparar(pasta)
    resultados = {"maquina": maquina(), "versoes": {}}
    print(json.dumps(resultados["maquina"], ensure_ascii=False), flush=True)

    for nome in versoes:
        print(f"[{nome}] rondas, consumo e tempo até o alerta…", flush=True)
        r = resultados["versoes"][nome] = {"tamanho_mb": tamanho(nome)}
        r["rondas"] = medir_rondas(nome, lista, rondas)
        r["consumo_1s"] = medir_consumo(nome, lista, 1000, segs)
        r["consumo_100ms"] = medir_consumo(nome, lista, 100, segs // 2)
        if nome in opcoes.intervalos.split(","):
            r["consumo_intervalos"] = {str(ms): medir_consumo(nome, lista, ms, segs // 2)
                                       for ms in INTERVALOS_EXTRA}
        lat = medir_latencias(nome, lista, ollama, editor, reps)
        r["latencia"] = {tipo: resumir(v) for tipo, v in lat.items()}
        print(json.dumps(r, ensure_ascii=False), flush=True)

    print("subindo +500 processos para simular carga…", flush=True)
    carga = [subprocess.Popen(["sleep", "900"]) for _ in range(500)]
    try:
        time.sleep(2)
        resultados["maquina"]["processos_com_carga"] = sum(1 for d in os.listdir("/proc") if d.isdigit())
        for nome in versoes:
            print(f"[{nome}] com carga…", flush=True)
            r = resultados["versoes"][nome]
            r["rondas_carga"] = medir_rondas(nome, lista, rondas)
            r["consumo_1s_carga"] = medir_consumo(nome, lista, 1000, segs)
    finally:
        for p in carga:
            p.kill()
        for p in carga:
            p.wait()
        shutil.rmtree(pasta, ignore_errors=True)

    (AQUI / "resultados.json").write_text(json.dumps(resultados, indent=2, ensure_ascii=False))
    print("pronto: bench/linguagens/resultados.json", flush=True)


if __name__ == "__main__":
    principal()
