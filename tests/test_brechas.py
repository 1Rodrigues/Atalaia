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


# --- 16: relatório grande não pode parar a escuta dos agentes ----------------------------

async def test_relatorio_lento_nao_gera_falsa_queda(painel, agente, monkeypatch):
    import time as relogio
    from atalaia.painel import relatorio
    monkeypatch.setattr(P, "LIMITE_SEM_SINAL", 3.0)          # o agente sinaliza a cada 2 s
    central = painel.central
    await aguardar(lambda: any(m.conectada for m in central.maquinas.values()))
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    original = relatorio.gerar_csv

    def lento(*args, **kwargs):
        relogio.sleep(5)                         # bem mais que o limite sem sinal
        return original(*args, **kwargs)
    monkeypatch.setattr(relatorio, "gerar_csv", lento)
    async with aiohttp.ClientSession() as http:
        async with http.get(f"http://127.0.0.1:{painel.porta_interface}"
                            f"/api/sessoes/{sessao['id']}/relatorio.csv") as r:
            assert r.status == 200
    assert not any(e["tipo"] == "desconectada" for e in central.banco.eventos(sessao["id"]))


# --- 6: planilha e nome de arquivo --------------------------------------------------------

async def test_csv_neutraliza_formulas_vindas_do_estudante(painel):
    from atalaia.painel import relatorio
    central = painel.central
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    central.banco.identificar(sessao["id"], ID_ATACANTE, matricula="+5511", nome="@SOMA(A1)",
                              usuario_so="-aluno")
    for descricao in ('=HYPERLINK("http://mal.example","ver")', "\t=1+1", "título comum"):
        central.banco.gravar_evento(P.novo_evento("janela", P.ALERTA, descricao, sessao_id=sessao["id"]),
                                    ID_ATACANTE)
    texto = relatorio.gerar_csv(central.banco, sessao["id"]).decode("utf-8-sig")
    for celula in (c for linha in texto.splitlines()[1:] for c in linha.split(";")):
        assert not celula.strip('"').startswith(("=", "+", "-", "@", "\t")), celula
    assert "'=HYPERLINK" in texto and "título comum" in texto


async def test_nome_do_arquivo_baixado_nao_carrega_lixo(painel):
    sessao = await painel.central.iniciar_sessao("Prova", "", "", 60, None)
    base = f"http://127.0.0.1:{painel.porta_interface}"
    async with aiohttp.ClientSession() as http:
        async with http.get(f"{base}/api/sessoes/{sessao['id']}/relatorio.csv",
                            params={"maquina": 'a"; x=1\\..'}) as r:
            assert r.status == 200
            assert r.headers["Content-Disposition"] == f'attachment; filename="atalaia-{sessao["id"][:8]}-ax1.csv"'


# --- 4: corpo inválido na API é 400, não 500 ----------------------------------------------

@pytest.mark.parametrize("metodo,caminho", [
    ("POST", "/api/sessao/iniciar"), ("PUT", "/api/politica"),
    ("POST", "/api/maquinas/{m}/identificar"), ("POST", "/api/maquinas/{m}/apelido")])
@pytest.mark.parametrize("corpo", ["{quebrado", "[1, 2]", '"texto"', "null"])
async def test_api_com_corpo_invalido_responde_400(painel, metodo, caminho, corpo):
    central = painel.central
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
        await central.iniciar_sessao("Prova", "", "", 60, None) if "maquinas" in caminho else None
        url = f"http://127.0.0.1:{painel.porta_interface}{caminho.format(m=ID_ATACANTE)}"
        async with aiohttp.ClientSession() as http:
            async with http.request(metodo, url, data=corpo, headers={"X-Atalaia": "1",
                                                                     "Content-Type": "application/json"}) as r:
                assert r.status == 400
                assert "erro" in await r.json()


async def test_duracao_invalida_tem_mensagem_propria(painel):
    async with aiohttp.ClientSession() as http:
        async with http.post(f"http://127.0.0.1:{painel.porta_interface}/api/sessao/iniciar",
                             json={"nome": "Prova", "duracao_min": "duas horas"},
                             headers={"X-Atalaia": "1"}) as r:
            assert r.status == 400 and "duração inválida" in (await r.json())["erro"]
    assert painel.central.sessao is None


@pytest.mark.parametrize("politica", [
    {"processos": "chatgpt"}, {"dominios": ["a.com"]}, {"extensoes": "x"},
    {"dominios_liberados": "docs.python.org"}, {"palavras_janela": {"a": 1}}, ["lixo"], "lixo"])
def test_politica_lixo_cai_no_padrao(politica):
    from atalaia.comum.listas import normalizar_politica, politica_padrao
    normalizada = normalizar_politica(politica)
    padrao = politica_padrao()
    for chave in ("processos", "dominios", "extensoes", "dominios_liberados", "palavras_janela"):
        assert normalizada[chave] == padrao[chave]


# --- 5: captura com imagem que não é JPEG -------------------------------------------------

@pytest.mark.parametrize("resposta", [{"ok": True}, {"ok": True, "imagem": "%%%não é base64%%%"},
                                      {"ok": True, "imagem": "PGh0bWw+"}, {"ok": True, "imagem": ["x"]}])
async def test_captura_invalida_responde_ok_falso(painel, resposta):
    central = painel.central
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"

        async def responder():
            while True:
                pedido = await ws.receive_json()
                if pedido.get("t") == "comando":
                    await ws.send_json({"t": "resposta", "id": pedido["id"], **resposta})
        tarefa = asyncio.ensure_future(responder())
        resultado = await central.capturar_tela(ID_ATACANTE)
        tarefa.cancel()
    assert resultado["ok"] is False
    assert any("falhou" in e["descricao"] for e in central.banco.eventos(sessao["id"]))


# --- 8: remover máquina conectada ---------------------------------------------------------

async def test_remover_maquina_conectada_nao_gera_alerta_nem_fantasma(painel):
    central = painel.central
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    difundidas = []
    original = central.difundir

    async def espiar(mensagem):
        difundidas.append(mensagem)
        await original(mensagem)
    central.difundir = espiar
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
        difundidas.clear()                       # só interessa o que vem depois da remoção
        await central.esquecer(ID_ATACANTE)
        mensagem = await ws.receive(timeout=5)
        assert mensagem.type == aiohttp.WSMsgType.CLOSE and mensagem.data == 4410
    await asyncio.sleep(0.2)
    assert ID_ATACANTE not in central.maquinas
    assert not any(e["tipo"] == "desconectada" for e in central.banco.eventos(sessao["id"]))
    assert not any(m.get("t") == "maquina" and m["maquina"]["id"] == ID_ATACANTE for m in difundidas)


# --- 9: a ronda não morre -----------------------------------------------------------------

async def test_ronda_sobrevive_a_uma_falha(painel, monkeypatch):
    monkeypatch.setattr(P, "LIMITE_SEM_SINAL", 1.0)
    central = painel.central
    original, falhas = central._marcar_desconectada, []

    async def falha_uma_vez(maquina, descricao):
        if not falhas:
            falhas.append(1)
            raise RuntimeError("falha simulada")
        await original(maquina, descricao)
    monkeypatch.setattr(central, "_marcar_desconectada", falha_uma_vez)
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
        await aguardar(lambda: any(e["tipo"] == "desconectada" for e in central.banco.eventos(sessao["id"])))
    assert falhas and not painel._ronda.done()


async def test_ronda_e_religada_se_a_tarefa_morrer(painel):
    primeira = painel._ronda
    painel.central.vigiar_sinais = _ronda_que_morre(painel.central.vigiar_sinais)
    primeira.cancel()
    await asyncio.sleep(0)
    # cancelamento manual não religa (é assim que o painel desliga) ...
    assert painel._ronda is primeira
    # ... mas uma morte por erro religa.
    painel._ligar_ronda()
    morta = painel._ronda
    await aguardar(lambda: painel._ronda is not morta and not painel._ronda.done())


def _ronda_que_morre(original):
    chamadas = []

    async def ronda():
        if not chamadas:
            chamadas.append(1)
            raise RuntimeError("ronda caiu")
        await original()
    return ronda


# --- 11: integridade de sessão que não existe ---------------------------------------------

async def test_integridade_de_sessao_inexistente_e_404(painel):
    async with aiohttp.ClientSession() as http:
        async with http.get(f"http://127.0.0.1:{painel.porta_interface}/api/sessoes/{'0' * 32}/integridade") as r:
            assert r.status == 404


# --- 17: avalanche de eventos e de identificações -----------------------------------------

async def test_rajada_de_eventos_fica_no_teto_e_gera_um_aviso(painel):
    from atalaia.painel import central as modulo
    central = painel.central
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    agora = central.sessao["inicio"] + 1
    confirmados = 0
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
        for _ in range(4):
            lote = [evento_cru(sessao["id"], ts=agora, gravidade=P.INFO) for _ in range(500)]
            await ws.send_json({"t": "eventos", "lote": lote})
            confirmados += len((await ws.receive_json())["ids"])
    gravados = [e for e in central.banco.eventos(sessao["id"]) if e["tipo"] == "teste"]
    teto = modulo.RAJADA_EVENTOS + 100            # rajada + o que reabastece durante o teste
    assert len(gravados) == confirmados <= teto   # o excedente não é confirmado (fica no agente)
    assert sum(e["tipo"] == "excesso_eventos" for e in central.banco.eventos(sessao["id"])) == 1


async def test_identificacao_em_rajada_vale_uma_vez(painel):
    central = painel.central
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
        for n in range(50):
            await ws.send_json({"t": "identificacao", "matricula": f"2023{n:06d}", "nome": "x"})
        await ws.send_json({"t": "sinal", "resumo": {"usuario": "fim"}})
        await aguardar(lambda: central.maquinas[ID_ATACANTE].resumo.get("usuario") == "fim")
    assert sum(e["tipo"] == "identificacao" for e in central.banco.eventos(sessao["id"])) == 1


# --- 19: conexões que não se identificam ---------------------------------------------------

async def test_conexoes_ociosas_do_mesmo_ip_sao_limitadas(painel):
    from atalaia.painel import central as modulo
    impressao = aiohttp.Fingerprint(bytes.fromhex(painel.central.impressao))
    url = f"wss://127.0.0.1:{painel.porta_agentes}/agente"
    async with aiohttp.ClientSession() as http:
        ociosas = [await http.ws_connect(url, ssl=impressao) for _ in range(modulo.PENDENTES_POR_IP)]
        with pytest.raises(aiohttp.WSServerHandshakeError) as recusa:
            await http.ws_connect(url, ssl=impressao)
        assert recusa.value.status == 503
        # Quem fica calado é derrubado no prazo do "ola", e a vaga volta.
        for ws in ociosas:
            assert (await ws.receive_json())["t"] == "desafio"
            assert await fechou(ws)
        await aguardar(lambda: not painel.central._pendentes_ip)
        ws = await http.ws_connect(url, ssl=impressao)
        await ws.close()


async def test_mensagem_acima_do_limite_derruba_so_quem_mandou(painel):
    """12 MB por mensagem permitiam esgotar a memória do computador do professor."""
    central = painel.central
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
        # O servidor pode fechar a conexão enquanto o cliente ainda escreve.
        with contextlib.suppress(ConnectionError):
            await ws.send_str(json.dumps({"t": "sinal", "resumo": {"x": "a" * (5 * 1024 * 1024)}}))
        assert await fechou(ws)
    await aguardar(lambda: not central.maquinas[ID_ATACANTE].conectada)


# --- 7: só o auxiliar de verdade fala com o núcleo ----------------------------------------

@pytest.mark.parametrize("linha,esperado", [
    (["python", "-m", "atalaia.agente", "auxiliar"], True),
    (["python", "-m", "atalaia.agente.auxiliar"], True),
    (["python", "/usr/bin/atalaia-agente", "auxiliar"], True),
    (["python", "/tmp/atalaia.py"], False),                                 # nome parecido
    (["python", "-m", "pytest", "/home/x/.local/share/atalaia-cross/t.py"], False),  # caminho com "atalaia"
    (["python", "-m", "atalaia.agente", "nucleo"], False),
    (["python", "-c", "import atalaia; print('auxiliar')"], False),
])
def test_linha_de_comando_do_auxiliar(linha, esperado):
    from atalaia.agente.ponte import _invoca_auxiliar
    assert _invoca_auxiliar(linha) is esperado


def test_outro_interpretador_nao_vale_como_auxiliar(monkeypatch):
    from atalaia.agente import ponte

    class Processo:
        def exe(self):
            return "/usr/bin/outro-python"

        def cmdline(self):
            return ["python", "-m", "atalaia.agente", "auxiliar"]
    assert ponte.par_legitimo(Processo()) is False


async def test_auxiliar_que_nao_da_para_conferir_e_recusado(painel, pasta_agente, monkeypatch):
    from atalaia.agente import local
    from atalaia.agente.nucleo import Nucleo
    from conftest import DetectorDeTeste, porta_livre
    monkeypatch.setattr("atalaia.agente.ponte.par_legitimo", lambda processo: None)
    central = painel.central
    porta = porta_livre()
    nucleo = Nucleo(local.configurar(central.codigo_pareamento(), painel="127.0.0.1"),
                    detectores=[DetectorDeTeste()], porta_auxiliar=porta, com_vigia=False)
    tarefa = asyncio.ensure_future(nucleo.rodar())
    await aguardar(lambda: central.maquinas and next(iter(central.maquinas.values())).conectada)
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    await aguardar(lambda: nucleo.sessao is not None)
    leitor, escritor = await asyncio.open_connection("127.0.0.1", porta)
    assert await asyncio.wait_for(leitor.read(), 5) == b""
    await aguardar(lambda: any(e["tipo"] == "auxiliar_nao_conferido" for e in central.banco.eventos(sessao["id"])))
    assert not nucleo.auxiliar.conectado
    escritor.close()
    nucleo.parar()
    await asyncio.wait_for(tarefa, 10)


# --- 20: uma máquina se passando por outra não passa em silêncio --------------------------

async def test_conexao_substituida_e_ip_novo_viram_aviso(painel):
    central = painel.central
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    async with agente_falso(painel) as vitima:
        assert (await vitima.receive_json())["t"] == "bemvindo"
        async with agente_falso(painel) as impostor:                  # mesmo id, token roubado
            assert (await impostor.receive_json())["t"] == "bemvindo"
            assert await fechou(vitima)
            await aguardar(lambda: any(e["tipo"] == "conexao_substituida"
                                       for e in central.banco.eventos(sessao["id"])))
    await aguardar(lambda: not central.maquinas[ID_ATACANTE].conectada)
    central.maquinas[ID_ATACANTE].ip = "10.0.0.9"                       # estava em outra máquina
    async with agente_falso(painel) as ws:
        assert (await ws.receive_json())["t"] == "bemvindo"
    assert any(e["tipo"] == "ip_mudou" and "10.0.0.9" in e["descricao"]
               for e in central.banco.eventos(sessao["id"]))


# --- 22: resposta de comando só vale da máquina que recebeu o comando ---------------------

async def test_resposta_de_outra_maquina_e_ignorada_e_lista_e_limpa(painel):
    central = painel.central
    await central.iniciar_sessao("Prova", "", "", 60, None)
    outra = "c" * 32
    async with agente_falso(painel) as alvo, agente_falso(painel, maquina_id=outra) as intrometida:
        assert (await alvo.receive_json())["t"] == "bemvindo"
        assert (await intrometida.receive_json())["t"] == "bemvindo"
        pedido = asyncio.ensure_future(central.listar_processos(ID_ATACANTE))
        comando = await alvo.receive_json()
        while comando.get("t") != "comando":
            comando = await alvo.receive_json()
        await intrometida.send_json({"t": "resposta", "id": comando["id"], "ok": True,
                                     "processos": [{"nome": "resposta forjada", "n": 1}]})
        await asyncio.sleep(0.2)
        assert not pedido.done()
        await alvo.send_json({"t": "resposta", "id": comando["id"], "ok": True, "processos": [
            {"pid": 1, "nome": "code"}, {"pid": 2, "nome": "code"}, {"nome": "bash", "n": 3},
            {"nome": ["x"]}, "lixo", {"nome": "python3", "n": True}]})
        resposta = await pedido
    assert resposta == {"ok": True, "processos": [{"nome": "bash", "n": 3}, {"nome": "code", "n": 2},
                                                  {"nome": "python3", "n": 1}]}


# --- 21: lacre guardado no encerramento ---------------------------------------------------

async def test_lacre_do_encerramento_e_conferido(painel):
    central = painel.central
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    central.banco.gravar_evento(P.novo_evento("x", P.ALERTA, "durante", sessao_id=sessao["id"]), ID_ATACANTE)
    encerrada = await central.encerrar_sessao()
    assert len(encerrada["hash_final"]) == 64 and encerrada["total_eventos"] == 3
    conferencia = central.banco.verificar_integridade(sessao["id"])
    assert conferencia["lacre_confere"] and conferencia["apos_lacre"] == 0

    # Quem refaz a cadeia inteira no arquivo do banco não acerta o lacre guardado.
    from atalaia.comum import cadeia
    db = central.banco.db
    db.execute("DROP TRIGGER eventos_sem_alterar")
    db.execute("UPDATE eventos SET descricao='nada aconteceu' WHERE descricao='durante'")
    anterior = cadeia.HASH_INICIAL
    for linha in central.banco.eventos(sessao["id"], brutos=True):
        novo = cadeia.calcular_hash(anterior, linha)
        db.execute("UPDATE eventos SET hash_anterior=?, hash=? WHERE seq=?", (anterior, novo, linha["seq"]))
        anterior = novo
    db.commit()
    conferencia = central.banco.verificar_integridade(sessao["id"])
    assert conferencia["integro"] and conferencia["lacre_confere"] is False


async def test_banco_antigo_ganha_as_colunas_do_lacre(tmp_path):
    import sqlite3
    from atalaia.painel.banco import Banco
    arquivo = tmp_path / "antigo.db"
    antigo = sqlite3.connect(arquivo)
    antigo.execute("CREATE TABLE sessoes (id TEXT PRIMARY KEY, nome TEXT, turma TEXT, professor TEXT, "
                   "inicio REAL, fim REAL, limite REAL, politica TEXT, lista TEXT)")
    antigo.commit()
    antigo.close()
    banco = Banco(arquivo)
    sessao = banco.criar_sessao("Prova", "", "", 60, {})
    banco.encerrar_sessao(sessao["id"])
    assert banco.lacre(sessao["id"])["total_eventos"] == 0
    banco.fechar()


# --- 24: relatório grande enquanto os agentes sinalizam ------------------------------------

@pytest.mark.parametrize("quantidade", [
    10_000,
    pytest.param(50_000, marks=pytest.mark.skipif(
        not __import__("os").environ.get("ATALAIA_TESTES_LENTOS"),
        reason="lento: defina ATALAIA_TESTES_LENTOS=1")),
])
async def test_pdf_grande_nao_gera_falsa_queda(painel, agente, monkeypatch, quantidade):
    monkeypatch.setattr(P, "LIMITE_SEM_SINAL", 3.0)
    central = painel.central
    await aguardar(lambda: any(m.conectada for m in central.maquinas.values()))
    sessao = await central.iniciar_sessao("Prova longa", "", "", 60, None)
    maquina_id = next(iter(central.maquinas))
    with central.banco.lote():
        for n in range(quantidade):
            central.banco.gravar_evento(P.novo_evento("teste", P.INFO, f"ev{n}", sessao_id=sessao["id"]),
                                        maquina_id)
    async with aiohttp.ClientSession() as http:
        async with http.get(f"http://127.0.0.1:{painel.porta_interface}"
                            f"/api/sessoes/{sessao['id']}/relatorio.pdf") as r:
            assert r.status == 200 and (await r.read()).startswith(b"%PDF")
    assert not any(e["tipo"] == "desconectada" for e in central.banco.eventos_recentes(sessao["id"], 50))


# --- relatórios: o próprio painel não conta como máquina da sala ---------------------------

async def test_lista_de_sessoes_nao_conta_o_painel_como_maquina(painel):
    central = painel.central
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)     # evento do "painel"
    central.banco.gravar_evento(P.novo_evento("x", P.INFO, "na sala", sessao_id=sessao["id"]), ID_ATACANTE)
    assert central.banco.sessoes()[0]["maquinas"] == 1
