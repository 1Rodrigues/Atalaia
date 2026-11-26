"""A tela do professor num navegador de verdade (Chromium sem janela, via Playwright).

Pula sozinho quando o Playwright ou o navegador não estão instalados:
    pip install playwright && python -m playwright install chromium

Cobre o que só aparece na tela: duplo clique, Esc e Enter nas janelas, o
estado "Aguarde..." durante um pedido lento e a aba aberta resistindo a um
agente que manda NaN.
"""

import asyncio
import json
import uuid

import pytest

pytest.importorskip("playwright")
from playwright.async_api import Error as ErroPlaywright, async_playwright  # noqa: E402

from atalaia.comum import protocolo as P  # noqa: E402

from conftest import aguardar  # noqa: E402
from test_brechas import ID_ATACANTE, agente_falso, evento_cru  # noqa: E402


@pytest.fixture
async def pagina(painel):
    async with async_playwright() as p:
        try:
            navegador = await p.chromium.launch()
        except ErroPlaywright as erro:
            pytest.skip(f"Chromium do Playwright indisponível: {erro}")
        pagina = await navegador.new_page(viewport={"width": 1280, "height": 800})
        pagina.erros = []
        pagina.on("pageerror", lambda erro: pagina.erros.append(str(erro)))
        await pagina.goto(f"http://127.0.0.1:{painel.porta_interface}/")
        await pagina.wait_for_selector("#barra-status .status-bar-field")
        yield pagina
        await navegador.close()


async def test_duplo_clique_no_iniciar_cria_uma_sessao_so(painel, pagina):
    await pagina.click("#btn-sessao")
    await pagina.fill("input[placeholder^='ex.: Prova']", "Prova pela tela")
    await pagina.get_by_role("button", name="Iniciar", exact=True).dblclick()
    await aguardar(lambda: painel.central.sessao is not None)
    await asyncio.sleep(0.5)
    assert len(painel.central.banco.sessoes()) == 1
    assert await pagina.locator(".fundo-janela").count() == 0
    assert not pagina.erros


async def test_enter_inicia_e_esc_fecha(painel, pagina):
    await pagina.click("#btn-sessao")
    await pagina.fill("input[placeholder^='ex.: Prova']", "Prova pelo teclado")
    await pagina.press("input[placeholder^='ex.: Prova']", "Enter")
    await aguardar(lambda: painel.central.sessao is not None)
    await pagina.click("#btn-regras")
    assert await pagina.locator(".fundo-janela").count() == 1
    await pagina.evaluate("document.activeElement.blur()")       # foco perdido (como após um redesenho)
    await pagina.keyboard.press("Escape")
    assert await pagina.locator(".fundo-janela").count() == 0


async def test_pedido_lento_mostra_aguarde_e_nao_duplica(painel, pagina):
    central = painel.central
    await central.iniciar_sessao("Prova", "", "", 60, None)
    pedidos = []
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"

        async def responder_devagar():
            while True:
                pedido = await ws.receive_json()
                if pedido.get("t") == "comando":
                    pedidos.append(pedido)
                    await asyncio.sleep(1.5)
                    await ws.send_json({"t": "resposta", "id": pedido["id"], "ok": True,
                                        "processos": [{"nome": "code", "n": 2}]})
        tarefa = asyncio.ensure_future(responder_devagar())
        await pagina.locator(".maquina").first.click()
        botao = pagina.get_by_role("button", name="Programas abertos")
        await botao.click()
        await pagina.wait_for_selector("button[aria-busy='true']")
        # A janela é redesenhada a cada novidade; o botão continua travado.
        await ws.send_json({"t": "sinal", "resumo": {"usuario": "outro"}})
        await asyncio.sleep(0.3)
        assert await pagina.locator("button[aria-busy='true']").is_disabled()
        await pagina.locator("button[aria-busy='true']").click(force=True)
        await pagina.wait_for_selector("text=code ×2")
        tarefa.cancel()
    assert len(pedidos) == 1
    await pagina.keyboard.press("Escape")                         # Esc fecha mesmo após redesenho
    assert await pagina.locator(".fundo-janela").count() == 0
    assert not pagina.erros


async def test_aba_aberta_sobrevive_a_agente_que_manda_nan(painel, pagina):
    central = painel.central
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
        await ws.send_str(json.dumps({"t": "eventos", "lote": [
            evento_cru(sessao["id"], ts=float("nan"), descricao="hora NaN"),
            evento_cru(sessao["id"], ts=central.sessao["inicio"] + 1, descricao="alerta de verdade")]}))
        await ws.receive_json()
        await ws.send_str('{"t": "sinal", "resumo": {"cpu": NaN}}')
        await pagina.wait_for_selector("text=alerta de verdade")
    await pagina.reload()
    await pagina.wait_for_selector("text=alerta de verdade")
    assert not pagina.erros


async def test_encerrar_mostra_o_lacre(painel, pagina):
    await painel.central.iniciar_sessao("Prova", "", "", 60, None)
    await pagina.wait_for_selector("text=Encerrar avaliação")
    await pagina.click("#btn-sessao")
    await pagina.get_by_role("button", name="Encerrar", exact=True).click()
    await pagina.wait_for_selector("text=Avaliação encerrada")
    sessao = painel.central.banco.sessoes()[0]
    assert await pagina.locator(f"text={sessao['hash_final']}").count() == 1
    assert not pagina.erros
