"""Gera os diagramas de casos de uso (UML) de docs/casos-de-uso.md.

    python docs/diagramas/casos_de_uso.py        # grava docs/imagens/casos-de-uso-*.svg

O Mermaid não tem diagrama de casos de uso, e imitá-lo com fluxograma não segue a UML. Aqui cada
diagrama é descrito por posições fixas (atores, elipses, fronteira do subsistema), escolhidas para
nenhuma linha cruzar outra, e desenhado em SVG com a notação da UML 2:

- ator humano: boneco; ator que é outro sistema: retângulo com «sistema»;
- caso de uso: elipse dentro da fronteira do subsistema, com o nome dele no topo;
- associação: linha contínua, sem seta;
- «include» e «extend»: linha tracejada com seta aberta. O «include» aponta do caso base para o
  incluído; o «extend» aponta da extensão para o caso base.

Só usa a biblioteca padrão. Para mudar um diagrama, mexa nas coordenadas abaixo e rode de novo.
"""

from __future__ import annotations

import math
from dataclasses import dataclass, field
from pathlib import Path
from xml.sax.saxutils import escape

SAIDA = Path(__file__).resolve().parent.parent / "imagens"
FONTE = "Helvetica, Arial, sans-serif"
TRACO = "#222"


@dataclass
class Ator:
    nome: str
    x: float
    y: float
    sistema: bool = False


@dataclass
class Caso:
    id: str
    nome: str
    x: float
    y: float
    rx: float = 108
    ry: float = 34


@dataclass
class Diagrama:
    arquivo: str
    titulo: str
    largura: int
    altura: int
    fronteira: tuple[float, float, float, float]      # x, y, largura, altura
    atores: dict[str, Ator]
    casos: dict[str, Caso]
    associacoes: list[tuple[str, str]]                 # (ator, caso)
    relacoes: list[tuple[str, str, str]] = field(default_factory=list)   # (de, para, "include"|"extend")


# ------------------------------------------------------------------ geometria

def borda_elipse(c: Caso, px: float, py: float) -> tuple[float, float]:
    """Ponto da borda da elipse na direção do ponto (px, py)."""
    dx, dy = px - c.x, py - c.y
    escala = 1 / math.sqrt((dx / c.rx) ** 2 + (dy / c.ry) ** 2)
    return c.x + dx * escala, c.y + dy * escala


def ancora_ator(a: Ator, alvo_x: float) -> tuple[float, float]:
    """Onde a linha sai do ator: do lado voltado para o caso de uso."""
    lado = 1 if alvo_x > a.x else -1
    return (a.x + lado * 62, a.y) if a.sistema else (a.x + lado * 20, a.y - 12)


# ------------------------------------------------------------------ desenho

def texto(x, y, conteudo, tamanho=13, peso="normal", ancora="middle", cor=TRACO, italico=False):
    estilo = ' font-style="italic"' if italico else ""
    return (f'<text x="{x:.1f}" y="{y:.1f}" font-family="{FONTE}" font-size="{tamanho}" '
            f'font-weight="{peso}" text-anchor="{ancora}" fill="{cor}"{estilo}>{escape(conteudo)}</text>')


def quebrar(nome: str, limite: int = 22) -> list[str]:
    linhas, atual = [], ""
    for palavra in nome.split():
        if atual and len(atual) + 1 + len(palavra) > limite:
            linhas.append(atual)
            atual = palavra
        else:
            atual = f"{atual} {palavra}".strip()
    return linhas + [atual]


def desenhar_ator(a: Ator) -> list[str]:
    if a.sistema:
        x, y = a.x - 62, a.y - 28
        return [f'<rect x="{x}" y="{y}" width="124" height="56" fill="#fff" stroke="{TRACO}" stroke-width="1.4"/>',
                texto(a.x, a.y - 7, "«sistema»", 11, italico=True),
                texto(a.x, a.y + 12, a.nome, 13, "bold")]
    x, y = a.x, a.y
    corpo = [f'<circle cx="{x}" cy="{y - 38}" r="10" fill="#fff" stroke="{TRACO}" stroke-width="1.6"/>',
             f'<line x1="{x}" y1="{y - 28}" x2="{x}" y2="{y + 2}" stroke="{TRACO}" stroke-width="1.6"/>',
             f'<line x1="{x - 18}" y1="{y - 18}" x2="{x + 18}" y2="{y - 18}" stroke="{TRACO}" stroke-width="1.6"/>',
             f'<line x1="{x}" y1="{y + 2}" x2="{x - 14}" y2="{y + 24}" stroke="{TRACO}" stroke-width="1.6"/>',
             f'<line x1="{x}" y1="{y + 2}" x2="{x + 14}" y2="{y + 24}" stroke="{TRACO}" stroke-width="1.6"/>']
    for i, linha in enumerate(quebrar(a.nome, 16)):
        corpo.append(texto(x, y + 42 + i * 15, linha, 13, "bold"))
    return corpo


def desenhar_caso(c: Caso) -> list[str]:
    linhas = quebrar(c.nome)
    total = len(linhas) + 1
    topo = c.y - (total - 1) * 7.5 + 4
    saida = [f'<ellipse cx="{c.x}" cy="{c.y}" rx="{c.rx}" ry="{c.ry}" fill="#f4f6fb" stroke="{TRACO}" stroke-width="1.4"/>',
             texto(c.x, topo, c.id, 11, "bold", cor="#555")]
    saida += [texto(c.x, topo + 15 * (i + 1), linha, 13) for i, linha in enumerate(linhas)]
    return saida


def seta_aberta(x1, y1, x2, y2) -> str:
    angulo = math.atan2(y2 - y1, x2 - x1)
    pontas = [(x2 - 11 * math.cos(angulo + s * 0.45), y2 - 11 * math.sin(angulo + s * 0.45)) for s in (1, -1)]
    return (f'<polyline points="{pontas[0][0]:.1f},{pontas[0][1]:.1f} {x2:.1f},{y2:.1f} '
            f'{pontas[1][0]:.1f},{pontas[1][1]:.1f}" fill="none" stroke="{TRACO}" stroke-width="1.4"/>')


def desenhar(d: Diagrama) -> str:
    fx, fy, fl, fa = d.fronteira
    partes = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{d.largura}" height="{d.altura}" '
              f'viewBox="0 0 {d.largura} {d.altura}">',
              f'<title>{escape(d.titulo)}</title>',
              f'<rect width="{d.largura}" height="{d.altura}" fill="#fff"/>',
              f'<rect x="{fx}" y="{fy}" width="{fl}" height="{fa}" fill="none" stroke="{TRACO}" stroke-width="1.6"/>',
              texto(fx + fl / 2, fy + 22, d.titulo, 14, "bold")]
    for nome_ator, id_caso in d.associacoes:
        a, c = d.atores[nome_ator], d.casos[id_caso]
        x1, y1 = ancora_ator(a, c.x)
        x2, y2 = borda_elipse(c, x1, y1)
        partes.append(f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" stroke="{TRACO}" stroke-width="1.4"/>')
    for de, para, tipo in d.relacoes:
        a, b = d.casos[de], d.casos[para]
        x1, y1 = borda_elipse(a, b.x, b.y)
        x2, y2 = borda_elipse(b, a.x, a.y)
        partes.append(f'<line x1="{x1:.1f}" y1="{y1:.1f}" x2="{x2:.1f}" y2="{y2:.1f}" stroke="{TRACO}" '
                      f'stroke-width="1.4" stroke-dasharray="7 5"/>')
        partes.append(seta_aberta(x1, y1, x2, y2))
        # Rótulo ao lado da linha (do lado de cima), sem tapar o tracejado.
        mx, my = (x1 + x2) / 2, (y1 + y2) / 2
        comprimento = math.hypot(x2 - x1, y2 - y1) or 1
        nx, ny = (y2 - y1) / comprimento, -(x2 - x1) / comprimento
        if ny > 0:
            nx, ny = -nx, -ny
        partes.append(texto(mx + nx * 11, my + ny * 11 + 4, f"«{tipo}»", 12, italico=True))
    for c in d.casos.values():
        partes += desenhar_caso(c)
    for a in d.atores.values():
        partes += desenhar_ator(a)
    partes.append("</svg>")
    return "\n".join(partes) + "\n"


# ------------------------------------------------------------------ os quatro diagramas

DIAGRAMAS = [
    Diagrama(
        "casos-de-uso-1-preparacao.svg", "Atalaia: preparação e manutenção da sala", 800, 560,
        (190, 20, 580, 520),
        {"adm": Ator("Administrador de TI", 85, 202), "prof": Ator("Professor", 85, 452)},
        {"UC01": Caso("UC01", "Instalar o painel", 340, 90),
         "UC02": Caso("UC02", "Parear e instalar o agente", 340, 190),
         "UC21": Caso("UC21", "Desinstalar o agente", 340, 290),
         "UC03": Caso("UC03", "Descobrir o painel na rede", 640, 190, rx=118),
         "UC04": Caso("UC04", "Ajustar as regras", 340, 390),
         "UC20": Caso("UC20", "Remover máquina da sala", 340, 490)},
        [("adm", "UC01"), ("adm", "UC02"), ("adm", "UC21"), ("prof", "UC04"), ("prof", "UC20")],
        [("UC02", "UC03", "include")],
    ),
    Diagrama(
        "casos-de-uso-2-avaliacao.svg", "Atalaia: painel do professor durante a avaliação", 1060, 680,
        (190, 20, 660, 640),
        {"prof": Ator("Professor", 85, 302), "agente": Ator("Agente", 960, 412, sistema=True),
         "tempo": Ator("Relógio", 960, 612)},
        {"UC05": Caso("UC05", "Iniciar a avaliação", 360, 110),
         "UC09": Caso("UC09", "Acompanhar a sala em tempo real", 360, 230),
         "UC10": Caso("UC10", "Inspecionar uma máquina", 360, 350),
         "UC13": Caso("UC13", "Identificar estudante ou renomear máquina", 360, 470, rx=118, ry=38),
         "UC22": Caso("UC22", "Importar a lista da turma", 690, 95),
         "UC04": Caso("UC04", "Ajustar as regras", 690, 190),
         "UC11": Caso("UC11", "Capturar a tela", 690, 310),
         "UC12": Caso("UC12", "Listar programas abertos", 690, 400),
         "UC16": Caso("UC16", "Receber ocorrências do agente", 690, 500),
         "UC15": Caso("UC15", "Detectar máquina desconectada", 690, 600)},
        [("prof", "UC05"), ("prof", "UC09"), ("prof", "UC10"), ("prof", "UC13"),
         ("agente", "UC11"), ("agente", "UC12"), ("agente", "UC16"), ("tempo", "UC15")],
        [("UC22", "UC05", "extend"), ("UC04", "UC05", "extend"),
         ("UC11", "UC10", "extend"), ("UC12", "UC10", "extend")],
    ),
    Diagrama(
        "casos-de-uso-3-agente.svg", "Atalaia: agente na máquina do estudante", 960, 470,
        (190, 20, 580, 430),
        {"est": Ator("Estudante", 85, 170), "tempo": Ator("Relógio", 85, 390),
         "painel": Ator("Painel", 865, 380, sistema=True)},
        {"UC06": Caso("UC06", "Ser avisado e identificar-se", 340, 95),
         "UC07": Caso("UC07", "Detectar ocorrência", 340, 215),
         "UC08": Caso("UC08", "Encerrar programa não autorizado", 615, 215, rx=118),
         "UC14": Caso("UC14", "Detectar interrupção do agente", 340, 380),
         "UC16": Caso("UC16", "Entregar ocorrências retidas", 615, 380)},
        [("est", "UC06"), ("est", "UC07"), ("tempo", "UC14"), ("painel", "UC16")],
        [("UC08", "UC07", "extend")],
    ),
    Diagrama(
        "casos-de-uso-4-registro.svg", "Atalaia: encerramento e registro", 880, 420,
        (190, 20, 500, 380),
        {"prof": Ator("Professor", 85, 150), "coord": Ator("Coordenação", 85, 330),
         "tempo": Ator("Relógio", 785, 95)},
        {"UC17": Caso("UC17", "Encerrar a avaliação e lacrar o registro", 440, 95, rx=125, ry=38),
         "UC18": Caso("UC18", "Gerar relatório", 440, 205),
         "UC19": Caso("UC19", "Conferir a integridade do registro", 440, 320, rx=118)},
        [("prof", "UC17"), ("prof", "UC18"), ("prof", "UC19"), ("coord", "UC19"), ("tempo", "UC17")],
    ),
]


if __name__ == "__main__":
    SAIDA.mkdir(parents=True, exist_ok=True)
    for diagrama in DIAGRAMAS:
        (SAIDA / diagrama.arquivo).write_text(desenhar(diagrama), encoding="utf-8")
        print("gravado", SAIDA / diagrama.arquivo)
