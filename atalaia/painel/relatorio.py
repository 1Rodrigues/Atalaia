"""Relatório da avaliação em PDF e CSV.

Analogia: a ata da prova. O CSV é a planilha crua (abre no Excel ou no
LibreOffice); o PDF é a versão para arquivar ou anexar a um processo:
resumo por estudante, linha do tempo de cada máquina e, no fim, o
"lacre" — o resultado da conferência da cadeia de hash.
"""

from __future__ import annotations

import csv
import io
import time

from fpdf import FPDF

from .. import __version__
from .banco import Banco

ROTULO_GRAVIDADE = {"alerta": "ALERTA", "aviso": "Aviso", "info": "Info"}
COR_GRAVIDADE = {"alerta": (196, 43, 28), "aviso": (176, 108, 0), "info": (90, 98, 110)}


def _hora(ts: float | None, com_data: bool = False) -> str:
    if not ts:
        return "—"
    return time.strftime("%d/%m/%Y %H:%M:%S" if com_data else "%H:%M:%S", time.localtime(ts))


def _dados(banco: Banco, sessao_id: str, maquina_id: str | None):
    """Junta tudo que os dois formatos precisam: sessão, nomes e eventos."""
    sessao = banco.sessao(sessao_id)
    if sessao is None:
        raise KeyError("sessão não encontrada")
    participantes = banco.participantes(sessao_id)
    nomes = {m["id"]: (m.get("apelido") or m.get("hostname") or m["id"][:8])
             for m in banco.maquinas()}
    nomes["painel"] = "Painel"
    eventos = banco.eventos(sessao_id, maquina_id, limite=10_000_000)
    return sessao, participantes, nomes, eventos


INICIO_DE_FORMULA = ("=", "+", "-", "@", "\t", "\r")


def _celula(valor) -> str:
    """Texto seguro para planilha.

    Descrição, nome, hostname e usuário vêm da máquina do estudante: um
    título de janela "=HYPERLINK(...)" viraria fórmula no Excel. O apóstrofo
    na frente faz a planilha mostrar o texto como texto.
    """
    texto = "" if valor is None else str(valor)
    return "'" + texto if texto.startswith(INICIO_DE_FORMULA) else texto


def _descricao(evento: dict) -> str:
    """Descrição do evento, com a marca de entrega atrasada quando houver."""
    detalhes = evento.get("detalhes") if isinstance(evento.get("detalhes"), dict) else {}
    if detalhes.get("chegou_apos_fim"):
        return f"{evento['descricao']} [entregue após o fim da sessão]"
    return evento["descricao"]


def gerar_csv(banco: Banco, sessao_id: str, maquina_id: str | None = None) -> bytes:
    sessao, participantes, nomes, eventos = _dados(banco, sessao_id, maquina_id)
    saida = io.StringIO()
    escritor = csv.writer(saida, delimiter=";", lineterminator="\r\n")   # ";" abre direto no Excel pt-BR
    escritor.writerow(["ordem", "data", "hora", "maquina", "matricula", "estudante",
                       "usuario_so", "gravidade", "tipo", "descricao", "hash"])
    for evento in eventos:
        participante = participantes.get(evento["maquina_id"], {})
        momento = time.localtime(evento["ts"])
        escritor.writerow([
            evento["seq"], time.strftime("%d/%m/%Y", momento), time.strftime("%H:%M:%S", momento),
            *map(_celula, (nomes.get(evento["maquina_id"], evento["maquina_id"][:8]),
                           participante.get("matricula"), participante.get("nome"),
                           participante.get("usuario_so"), evento["gravidade"], evento["tipo"],
                           _descricao(evento))),
            evento["hash"]])
    return ("﻿" + saida.getvalue()).encode("utf-8")     # BOM: acentos certos no Excel


def _latin(texto) -> str:
    """As fontes embutidas do PDF só conhecem Latin-1; o resto vira '?'."""
    texto = str(texto).replace("—", "-").replace("–", "-").replace("…", "...")
    texto = texto.replace("“", '"').replace("”", '"').replace("’", "'")
    return texto.encode("latin-1", "replace").decode("latin-1")


class _Pdf(FPDF):
    def __init__(self, titulo_rodape: str):
        super().__init__(orientation="P", unit="mm", format="A4")
        self.titulo_rodape = titulo_rodape
        self.set_auto_page_break(True, margin=16)
        self.set_margins(15, 15, 15)

    def footer(self):
        self.set_y(-12)
        self.set_font("Helvetica", "", 8)
        self.set_text_color(120, 126, 136)
        self.cell(0, 5, _latin(f"{self.titulo_rodape}  ·  página {self.page_no()}/{{nb}}"), align="C")

    def texto(self, conteudo, tamanho=10, estilo="", cor=(26, 30, 36), altura=5.2):
        self.set_font("Helvetica", estilo, tamanho)
        self.set_text_color(*cor)
        self.multi_cell(0, altura, _latin(conteudo), new_x="LMARGIN", new_y="NEXT")

    def linha(self):
        self.set_draw_color(214, 218, 224)
        self.line(self.l_margin, self.get_y(), self.w - self.r_margin, self.get_y())
        self.ln(2.5)


def gerar_pdf(banco: Banco, sessao_id: str, maquina_id: str | None = None) -> bytes:
    sessao, participantes, nomes, eventos = _dados(banco, sessao_id, maquina_id)
    integridade = banco.verificar_integridade(sessao_id)
    pdf = _Pdf(f"Atalaia {__version__} - {sessao['nome']}")
    pdf.alias_nb_pages()
    pdf.add_page()

    # --- Cabeçalho -----------------------------------------------------------
    pdf.texto("Relatório de avaliação monitorada", 17, "B")
    pdf.texto("IFRN - Campus Pau dos Ferros  ·  gerado pelo Atalaia em " + _hora(time.time(), True),
              9, cor=(110, 116, 126))
    pdf.ln(3)
    pdf.linha()
    duracao = ((sessao["fim"] or time.time()) - sessao["inicio"]) / 60
    for rotulo, valor in (
            ("Avaliação", sessao["nome"]), ("Turma", sessao["turma"] or "—"),
            ("Professor(a)", sessao["professor"] or "—"),
            ("Início", _hora(sessao["inicio"], True)),
            ("Fim", _hora(sessao["fim"], True) if sessao["fim"] else "em andamento"),
            ("Duração", f"{duracao:.0f} min")):
        pdf.set_font("Helvetica", "B", 10)
        pdf.set_text_color(26, 30, 36)
        pdf.cell(32, 5.6, _latin(rotulo))
        pdf.set_font("Helvetica", "", 10)
        pdf.cell(0, 5.6, _latin(valor), new_x="LMARGIN", new_y="NEXT")
    pdf.ln(3)

    # --- Resumo por máquina --------------------------------------------------
    por_maquina: dict[str, list[dict]] = {}
    for evento in eventos:
        por_maquina.setdefault(evento["maquina_id"], []).append(evento)
    ordem = sorted((m for m in por_maquina if m != "painel"), key=lambda m: nomes.get(m, m))

    pdf.texto("Resumo por máquina", 12, "B")
    pdf.ln(1)
    larguras = (38, 58, 30, 18, 18, 18)
    pdf.set_font("Helvetica", "B", 8.5)
    pdf.set_fill_color(240, 242, 245)
    for largura, titulo in zip(larguras, ("Máquina", "Estudante", "Matrícula", "Alertas", "Avisos", "Quedas")):
        pdf.cell(largura, 6.5, _latin(titulo), border="B", fill=True)
    pdf.ln()
    pdf.set_font("Helvetica", "", 8.5)
    for maquina in ordem:
        lista = por_maquina[maquina]
        participante = participantes.get(maquina, {})
        alertas = sum(e["gravidade"] == "alerta" for e in lista)
        celulas = (nomes.get(maquina, maquina[:8]),
                   participante.get("nome") or participante.get("usuario_so") or "—",
                   participante.get("matricula") or "—", alertas,
                   sum(e["gravidade"] == "aviso" for e in lista),
                   sum(e["tipo"] == "desconectada" for e in lista))
        pdf.set_text_color(*(COR_GRAVIDADE["alerta"] if alertas else (26, 30, 36)))
        for largura, valor in zip(larguras, celulas):
            pdf.cell(largura, 6, _latin(str(valor)[:34]), border="B")
        pdf.ln()
    if not ordem:
        pdf.texto("Nenhuma ocorrência registrada em máquinas de estudantes.", 9, cor=(110, 116, 126))
    pdf.ln(5)

    # --- Linha do tempo de cada máquina --------------------------------------
    for maquina in ordem + (["painel"] if "painel" in por_maquina else []):
        participante = participantes.get(maquina, {})
        titulo = nomes.get(maquina, maquina[:8])
        if participante.get("nome") or participante.get("matricula"):
            titulo += f"  -  {participante.get('nome') or ''} ({participante.get('matricula') or 's/ matrícula'})"
        if pdf.get_y() > 250:
            pdf.add_page()
        pdf.texto(titulo, 11, "B")
        pdf.linha()
        for evento in por_maquina[maquina]:
            if pdf.get_y() > 272:
                pdf.add_page()
            cor = COR_GRAVIDADE[evento["gravidade"]]
            pdf.set_font("Helvetica", "", 8.5)
            pdf.set_text_color(90, 98, 110)
            pdf.cell(18, 4.8, _hora(evento["ts"]))
            pdf.set_font("Helvetica", "B", 8)
            pdf.set_text_color(*cor)
            pdf.cell(15, 4.8, _latin(ROTULO_GRAVIDADE[evento["gravidade"]]))
            pdf.set_font("Helvetica", "", 8.5)
            pdf.set_text_color(26, 30, 36)
            pdf.multi_cell(0, 4.8, _latin(_descricao(evento)), new_x="LMARGIN", new_y="NEXT")
        pdf.ln(4)

    # --- Lacre -----------------------------------------------------------------
    if pdf.get_y() > 240:
        pdf.add_page()
    pdf.texto("Integridade do registro", 12, "B")
    pdf.linha()
    situacao = ("ÍNTEGRO: nenhum evento foi alterado ou removido" if integridade["integro"]
                else f"VIOLADO a partir do evento de ordem {integridade['falha_em']}")
    pdf.texto(f"Eventos na sessão: {integridade['total']}   ·   Registro {situacao}.", 9.5,
              cor=(22, 122, 72) if integridade["integro"] else COR_GRAVIDADE["alerta"], estilo="B")
    pdf.texto(f"Hash final (SHA-256): {integridade['hash_final']}", 8, cor=(90, 98, 110))
    if integridade.get("lacre"):
        confere = "confere" if integridade["lacre_confere"] else "NÃO confere"
        pdf.texto(f"Lacre do encerramento: {integridade['lacre']} ({confere})", 8, cor=(90, 98, 110))
        if integridade["apos_lacre"]:
            pdf.texto(f"{integridade['apos_lacre']} evento(s) entregue(s) após o encerramento "
                      "(máquina sem rede no fim da prova), marcados na linha do tempo.", 8, cor=(90, 98, 110))
    pdf.ln(1)
    pdf.texto("Cada evento guarda o hash do anterior: alterar ou apagar uma linha quebra a cadeia, e a "
              "conferência aponta onde. A cadeia não usa segredo, então quem tiver acesso ao arquivo do "
              "banco poderia refazê-la inteira; por isso, a garantia vale comparando o lacre acima com o "
              "código mostrado ao professor no encerramento e guardado fora deste computador. O "
              "monitoramento ocorreu apenas entre o início e o fim desta sessão; não foram coletadas "
              "senhas, teclas digitadas nem conteúdo de mensagens.", 8, cor=(110, 116, 126), altura=4.2)
    if maquina_id:
        pdf.texto("Este relatório foi filtrado para uma única máquina; a verificação de integridade "
                  "considera a sessão inteira.", 8, cor=(110, 116, 126), altura=4.2)
    return bytes(pdf.output())
