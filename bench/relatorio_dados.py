#!/usr/bin/env python3
"""Achata os resultados dos testes em tabelas (JSON {rows, meta}) para o relatório.

Entrada: bench/linguagens/resultados.json e bench/interface/resultados.json.
Saída:   bench/relatorio/linguagens.json, intervalos.json e interface.json.
"""

from __future__ import annotations

import json
from pathlib import Path

AQUI = Path(__file__).resolve().parent
SAIDA = AQUI / "relatorio"
CODIGO = Path(__file__).read_text(encoding="utf-8")

LINGUAGEM = {"python": "Python", "python-psutil": "Python", "python-psutil-otimizado": "Python", "node": "JavaScript (Node)",
             "java": "Java", "csharp": "C#", "csharp-aot": "C#", "go": "Go", "c": "C", "rust": "Rust",
             "rust-so-novos": "Rust"}
ROTULO = {"python": "Python lendo /proc", "python-psutil": "Python + psutil (protótipo)",
          "python-psutil-otimizado": "Python + psutil, só novos", "node": "JavaScript (Node)", "java": "Java",
          "csharp": "C# (.NET)", "csharp-aot": "C# nativo (AOT)", "go": "Go", "c": "C", "rust": "Rust",
          "rust-so-novos": "Rust, só novos"}
JEITO = {"python-psutil": "psutil como o protótipo", "python-psutil-otimizado": "só processo novo",
         "rust-so-novos": "só processo novo"}
INSTALAR = {"python": "Python", "python-psutil": "Python", "python-psutil-otimizado": "Python",
            "node": "Node.js (55 MB)", "java": "Java (JRE ~50 MB)", "csharp": ".NET (74 MB)",
            "csharp-aot": "nada", "go": "nada", "c": "libcrypto", "rust": "nada", "rust-so-novos": "nada"}
TESTE = {"processo": ("Programa proibido", "abre um programa chamado ollama (IA local)"),
         "hash": ("Programa renomeado", "abre uma cópia com nome inocente, editor: só o hash do arquivo denuncia"),
         "porta": ("Porta de IA aberta", "abre a porta 11434, a mesma do Ollama")}
COMPILADA = {"csharp-aot", "go", "c", "rust", "rust-so-novos"}


def gravar(nome, linhas, entrada):
    SAIDA.mkdir(exist_ok=True)
    meta = [{"label": "relatorio_dados.py", "value": CODIGO, "type": "code", "lang": "python"},
            {"label": "Entrada", "value": entrada}]
    (SAIDA / nome).write_text(json.dumps({"rows": linhas, "meta": meta}, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"{nome}: {len(linhas)} linhas")


def r(v, c=2):
    return None if v is None else round(v, c)


def linguagens():
    dados = json.loads((AQUI / "linguagens" / "resultados.json").read_text())
    linhas, intervalos = [], []
    for k, v in dados["versoes"].items():
        lat = v["latencia"]
        linhas.append({
            "versao": k, "nome": ROTULO.get(k, k), "linguagem": LINGUAGEM.get(k, k),
            "jeito": JEITO.get(k, "relê tudo"), "compilada": k in COMPILADA, "instalar": INSTALAR.get(k, "?"),
            "cpu_1s": r(v["consumo_1s"]["cpu_pct"]), "cpu_100ms": r(v["consumo_100ms"]["cpu_pct"]),
            "cpu_1s_carga": r(v.get("consumo_1s_carga", {}).get("cpu_pct")),
            "ram_mb": r(v["consumo_1s"]["rss_mb"], 1), "programa_mb": r(v["tamanho_mb"], 3),
            "ronda_ms": r(v["rondas"]["mediana_ms"]), "ronda_p95_ms": r(v["rondas"]["p95_ms"]),
            "ronda_carga_ms": r(v.get("rondas_carga", {}).get("mediana_ms")),
            "primeira_ronda_ms": r(v["rondas"]["frio_ms"], 0),
            "alerta_processo_ms": r(lat["processo"]["mediana_ms"], 0), "alerta_processo_max_ms": r(lat["processo"]["max_ms"], 0),
            "alerta_hash_ms": r(lat["hash"]["mediana_ms"], 0), "alerta_hash_max_ms": r(lat["hash"]["max_ms"], 0),
            "alerta_porta_ms": r(lat["porta"]["mediana_ms"], 0), "alerta_porta_max_ms": r(lat["porta"]["max_ms"], 0),
            "pegas": sum(lat[t]["pegos"] for t in lat), "tentativas": sum(lat[t]["total"] for t in lat),
            "pegos_processo": lat["processo"]["pegos"], "pegos_hash": lat["hash"]["pegos"], "pegos_porta": lat["porta"]["pegos"],
            "tentativas_tipo": lat["processo"]["total"],
        })
        if "consumo_intervalos" in v:
            pontos = {100: v["consumo_100ms"], 1000: v["consumo_1s"]}
            pontos.update({int(ms): c for ms, c in v["consumo_intervalos"].items()})
            for ms in sorted(pontos):
                intervalos.append({"versao": k, "nome": ROTULO.get(k, k), "intervalo_ms": ms,
                                   "cpu": r(pontos[ms]["cpu_pct"])})
    gravar("linguagens.json", linhas, "bench/linguagens/resultados.json")
    testes = []
    for k, v in dados["versoes"].items():
        for tipo, valores in v.get("latencia_testes", {}).items():
            for i, ms in enumerate(valores, start=1):
                testes.append({"versao": k, "nome": ROTULO.get(k, k), "tipo": TESTE[tipo][0],
                               "o_que": TESTE[tipo][1], "n": i, "id": f"{k}/{tipo}/{i}",
                               "ms": None if ms is None else round(ms), "pegou": ms is not None})
    if testes:
        gravar("testes.json", testes, "bench/linguagens/resultados.json")
    gravar("intervalos.json", intervalos, "bench/linguagens/resultados.json")


def interface():
    arq = AQUI / "interface" / "resultados.json"
    if not arq.exists():
        return
    dados = json.loads(arq.read_text())
    linhas = []
    for o in dados["opcoes"]:
        if "ram_mb" not in o:
            continue
        linhas.append({"nome": o["nome"], "parte": "Painel do professor" if o["tipo"] == "painel" else "Aviso do aluno",
                       "ram_mb": r(o["ram_mb"], 0), "abrir_s": r(o["abrir_ms"] / 1000, 2), "processos": o["processos"],
                       "disco": (f'{o["disco_mb"]:.1f} MB'.replace(".", ",") if o.get("disco_mb") else o.get("disco_nota") or "—")})
    gravar("interface.json", linhas, "bench/interface/resultados.json")


if __name__ == "__main__":
    linguagens()
    interface()
