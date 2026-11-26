"""Fuzz das mensagens do agente: nada do que um agente pareado mande derruba o painel.

O hypothesis gera mensagens com tipos trocados, NaN, Infinity, listas no
lugar de dicionários etc. Duas garantias, para cada uma delas:
- ``tratar_mensagem`` nunca deixa escapar exceção (a linha não cai);
- ``estado()`` continua serializável com ``allow_nan=False``, ou seja, o
  ``JSON.parse`` da tela do professor continua funcionando.
"""

import asyncio
import json

import pytest

hypothesis = pytest.importorskip("hypothesis")
from hypothesis import HealthCheck, given, settings, strategies as st  # noqa: E402

from atalaia.comum import protocolo as P  # noqa: E402
from atalaia.painel.central import Central, Maquina  # noqa: E402
from atalaia.painel.validacao import MensagemInvalida, validar_ola  # noqa: E402

SESSAO = "<sessao>"          # trocado pelo id da sessão de verdade dentro do teste

NAO_FINITOS = st.sampled_from([float("nan"), float("inf"), float("-inf")])

valores = st.recursive(
    st.none() | st.booleans() | st.integers(-2**70, 2**70) | NAO_FINITOS
    | st.floats(allow_nan=True, allow_infinity=True) | st.text(max_size=12),
    lambda filhos: st.lists(filhos, max_size=4) | st.dictionaries(st.text(max_size=6), filhos, max_size=4),
    max_leaves=10)
dicionarios = st.dictionaries(st.sampled_from(["usuario", "cpu", "janela", "x"]), valores, max_size=4)

eventos = st.fixed_dictionaries({}, optional={
    "id": st.text(max_size=70) | valores,
    "sessao_id": st.just(SESSAO) | valores,
    "ts": NAO_FINITOS | st.floats(allow_nan=True, allow_infinity=True) | valores,
    "tipo": st.text(max_size=10) | valores,
    "gravidade": st.sampled_from(P.GRAVIDADES) | valores,
    "descricao": st.text(max_size=30) | valores,
    "detalhes": dicionarios | valores,
}) | valores


def mensagem(tipo, **campos):
    return st.fixed_dictionaries({"t": st.just(tipo)}, optional=campos)


mensagens = st.one_of(
    valores,
    mensagem("sinal", resumo=dicionarios | valores),
    mensagem("eventos", lote=st.lists(eventos, max_size=5) | valores),
    mensagem("resposta", id=valores, ok=valores, imagem=valores, processos=valores),
    mensagem("identificacao", matricula=valores, nome=valores),
    mensagem("despedida", motivo=valores),
    mensagem("ola", maquina_id=valores, usuario=valores),
    st.fixed_dictionaries({"t": valores}, optional={"resumo": valores, "lote": valores}),
)


class LinhaFalsa:
    """Faz o papel do WebSocket do agente (só guarda o que o painel mandaria)."""
    closed = False

    def __init__(self):
        self.enviadas = []

    async def send_json(self, dados):
        json.dumps(dados, allow_nan=False)
        self.enviadas.append(dados)

    async def close(self, **_):
        self.closed = True


@pytest.fixture
def mesa(tmp_path):
    laco = asyncio.new_event_loop()
    central = Central(tmp_path)
    sessao = laco.run_until_complete(central.iniciar_sessao("Prova", "", "", 60, None))
    maquina = central.maquinas["f" * 32] = Maquina({"id": "f" * 32, "hostname": "fuzz"})
    maquina.ws, maquina.conectada = LinhaFalsa(), True
    yield central, maquina, sessao, laco
    central.banco.fechar()
    laco.close()


@settings(max_examples=400, deadline=None, suppress_health_check=[HealthCheck.function_scoped_fixture])
@given(mensagem=mensagens)
def test_mensagens_aleatorias_nao_derrubam_o_painel(mesa, mensagem):
    central, maquina, sessao, laco = mesa
    texto = json.dumps(mensagem).replace(json.dumps(SESSAO), json.dumps(sessao["id"]))  # NaN sai como NaN
    maquina.ultima_identificacao = 0.0                 # o fuzz não deve esbarrar no limite de taxa
    maquina.balde.fichas = maquina.balde.capacidade
    laco.run_until_complete(central.tratar_mensagem(maquina, maquina.ws, texto))
    json.dumps(central.estado(), allow_nan=False)
    assert central.banco.verificar_integridade(sessao["id"])["integro"]


@settings(max_examples=300, deadline=None)
@given(ola=st.dictionaries(st.sampled_from(["t", "v", "maquina_id", "hostname", "so", "versao",
                                            "usuario", "assinatura"]), valores))
def test_ola_aleatorio_e_aceito_limpo_ou_recusado(ola):
    try:
        limpo = validar_ola(ola)
    except MensagemInvalida:
        return
    json.dumps(limpo, allow_nan=False)
    assert all(isinstance(limpo[c], str) for c in ("maquina_id", "hostname", "so", "versao"))
    assert limpo["usuario"] is None or isinstance(limpo["usuario"], str)
