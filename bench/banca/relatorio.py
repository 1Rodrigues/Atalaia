"""Monta o ``RESULTADOS.md`` da banca a partir do ``resultados.json``.

    python bench/banca/relatorio.py bench/banca/resultados.json > bench/banca/RESULTADOS.md
"""

from __future__ import annotations

import json
import sys

ROTULO_GRUPO = {
    "triagem": "Triagem da comissão (item 8.2.2 do edital)",
    "controle": "Controles negativos (não pode alertar)",
    "robustez": "Robustez: encerrar, pausar e contornar o agente",
    "ide": "Plugins de IA em IDEs",
    "navegador": "Navegador: sites, extensões e truques de rede",
    "ia-local": "IA rodando na própria máquina",
    "portatil": "Programas portáteis",
    "dispositivos": "Dispositivos, rede e sessão",
    "fila": "Fila em disco e sessão",
    "professor": "Ações do professor pela central: pausa, encerrar programa, captura e abas",
}
MARCA = {"aprovado": "✅ aprovado", "reprovado": "❌ reprovado", "pulado": "⏭ não rodou",
         "erro": "⚠ erro", "não rodou": "⏭ não rodou"}


def tempo(ms) -> str:
    if ms is None:
        return "—"
    return f"{ms / 1000:.1f} s" if ms >= 1000 else f"{ms:.0f} ms"


def celula(texto: str) -> str:
    return str(texto or "").replace("|", "\\|").replace("\n", " ")


def montar(dados: dict) -> str:
    ambiente, casos = dados["ambiente"], dados["casos"]
    rodaram = [c for c in casos if c["situacao"] in ("aprovado", "reprovado", "erro")]
    aprovados = [c for c in rodaram if c["situacao"] == "aprovado"]
    deteccoes = [c for c in rodaram if not c["controle"]]
    controles = [c for c in rodaram if c["controle"]]
    pulados = [c for c in casos if c["situacao"] in ("pulado", "não rodou")]
    linhas = [
        "# Banca simulada — resultados",
        "",
        "> Arquivo gerado por `bench/banca/banca.py`. Não edite à mão.",
        "",
        f"- **Sistema:** {ambiente['sistema']} · {ambiente['nucleos']} núcleos · {ambiente['maquina']}",
        f"- **Onde rodou:** {ambiente['onde']}" + (f" (commit `{ambiente['commit']}`)" if ambiente.get("commit") else ""),
        f"- **Quando:** {ambiente['quando']}",
        f"- **Agente:** {ambiente['agente'] or '?'}",
        f"- **Central:** {ambiente.get('painel', 'painel Python (atalaia/painel)')}",
        "- **Aluno:** " + ("conta local comum, fora do grupo Administradores" if ambiente["sistema"].lower().startswith("windows")
                           else "o próprio usuário que rodou a banca, numa casa temporária"),
    ]
    if not ambiente["sistema"].lower().startswith("windows"):
        linhas += ["", "> ⚠ **Rodada em modo de desenvolvimento (não é Windows).** O agente rodou em primeiro plano,",
                   "> sem serviço, sem ETW e sem auxiliar. Serve para testar a banca e o núcleo portátil;",
                   "> **não comprova** o agente para Windows. Os casos que dependem do Windows não rodaram."]
    linhas += [
        "",
        "## Resumo",
        "",
        f"- Tentativas de burla detectadas: **{sum(c['situacao'] == 'aprovado' for c in deteccoes)}/{len(deteccoes)}**",
        f"- Controles negativos sem alerta falso: **{sum(c['situacao'] == 'aprovado' for c in controles)}/{len(controles)}**",
        f"- Não rodaram neste ambiente: {len(pulados)}",
    ]
    tempos = sorted(c["ms"] for c in aprovados if c["ms"] is not None and not c["controle"])
    if tempos:
        linhas.append(f"- Tempo até o alerta chegar ao painel: mediana {tempo(tempos[len(tempos) // 2])}, "
                      f"pior caso {tempo(tempos[-1])}")
    if dados.get("erro_geral"):
        linhas += ["", "**A rodada foi interrompida por um erro:**", "", "```",
                   dados["erro_geral"].strip()[-1500:], "```"]

    grupos: dict[str, list] = {}
    for c in casos:
        grupos.setdefault(c["grupo"], []).append(c)
    for grupo, itens in grupos.items():
        linhas += ["", f"## {ROTULO_GRUPO.get(grupo, grupo)}", "",
                   "| # | Tentativa | Esperado | Resultado | Tempo até o painel | Observação |",
                   "|---|---|---|---|---|---|"]
        for c in itens:
            linhas.append(f"| {c['codigo']} | {celula(c['nome'])} | {celula(c['esperado'])} | "
                          f"{MARCA.get(c['situacao'], c['situacao'])} | {tempo(c['ms'])} | "
                          f"{celula(c['nota'])} |")

    if dados.get("consumo"):
        linhas += ["", "## Consumo do agente (núcleo + vigia + auxiliar)", "",
                   "| Situação | Duração | CPU (um núcleo) | CPU (máquina inteira) | RAM |",
                   "|---|---|---|---|---|"]
        for rotulo, c in dados["consumo"].items():
            linhas.append(f"| {rotulo} | {c['segundos']:.0f} s | {c['cpu_um_nucleo_pct']:.2f} % | "
                          f"{c['cpu_maquina_pct']:.2f} % | {c['ram_mb']:.1f} MB |")
    if pulados:
        linhas += ["", "## O que não foi comprovado nesta rodada", ""]
        linhas += [f"- **{c['codigo']}** {c['nome']}: {c['nota'] or 'não rodou'}" for c in pulados]
    return "\n".join(linhas) + "\n"


if __name__ == "__main__":
    print(montar(json.loads(open(sys.argv[1], encoding="utf-8").read())), end="")
