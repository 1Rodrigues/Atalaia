#!/usr/bin/env python3
"""Junta resultados de burlas, ataques, consumo, agente dormindo e longa duração num só lugar.

Saídas: bench/burlas/RESULTADOS.md e bench/relatorio/{burlas,ataques,consumo,dormente}.json (para o relatório).
"""

from __future__ import annotations

import json
import statistics
from pathlib import Path

AQUI = Path(__file__).resolve().parent
REL = AQUI.parent / "relatorio"
NOME = {"rust": "Rust v1", "python": "Python v1", "rust2": "Rust v2 (eficiente)", "python2": "Python v2 (eficiente)"}
CENARIO = {
    "processo": "Programa de IA local aberto (ollama)",
    "navegador": "Site de IA no Chrome (10 sites)",
    "navegador_controle": "Sites normais no Chrome (controle: não pode alertar)",
    "terminal": "API de IA pelo terminal (curl)",
    "extensao": "Extensão de IA instalada no VS Code",
    "extensao_controle": "Extensão comum (controle: não pode alertar)",
    "usb": "Pendrive montado (simulado)",
    "vpn": "VPN ligada (simulado)",
    "celular": "Internet do celular pelo USB (simulado)",
    "cabo": "Cabo de rede puxado",
    "matar_agente": "Fechar o agente (kill -9)",
    "matar_vigia": "Fechar o vigia (kill -9)",
    "matar_os_dois": "Fechar agente e vigia juntos",
}
TRIAGEM = {"navegador", "extensao", "matar_agente", "matar_os_dois", "cabo"}


def carregar(padrao):
    out = {}
    for arq in sorted(AQUI.glob(padrao)):
        d = json.loads(arq.read_text())
        out[d.get("agente", arq.stem.split("-")[-1])] = d
    return out


def mediana(v):
    v = [x for x in v if x is not None]
    return round(statistics.median(v)) if v else None


def principal():
    REL.mkdir(exist_ok=True)
    baterias = carregar("resultados-*.json")
    ataques = carregar("ataques-*.json")
    linhas_b, linhas_a, linhas_c = [], [], []
    for ag, d in baterias.items():
        for cen, itens in d["cenarios"].items():
            if cen == "consumo":
                for c in itens:
                    linhas_c.append({"agente": ag, "nome_agente": NOME.get(ag, ag), "situacao": c["situacao"],
                                     "cpu_pct": c["cpu_pct"], "ram_mb": c["ram_mb"], "despertares_por_s": c.get("despertares_por_s"),
                                     "vazao_mb_s": c.get("vazao_mb_s")})
                continue
            if cen.endswith("_controle"):
                falsos = sum(1 for x in itens if x.get("alerta_falso"))
                linhas_b.append({"agente": ag, "nome_agente": NOME.get(ag, ag), "cenario": cen, "burla": CENARIO.get(cen, cen),
                                 "controle": True, "pegos": len(itens) - falsos, "total": len(itens), "falsos": falsos,
                                 "mediana_ms": None, "pior_ms": None, "triagem": False})
                continue
            if cen == "terminal_lacuna":
                continue
            validos = [x for x in itens if not (x.get("detalhe") == "a instalação falhou")]
            pegos = sum(1 for x in validos if x.get("pegou"))
            tempos = [x.get("ms") for x in validos if x.get("pegou")]
            linhas_b.append({"agente": ag, "nome_agente": NOME.get(ag, ag), "cenario": cen, "burla": CENARIO.get(cen, cen),
                             "controle": False, "pegos": pegos, "total": len(validos), "falsos": 0,
                             "mediana_ms": mediana(tempos), "pior_ms": max([t for t in tempos if t is not None], default=None),
                             "triagem": cen in TRIAGEM})
    for ag, d in ataques.items():
        for x in d["resultados"].get("ataque", []):
            if "erro" in x:
                continue
            linhas_a.append({"agente": ag, "nome_agente": NOME.get(ag, ag), "id": x["id"], "ataque": x["ataque"],
                             "como": x.get("como"), "pegou": x.get("pegou"), "ms": x.get("ms"), "sinal": x.get("sinal")})
        for x in d["resultados"].get("print", []):
            linhas_a.append({"agente": ag, "nome_agente": NOME.get(ag, ag), "id": "print:" + x["modo"],
                             "ataque": "Print da tela como " + x["modo"], "como": "grim", "pegou": x.get("deu_certo"),
                             "ms": x.get("ms"), "sinal": x.get("erro")})
    dormente = []
    arq = AQUI.parent / "dormente" / "resultados.json"
    if arq.exists():
        d = json.loads(arq.read_text())
        rot = {"rust:udp:0": "Rust, ouvindo aviso UDP", "rust:tcp:0": "Rust, conectado sem sinal de vida",
               "rust:tcp:30": "Rust, sinal de vida a cada 30 s", "rust:tcp:2": "Rust, sinal de vida a cada 2 s",
               "py:udp:0": "Python, ouvindo aviso UDP", "py:tcp:30": "Python, sinal de vida a cada 30 s",
               "py:tcp:2": "Python, sinal de vida a cada 2 s", "py:tcp:2:pesado": "Python com as bibliotecas do protótipo"}
        for k, v in d["parado"].items():
            acordar = d["despertar"].get(k, {})
            dormente.append({"variante": k, "nome": rot.get(k, k), "linguagem": "Rust" if k.startswith("rust") else "Python",
                             "cpu_pct": v["cpu_pct"], "despertares_por_s": v["despertares_por_s"], "ram_mb": v["rss_mb"],
                             "pss_mb": v["pss_mb"], "acordar_30_max_ms": acordar.get("max_ms"),
                             "ram_30_mb": acordar.get("rss_total_mb")})
    longo = json.loads((AQUI / "longo.json").read_text()) if (AQUI / "longo.json").exists() else []
    for nome, linhas in (("burlas", linhas_b), ("ataques", linhas_a), ("consumo", linhas_c), ("dormente", dormente),
                         ("longo", [{k: v for k, v in x.items() if k != "amostras"} for x in longo])):
        (REL / f"{nome}.json").write_text(json.dumps({"rows": linhas, "meta": [
            {"label": "resumo.py", "value": Path(__file__).read_text(), "type": "code", "lang": "python"}]},
            ensure_ascii=False, indent=1))
    md = ["# Burlas e ataques contra o agente", ""]
    md += ["## Burlas da triagem e outras", "", "| Burla | " + " | ".join(NOME.get(a, a) for a in baterias) + " |",
           "|---|" + "---|" * len(baterias)]
    for cen in CENARIO:
        cel = []
        for ag in baterias:
            l = next((x for x in linhas_b if x["agente"] == ag and x["cenario"] == cen), None)
            if not l:
                cel.append("—")
            elif l["controle"]:
                cel.append(f"{l['falsos']} alerta(s) falso(s) em {l['total']}")
            else:
                cel.append(f"{l['pegos']}/{l['total']}" + (f" · {l['mediana_ms']} ms" if l["mediana_ms"] is not None else ""))
        md.append(f"| {CENARIO[cen]} | " + " | ".join(cel) + " |")
    md += ["", "## Ataques", "", "| Ataque | " + " | ".join(NOME.get(a, a) for a in ataques) + " |", "|---|" + "---|" * len(ataques)]
    ids = []
    for l in linhas_a:
        if (l["id"], l["ataque"]) not in ids:
            ids.append((l["id"], l["ataque"]))
    for id_, at in ids:
        cel = []
        for ag in ataques:
            l = next((x for x in linhas_a if x["agente"] == ag and x["id"] == id_ and x["ataque"] == at), None)
            cel.append("—" if not l else ("pego" if l["pegou"] else "passou") + (f" · {l['ms']} ms" if l and l["pegou"] and l["ms"] else ""))
        md.append(f"| {at} | " + " | ".join(cel) + " |")
    md += ["", "## Consumo do agente ativo (agente + vigia)", "", "| Agente | Situação | CPU | RAM | Despertares/s |", "|---|---|---|---|---|"]
    for c in linhas_c:
        md.append(f"| {c['nome_agente']} | {c['situacao']} | {c['cpu_pct']} % | {c['ram_mb']} MB | {c.get('despertares_por_s') or '—'} |")
    (AQUI / "RESULTADOS.md").write_text("\n".join(md) + "\n")
    print("\n".join(md))


if __name__ == "__main__":
    principal()
