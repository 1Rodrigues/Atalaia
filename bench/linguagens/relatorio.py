#!/usr/bin/env python3
"""Transforma resultados.json em RESULTADOS.md (tabelas para o README e a reunião)."""

from __future__ import annotations

import json
from pathlib import Path

AQUI = Path(__file__).resolve().parent
NOMES = {
    "python": "Python puro (lê /proc)",
    "python-psutil": "Python + psutil (como o protótipo)",
    "python-psutil-otimizado": "Python + psutil, só processo novo",
    "node": "JavaScript (Node.js)",
    "java": "Java",
    "csharp": "C# (.NET, com runtime)",
    "csharp-aot": "C# (.NET AOT, nativo)",
    "go": "Go",
    "c": "C",
    "rust": "Rust",
    "rust-so-novos": "Rust, só processo novo",
}
# O que precisa estar instalado no PC do aluno além do programa (medido nesta máquina).
RUNTIME = {
    "python": "Python (agente empacotado hoje: 47 MB)",
    "python-psutil": "Python (agente empacotado hoje: 47 MB)",
    "python-psutil-otimizado": "Python (agente empacotado hoje: 47 MB)",
    "node": "Node.js (55 MB)",
    "java": "Java (JRE mínimo ~50 MB; JDK 607 MB)",
    "csharp": ".NET (74 MB)",
    "csharp-aot": "nada",
    "go": "nada",
    "c": "libcrypto (OpenSSL)",
    "rust": "nada",
    "rust-so-novos": "nada",
}


def f(valor, casas=1):
    return "—" if valor is None else f"{valor:.{casas}f}".replace(".", ",")


def principal():
    dados = json.loads((AQUI / "resultados.json").read_text())
    m, vs = dados["maquina"], dados["versoes"]
    linhas = [
        "# O mesmo detector em 9 linguagens, medido",
        "",
        "Mesmo detector em todas as versões (código em `python/`, `node/`, `java/`, `csharp/`, `go/`, `c/` e",
        "`rust/`): a cada ronda lê nome, executável e linha de comando dos processos em `/proc`, confere",
        "com a lista, calcula o SHA-256 do executável de processo novo (com cache) e procura portas de",
        "IA local em escuta.",
        "",
        "As versões **só processo novo** só abrem os detalhes de PIDs que apareceram desde a ronda",
        "anterior. No Linux elas não percebem um processo que troca de programa sem trocar de PID (`exec`);",
        "no Windows esse caso não existe, porque todo programa novo ganha PID novo.",
        "",
        "Para refazer: `python bench/linguagens/rodar.py` e depois `python bench/linguagens/relatorio.py`.",
        "",
        f"**Máquina:** {m['cpu']}, {m['nucleos']} núcleos, Linux {m['kernel']}, "
        f"{m['processos']} processos (com carga: {m.get('processos_com_carga', '—')}). "
        f"{m['python']}, Go {m['go']}, Rust {m['rust']}.",
        "",
        "## CPU, memória e o que precisa instalar",
        "",
        "| Versão | CPU, ronda a cada 1 s | CPU, ronda a cada 100 ms | CPU 1 s com +500 processos | Memória (RSS) | Programa | Precisa instalar |",
        "|---|---|---|---|---|---|---|",
    ]
    for k, v in vs.items():
        a, b, c = v["consumo_1s"], v["consumo_100ms"], v.get("consumo_1s_carga", {})
        linhas.append(f"| {NOMES.get(k, k)} | {f(a['cpu_pct'], 2)} % | {f(b['cpu_pct'], 1)} % | "
                      f"{f(c.get('cpu_pct'), 2)} % | {f(a['rss_mb'])} MB | {f(v['tamanho_mb'], 2)} MB | "
                      f"{RUNTIME.get(k, '?')} |")
    linhas += [
        "",
        "CPU em % de **um** núcleo. \"Programa\" é só o código do projeto (script ou executável).",
        "",
        "## Custo de cada ronda",
        "",
        "| Versão | Ronda normal (mediana) | p95 | Com +500 processos | Primeira ronda (hash de tudo) |",
        "|---|---|---|---|---|",
    ]
    for k, v in vs.items():
        r, c = v["rondas"], v.get("rondas_carga", {})
        linhas.append(f"| {NOMES.get(k, k)} | {f(r['mediana_ms'])} ms | {f(r['p95_ms'])} ms | "
                      f"{f(c.get('mediana_ms'))} ms | {f(r['frio_ms'], 0)} ms |")
    com_intervalos = {k: v for k, v in vs.items() if "consumo_intervalos" in v}
    if com_intervalos:
        linhas += [
            "",
            "## Ronda mais rápida = alerta mais rápido, mas quanto custa?",
            "",
            "| Versão | 100 ms | 250 ms | 500 ms | 1 s | 2 s |",
            "|---|---|---|---|---|---|",
        ]
        for k, v in com_intervalos.items():
            ci = v["consumo_intervalos"]
            linhas.append(f"| {NOMES.get(k, k)} | {f(v['consumo_100ms']['cpu_pct'], 1)} % | "
                          f"{f(ci['250']['cpu_pct'], 1)} % | {f(ci['500']['cpu_pct'], 1)} % | "
                          f"{f(v['consumo_1s']['cpu_pct'], 2)} % | {f(ci['2000']['cpu_pct'], 2)} % |")
        linhas += ["", "Pior caso do alerta ≈ o intervalo da ronda; mediana ≈ metade dele."]
    linhas += [
        "",
        "## Tempo até o alerta (ronda a cada 1 s)",
        "",
        "| Versão | Programa da lista | Programa renomeado (hash) | Porta de IA local |",
        "|---|---|---|---|",
    ]
    for k, v in vs.items():
        cel = []
        for tipo in ("processo", "hash", "porta"):
            l = v["latencia"][tipo]
            cel.append(f"{f(l['mediana_ms'], 0)} ms (máx. {f(l['max_ms'], 0)}) · {l['pegos']}/{l['total']}")
        linhas.append(f"| {NOMES.get(k, k)} | " + " | ".join(cel) + " |")
    linhas += [
        "",
        "Mediana e máximo do instante em que a burla começou até a linha do alerta; `x/y` = quantas",
        "tentativas foram pegas.",
        "",
        "## Limites deste teste",
        "",
        "- **Só Linux, e o laboratório é Windows.** Para medir no Windows: `bench/windows/` (kit pronto).",
        "- Rodou como usuário comum: o hash só alcança executáveis do próprio usuário.",
        "- É o núcleo do detector, não o agente inteiro (sem rede com o painel, sem extensões, sem USB).",
        "- Java e C# com JIT esquentam com o tempo; a primeira ronda deles é mais lenta que a mediana.",
    ]
    (AQUI / "RESULTADOS.md").write_text("\n".join(linhas) + "\n")
    print("\n".join(linhas))


if __name__ == "__main__":
    principal()
