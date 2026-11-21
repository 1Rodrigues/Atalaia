"""Regressões das brechas encontradas na revisão do painel (ver docs/relatorio-brechas.md).

Cada teste reproduz um ataque ou um defeito concreto — um agente adulterado
mandando valores fora do protocolo, um corpo de requisição quebrado, um
relatório com fórmula — e confere que o painel continua de pé e que o
registro continua íntegro.
"""

import asyncio
import contextlib
import json
import uuid

import aiohttp
import pytest

from atalaia.comum import pareamento, protocolo as P

from conftest import aguardar

ID_ATACANTE = "a" * 32


@contextlib.asynccontextmanager
async def agente_falso(painel, maquina_id=ID_ATACANTE, ola_extra=None, ola_bruto=None):
    """Agente pareado de verdade (conhece o token), mas que manda o que quiser."""
    central = painel.central
    async with aiohttp.ClientSession() as http:
        ws = await http.ws_connect(f"wss://127.0.0.1:{painel.porta_agentes}/agente",
                                   ssl=aiohttp.Fingerprint(bytes.fromhex(central.impressao)))
        desafio = await ws.receive_json()
        if ola_bruto is not None:
            await ws.send_str(ola_bruto)
        else:
            ola = {"t": "ola", "v": 1, "maquina_id": maquina_id, "hostname": "ATACANTE",
                   "assinatura": pareamento.assinar(central.token, f"{desafio['nonce']}|{maquina_id}")}
            ola.update(ola_extra or {})
            await ws.send_str(json.dumps(ola))
        yield ws
        await ws.close()


async def fechou(ws) -> bool:
    mensagem = await ws.receive(timeout=5)
    return mensagem.type in (aiohttp.WSMsgType.CLOSE, aiohttp.WSMsgType.CLOSING, aiohttp.WSMsgType.CLOSED)


def evento_cru(sessao_id, **campos):
    evento = {"id": uuid.uuid4().hex, "sessao_id": sessao_id, "ts": None, "tipo": "teste",
              "gravidade": P.ALERTA, "descricao": "evento de teste", "detalhes": {}}
    evento.update(campos)
    return evento


def serializavel(central):
    json.dumps(central.estado(), allow_nan=False)      # o mesmo que o JSON.parse do navegador exige


# --- 1, 2, 3: valores fora do protocolo vindos do agente --------------------------------

async def test_nan_e_infinito_na_hora_nao_entram_no_livro(painel):
    central = painel.central
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
        lote = [evento_cru(sessao["id"], ts=float("nan"), descricao="hora NaN"),
                evento_cru(sessao["id"], ts=float("inf"), descricao="hora infinita"),
                evento_cru(sessao["id"], ts=central.sessao["inicio"] + 1, descricao="detalhe NaN",
                           detalhes={"x": [1, float("nan")]})]
        await ws.send_str(json.dumps({"t": "eventos", "lote": lote}))    # json.dumps escreve NaN
        recibo = await ws.receive_json()
        assert set(recibo["ids"]) == {e["id"] for e in lote}             # saem da fila do agente...
    descricoes = {e["descricao"] for e in central.banco.eventos(sessao["id"])}
    assert not descricoes & {"hora NaN", "hora infinita", "detalhe NaN"}  # ...mas não são gravados
    assert central.banco.verificar_integridade(sessao["id"])["integro"]
    serializavel(central)


async def test_nan_no_resumo_e_no_usuario_nao_chega_a_tela(painel):
    central = painel.central
    async with agente_falso(painel, ola_extra={"usuario": ["lista"]}) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
        await ws.send_str('{"t": "sinal", "resumo": {"usuario": "aluno", "cpu": NaN}}')
        await ws.send_str('{"t": "sinal", "resumo": {"usuario": "aluno", "cpu": 3}}')
        await aguardar(lambda: central.maquinas[ID_ATACANTE].resumo.get("cpu") == 3)
        serializavel(central)


async def test_campos_que_nao_sao_texto_nao_derrubam_a_linha(painel):
    central = painel.central
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
        agora = central.sessao["inicio"] + 1
        lote = [evento_cru(sessao["id"], ts=agora, id=["lista"]),
                evento_cru(sessao["id"], ts=agora, tipo={"x": 1}),
                evento_cru(sessao["id"], ts=agora, detalhes="texto"),
                evento_cru(sessao["id"], ts=agora, gravidade=["alerta"]),
                evento_cru(sessao["id"], ts=agora, descricao="este vale")]
        await ws.send_json({"t": "eventos", "lote": lote})
        await ws.receive_json()
        for lixo in ("[1, 2, 3]", "42", '"texto"', '{"t": "eventos", "lote": {"a": 1}}',
                     '{"t": "identificacao", "matricula": ["x"], "nome": {"y": 1}}'):
            await ws.send_str(lixo)
        await ws.send_json({"t": "sinal", "resumo": {"usuario": "ainda vivo"}})
        await aguardar(lambda: central.maquinas[ID_ATACANTE].resumo.get("usuario") == "ainda vivo")
        assert central.maquinas[ID_ATACANTE].conectada
    assert [e["descricao"] for e in central.banco.eventos(sessao["id"])
            if e["tipo"] == "teste"] == ["este vale"]


@pytest.mark.parametrize("ola_bruto", ["[1, 2]", '"ola"', "NaN", "{quebrado"])
async def test_ola_que_nao_e_objeto_fecha_a_linha(painel, ola_bruto):
    async with agente_falso(painel, ola_bruto=ola_bruto) as ws:
        assert await fechou(ws)
    assert not painel.central.maquinas


@pytest.mark.parametrize("maquina_id", ["../../etc", "lab/07-xxxxxxxx", "curto", "a b c d e f g h"])
async def test_id_de_maquina_fora_do_formato_e_recusado(painel, maquina_id):
    async with agente_falso(painel, maquina_id=maquina_id) as ws:
        assert await fechou(ws)
    assert maquina_id not in painel.central.maquinas


# --- 13: um "resumo" estranho não pode impedir a prova ------------------------------------

@pytest.mark.parametrize("resumo", [["a", "b"], "texto", 7, {"usuario": ["x"]}, {"usuario": {"a": 1}}])
async def test_resumo_estranho_nao_impede_iniciar_a_sessao(painel, agente, resumo):
    central = painel.central
    await aguardar(lambda: any(m.conectada for m in central.maquinas.values()))
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
        await ws.send_json({"t": "sinal", "resumo": resumo})
        await ws.send_json({"t": "sinal", "resumo": resumo})
        await asyncio.sleep(0.2)
        sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
        assert central.sessao["id"] == sessao["id"]
        aviso = await ws.receive_json()
        assert aviso["t"] == "sessao" and aviso["estado"] == "iniciada"   # agentes foram avisados
    await aguardar(lambda: agente.sessao is not None)
    serializavel(central)


# --- 18: id da máquina nunca vira caminho de arquivo -------------------------------------

async def test_captura_nao_usa_o_id_da_maquina_no_nome_do_arquivo(painel, monkeypatch):
    central = painel.central
    await central.iniciar_sessao("Prova", "", "", 60, None)
    maquina_id = "lab_07-" + "b" * 20
    async with agente_falso(painel, maquina_id=maquina_id) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"

        async def responder():
            while True:
                pedido = await ws.receive_json()
                if pedido.get("t") == "comando":
                    await ws.send_json({"t": "resposta", "id": pedido["id"], "ok": True,
                                        "imagem": "/9j/4AAQSkZJRg=="})
        tarefa = asyncio.ensure_future(responder())
        resultado = await central.capturar_tela(maquina_id)
        tarefa.cancel()
    arquivo = central.banco.captura(resultado["captura"])["arquivo"]
    assert maquina_id not in arquivo


# --- 12: "detalhes" grande não pode corromper a sessão -----------------------------------

async def test_detalhes_grande_nao_corrompe_a_sessao_nem_o_reinicio(painel, tmp_path):
    from atalaia.painel.central import Central
    central = painel.central
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    grande = P.novo_evento("linha_de_comando", P.AVISO, "linha de comando enorme",
                           {"lista": ["a" * 50] * 100}, sessao["id"])
    await central._gravar(grande, "painel")
    eventos = central.banco.eventos(sessao["id"])                 # antes: JSONDecodeError
    gravado = next(e for e in eventos if e["tipo"] == "linha_de_comando")
    assert gravado["detalhes"]["truncado"] and gravado["detalhes"]["tamanho"] > 4000
    assert central.banco.verificar_integridade(sessao["id"])["integro"]
    serializavel(central)
    # O painel volta a subir com a sessão ainda ativa (antes, _recontar quebrava no __init__).
    assert Central(painel.pasta).sessao["id"] == sessao["id"]


async def test_linha_antiga_gravada_cortada_e_lida_sem_quebrar(painel):
    central = painel.central
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    central.banco.db.execute(                     # como o código antigo gravava: JSON pela metade
        "INSERT INTO eventos (id, sessao_id, maquina_id, ts, ts_recebido, tipo, gravidade, descricao, "
        "detalhes, hash_anterior, hash) VALUES (?,?,?,?,?,?,?,?,?,?,?)",
        (uuid.uuid4().hex, sessao["id"], "painel", 1.0, 1.0, "antigo", "info", "linha antiga",
         '{"lista": ["aaaa', "x", "y"))
    central.banco.db.commit()
    antigo = next(e for e in central.banco.eventos(sessao["id"]) if e["tipo"] == "antigo")
    assert "_ilegivel" in antigo["detalhes"]
    serializavel(central)


# --- 14 e 10: sessões encerradas não aceitam eventos de qualquer um ----------------------

async def _sessao_de_ontem(central, maquina_id=None):
    sessao = await central.iniciar_sessao("Prova de ontem", "", "", 60, None)
    if maquina_id:
        central.banco.identificar(sessao["id"], maquina_id, usuario_so="aluno")
    encerrada = await central.encerrar_sessao()
    return encerrada


async def test_evento_injetado_em_sessao_encerrada_e_recusado(painel, monkeypatch):
    central = painel.central
    ontem = await _sessao_de_ontem(central)
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
        # Mesmo dentro do prazo de entrega, quem não estava na prova não escreve nela.
        falso = evento_cru(ontem["id"], ts=ontem["inicio"] + 1, descricao="alerta forjado")
        await ws.send_json({"t": "eventos", "lote": [falso]})
        await ws.receive_json()
    assert not any(e["descricao"] == "alerta forjado" for e in central.banco.eventos(ontem["id"]))


async def test_entrega_atrasada_vale_so_no_prazo_e_fica_marcada(painel, monkeypatch):
    central = painel.central
    ontem = await _sessao_de_ontem(central, maquina_id=ID_ATACANTE)
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
        atrasado = evento_cru(ontem["id"], ts=ontem["fim"] - 1, descricao="estava sem rede")
        await ws.send_json({"t": "eventos", "lote": [atrasado]})
        await ws.receive_json()
        gravado = next(e for e in central.banco.eventos(ontem["id"]) if e["descricao"] == "estava sem rede")
        assert gravado["detalhes"]["chegou_apos_fim"] is True
        assert central.banco.verificar_integridade(ontem["id"])["integro"]

        monkeypatch.setattr(P, "PRAZO_ENTREGA_POS_FIM", -1.0)      # prazo esgotado
        tarde = evento_cru(ontem["id"], ts=ontem["fim"] - 1, descricao="tarde demais")
        await ws.send_json({"t": "eventos", "lote": [tarde]})
        await ws.receive_json()
    assert not any(e["descricao"] == "tarde demais" for e in central.banco.eventos(ontem["id"]))
    from atalaia.painel import relatorio
    assert "entregue após o fim" in relatorio.gerar_csv(central.banco, ontem["id"]).decode("utf-8")


async def test_ids_de_sessao_inventados_nao_ocupam_memoria(painel):
    central = painel.central
    await central.iniciar_sessao("Prova", "", "", 60, None)
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
        lote = [evento_cru(uuid.uuid4().hex, ts=1.0) for _ in range(200)]
        lote += [evento_cru("x" * 60, ts=1.0) for _ in range(50)]
        await ws.send_json({"t": "eventos", "lote": lote})
        await ws.receive_json()
    assert len(central._janelas_sessao) == 0


# --- 15: sessões grandes continuam mostrando o que é novo ---------------------------------

async def test_estado_e_recontagem_com_mais_de_5000_eventos(painel):
    from atalaia.painel.central import Central
    central = painel.central
    sessao = await central.iniciar_sessao("Prova longa", "", "", 60, None)
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
    for n in range(5100):
        evento = P.novo_evento("teste", P.ALERTA if n % 10 == 0 else P.INFO, f"ev{n}", sessao_id=sessao["id"])
        central.banco.gravar_evento(evento, ID_ATACANTE)
    estado = central.estado()
    assert estado["eventos"][-1]["descricao"] == "ev5099" and len(estado["eventos"]) == 400

    retomada = Central(painel.pasta)                               # painel reiniciado no meio da prova
    maquina = retomada.maquinas[ID_ATACANTE]
    assert maquina.alertas == 511 and maquina.alertas_pendentes == 511    # 510 + a queda do agente
    assert maquina.ultimo_evento["descricao"] == "ev5099"
    assert maquina.ultimo_alerta["descricao"] == "ev5090"
