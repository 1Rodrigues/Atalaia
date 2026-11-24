"""Painel + agente conversando de verdade (TLS, pareamento, sessão, eventos)."""

import asyncio
import json
import ssl
import time

import aiohttp
import pytest

from atalaia.agente import local
from atalaia.agente.nucleo import Nucleo, descobrir_painel
from atalaia.comum import pareamento, protocolo as P
from atalaia.painel import relatorio

from conftest import ALERTA_EXEMPLO, DetectorDeTeste, aguardar


def unica(painel):
    return next(iter(painel.central.maquinas.values()))


async def test_ciclo_completo_de_uma_avaliacao(painel, agente):
    central = painel.central
    await aguardar(lambda: central.maquinas and unica(painel).conectada)
    maquina = unica(painel)
    assert maquina.situacao() == P.NORMAL

    # Fora de sessão o agente não observa nada.
    agente.detector.proximas.append(ALERTA_EXEMPLO)
    await asyncio.sleep(0.4)
    assert agente.detector.iniciado == 0 and agente.fila.tamanho() == 0
    agente.detector.proximas.clear()

    sessao = await central.iniciar_sessao("Prova de POO", "ADS 3", "Prof. Teste", 60, None,
                                          {"20231094040001": "Maria da Silva"})
    await aguardar(lambda: agente.detector.iniciado == 1)

    agente.detector.proximas.append(ALERTA_EXEMPLO)
    await aguardar(lambda: maquina.situacao() == P.EM_ALERTA)
    eventos = central.banco.eventos(sessao["id"], maquina.id)
    assert any(e["tipo"] == "processo_bloqueado" and e["gravidade"] == "alerta" for e in eventos)
    await aguardar(lambda: agente.fila.tamanho() == 0)         # entregue e confirmado

    # Professor dá "ciente": volta ao normal, mas o alerta continua contado.
    await central.marcar_vistos(maquina.id)
    assert maquina.situacao() == P.NORMAL and maquina.alertas == 1

    # Matrícula digitada pelo estudante: o nome vem da lista da turma.
    await agente.identificar("20231094040001", "nome digitado errado")
    await aguardar(lambda: (central.banco.participante(sessao["id"], maquina.id) or {}).get("matricula"))
    assert central.banco.participante(sessao["id"], maquina.id)["nome"] == "Maria da Silva"

    # Relatórios e integridade.
    pdf = relatorio.gerar_pdf(central.banco, sessao["id"])
    csv = relatorio.gerar_csv(central.banco, sessao["id"]).decode("utf-8")
    assert pdf.startswith(b"%PDF") and "ollama" in csv and "Maria da Silva" in csv
    assert central.banco.verificar_integridade(sessao["id"])["integro"]

    await central.encerrar_sessao()
    await aguardar(lambda: agente.detector.parado >= 1 and agente.sessao is None)
    assert local.ler_sessao() is None                          # bilhete apagado do disco


async def test_agente_encerrado_vira_desconectada_com_alerta(painel, agente):
    central = painel.central
    await aguardar(lambda: central.maquinas and unica(painel).conectada)
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    await aguardar(lambda: agente.sessao is not None)
    await agente.ws.close()                                    # simula queda brusca da conexão
    await aguardar(lambda: any(e["tipo"] == "desconectada"
                               for e in central.banco.eventos(sessao["id"])))
    # ...e o agente reconecta sozinho, com registro da volta.
    await aguardar(lambda: unica(painel).conectada)
    await aguardar(lambda: any(e["tipo"] == "reconectou" for e in central.banco.eventos(sessao["id"])))


async def test_silencio_do_agente_e_detectado(painel, monkeypatch):
    """Agente que conecta e para de responder (travou, cabo puxado)."""
    monkeypatch.setattr(P, "LIMITE_SEM_SINAL", 1.0)
    central = painel.central
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    async with aiohttp.ClientSession() as http:
        ws = await http.ws_connect(f"wss://127.0.0.1:{painel.porta_agentes}/agente",
                                   ssl=aiohttp.Fingerprint(bytes.fromhex(central.impressao)))
        desafio = await ws.receive_json()
        await ws.send_json({"t": "ola", "v": 1, "maquina_id": "m-silenciosa", "hostname": "lab-07",
                            "assinatura": pareamento.assinar(central.token, f"{desafio['nonce']}|m-silenciosa")})
        assert (await ws.receive_json())["t"] == "bemvindo"
        await aguardar(lambda: any(e["tipo"] == "desconectada" and "Sem sinal" in e["descricao"]
                                   for e in central.banco.eventos(sessao["id"])), segundos=6)
        assert central.maquinas["m-silenciosa"].situacao() == P.DESCONECTADA


async def test_pareamento_errado_e_recusado(painel):
    async with aiohttp.ClientSession() as http:
        ws = await http.ws_connect(f"wss://127.0.0.1:{painel.porta_agentes}/agente",
                                   ssl=aiohttp.Fingerprint(bytes.fromhex(painel.central.impressao)))
        desafio = await ws.receive_json()
        await ws.send_json({"t": "ola", "v": 1, "maquina_id": "intruso", "hostname": "x",
                            "assinatura": pareamento.assinar("token-errado", f"{desafio['nonce']}|intruso")})
        mensagem = await ws.receive()
        assert mensagem.type in (aiohttp.WSMsgType.CLOSE, aiohttp.WSMsgType.CLOSING, aiohttp.WSMsgType.CLOSED)
    assert "intruso" not in painel.central.maquinas


async def test_agente_recusa_painel_com_outro_certificado(painel, pasta_agente):
    """Um computador se passando pelo painel não engana o agente."""
    codigo = pareamento.montar_codigo(painel.central.token, "ab" * 32, painel.porta_agentes)
    config = local.configurar(codigo, painel="127.0.0.1")
    nucleo = Nucleo(config, detectores=[DetectorDeTeste()], porta_auxiliar=None, com_vigia=False)
    tarefa = asyncio.ensure_future(nucleo.rodar())
    await asyncio.sleep(1.2)
    assert nucleo.ws is None and not painel.central.maquinas
    nucleo.parar()
    await asyncio.wait_for(tarefa, 10)


async def test_descoberta_do_painel_pela_rede(painel):
    achado = await descobrir_painel(painel.central.token, painel.porta_farol)
    assert achado is not None and achado[1] == painel.porta_agentes   # respondeu por broadcast ou loopback
    assert await descobrir_painel("outro-token", painel.porta_farol, espera=0.5) is None


async def test_eventos_fora_da_avaliacao_sao_descartados(painel, agente):
    central = painel.central
    await aguardar(lambda: central.maquinas and unica(painel).conectada)
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    maquina = unica(painel)
    antigo = P.novo_evento("x", P.ALERTA, "antes do início", sessao_id=sessao["id"],
                           quando=sessao["inicio"] - 3600)
    outra = P.novo_evento("x", P.ALERTA, "sessão inexistente", sessao_id="nao-existe")
    ids = await central._receber_eventos(maquina, [antigo, outra, {"lixo": 1}])
    assert set(ids) == {antigo["id"], outra["id"]}             # confirmados (para sair da fila)...
    assert not any(e["tipo"] == "x" for e in central.banco.eventos(sessao["id"]))   # ...mas não gravados


async def test_ocorrencias_offline_chegam_com_a_hora_original(painel, pasta_agente):
    """Rede fora do ar: o agente guarda e entrega depois, com a hora em que aconteceu."""
    central = painel.central
    config = local.configurar(central.codigo_pareamento(), painel="127.0.0.1")
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    local.gravar_sessao({k: sessao[k] for k in ("id", "nome", "inicio", "limite", "politica")}, 0.0)
    detector = DetectorDeTeste()
    nucleo = Nucleo(config, detectores=[detector], porta_auxiliar=None, com_vigia=False)
    quando = time.time() - 1
    nucleo.fila.adicionar(P.novo_evento("rede_caiu", P.ALERTA, "Rede da máquina desconectada",
                                        sessao_id=sessao["id"], quando=quando))
    tarefa = asyncio.ensure_future(nucleo.rodar())
    await aguardar(lambda: any(e["tipo"] == "rede_caiu" for e in central.banco.eventos(sessao["id"])))
    evento = next(e for e in central.banco.eventos(sessao["id"]) if e["tipo"] == "rede_caiu")
    assert abs(evento["ts"] - quando) < 0.01 and evento["ts_recebido"] > quando
    nucleo.parar()
    await asyncio.wait_for(tarefa, 10)


async def test_interface_so_responde_localmente_e_com_cabecalho(painel):
    base = f"http://127.0.0.1:{painel.porta_interface}"
    async with aiohttp.ClientSession() as http:
        async with http.get(base + "/api/estado") as r:
            assert r.status == 200 and "pareamento" in await r.json()
        async with http.get(base + "/api/estado", headers={"Host": "malicioso.example"}) as r:
            assert r.status == 403                              # proteção contra DNS rebinding
        async with http.post(base + "/api/sessao/iniciar", json={"nome": "x"}) as r:
            assert r.status == 403                              # sem X-Atalaia: recusado
        cab = {"X-Atalaia": "1"}
        async with http.post(base + "/api/sessao/iniciar", headers=cab,
                             json={"nome": "Prova web", "lista": "nome;matricula\nJoão;20231094040002"}) as r:
            sessao = (await r.json())["sessao"]
            assert sessao["lista"] == {"20231094040002": "João"}
        async with http.get(f"{base}/api/sessoes/{sessao['id']}/relatorio.pdf") as r:
            assert r.status == 200 and (await r.read()).startswith(b"%PDF")
        async with http.post(base + "/api/sessao/encerrar", headers=cab) as r:
            assert r.status == 200


async def _auxiliar_de_teste(porta):
    leitor, escritor = await asyncio.open_connection("127.0.0.1", porta)
    escritor.write(json.dumps({"t": "ola", "usuario": "aluno"}).encode() + b"\n")
    return leitor, escritor


async def test_ponte_com_auxiliar_captura_matricula_e_janela(painel, pasta_agente, monkeypatch):
    """Caminho completo da captura: professor → painel → núcleo → auxiliar → de volta."""
    from conftest import porta_livre
    monkeypatch.setattr("atalaia.agente.ponte.par_legitimo", lambda processo: True)
    central = painel.central
    config = local.configurar(central.codigo_pareamento(), painel="127.0.0.1")
    porta = porta_livre()
    nucleo = Nucleo(config, detectores=[DetectorDeTeste()], porta_auxiliar=porta, com_vigia=False)
    tarefa = asyncio.ensure_future(nucleo.rodar())
    await aguardar(lambda: central.maquinas and unica(painel).conectada)
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    await aguardar(lambda: nucleo.sessao is not None)

    leitor, escritor = await _auxiliar_de_teste(porta)
    recado = json.loads(await asyncio.wait_for(leitor.readline(), 5))
    assert recado["t"] == "sessao" and recado["sessao"]["nome"] == "Prova"
    assert "politica" not in recado["sessao"]                   # o auxiliar só recebe o mínimo

    async def responder():
        while True:
            pedido = json.loads(await leitor.readline())
            if pedido.get("t") == "comando":
                escritor.write(json.dumps({"t": "resposta", "id": pedido["id"], "ok": True,
                                           "imagem": "/9j/4AAQ"}).encode() + b"\n")
    respondedor = asyncio.ensure_future(responder())
    maquina = unica(painel)
    resultado = await central.capturar_tela(maquina.id)
    assert resultado["ok"] and central.banco.captura(resultado["captura"])

    escritor.write(json.dumps({"t": "identificacao", "matricula": "20231094040009", "nome": "Ana"}).encode() + b"\n")
    escritor.write(json.dumps({"t": "janela", "palavra": "chatgpt", "titulo": "ChatGPT - Firefox"}).encode() + b"\n")
    await aguardar(lambda: {"identificacao", "janela_suspeita", "captura_tela"} <=
                   {e["tipo"] for e in central.banco.eventos(sessao["id"])})

    # Fora de sessão a captura é recusada já no painel.
    await central.encerrar_sessao()
    assert not (await central.capturar_tela(maquina.id))["ok"]
    respondedor.cancel()
    escritor.close()
    nucleo.parar()
    await asyncio.wait_for(tarefa, 10)


async def test_programa_que_se_passa_pelo_auxiliar_e_recusado(painel, pasta_agente):
    from conftest import porta_livre
    central = painel.central
    config = local.configurar(central.codigo_pareamento(), painel="127.0.0.1")
    porta = porta_livre()
    nucleo = Nucleo(config, detectores=[DetectorDeTeste()], porta_auxiliar=porta, com_vigia=False)
    tarefa = asyncio.ensure_future(nucleo.rodar())
    await aguardar(lambda: central.maquinas and unica(painel).conectada)
    sessao = await central.iniciar_sessao("Prova", "", "", 60, None)
    await aguardar(lambda: nucleo.sessao is not None)
    leitor, escritor = await _auxiliar_de_teste(porta)          # o pytest não é o executável do Atalaia
    assert await asyncio.wait_for(leitor.read(), 5) == b""      # conexão fechada na cara
    await aguardar(lambda: any(e["tipo"] == "auxiliar_falso" for e in central.banco.eventos(sessao["id"])))
    assert not nucleo.auxiliar.conectado
    nucleo.parar()
    await asyncio.wait_for(tarefa, 10)


async def test_lista_de_sites_permitidos_chega_ao_agente_e_muda_na_hora(painel, agente):
    """O professor escolhe "somente sites permitidos" ao iniciar e edita a lista durante a prova."""
    central = painel.central
    await aguardar(lambda: central.maquinas and unica(painel).conectada)
    await central.iniciar_sessao("Prova com consulta", "ADS 3", "Prof. Teste", 60,
                                 {"internet": "permitidos", "dominios_liberados": ["docs.python.org"]}, None)
    await aguardar(lambda: agente.detector.iniciado == 1)
    await aguardar(lambda: (agente.sessao or {}).get("politica", {}).get("internet") == "permitidos")
    assert agente.sessao["politica"]["dominios_liberados"] == ["docs.python.org"]

    nova = {**central.sessao["politica"], "dominios_liberados": ["docs.python.org", "beecrowd.com.br"]}
    await central.atualizar_politica(nova)
    await aguardar(lambda: "beecrowd.com.br" in agente.sessao["politica"]["dominios_liberados"])
    assert agente.sessao["politica"]["internet"] == "permitidos"
