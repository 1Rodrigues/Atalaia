"""Peças isoladas: listas, cadeia de hash, pareamento, farejador, detectores."""

import json
import os
import shutil
import sqlite3
import struct
import subprocess
import sys
import time

import pytest

from atalaia.agente import local, vigia
from atalaia.agente.detectores import farejador as F
from atalaia.agente.detectores.extensoes import DetectorExtensoes, extensoes_instaladas
from atalaia.agente.detectores.processos import DetectorProcessos
from atalaia.agente.detectores.rede import DetectorRede, dominio_base
from atalaia.agente.detectores.sistema import DetectorSistema, _remota
from atalaia.comum import cadeia, listas, pareamento, protocolo as P
from atalaia.painel.banco import Banco
from atalaia.painel.servidor import ler_lista_turma

POLITICA = listas.politica_padrao()


# --- listas -------------------------------------------------------------------

@pytest.mark.parametrize("nome, exe, cmd, categoria", [
    ("chrome.exe", r"C:\Program Files\Google\Chrome\Application\chrome.exe", [], "navegador"),
    ("Cursor", "/opt/cursor/cursor", [], "ia"),
    ("ollama_llama_server", None, [], "ia"),
    ("node", "/usr/bin/node", ["node", "/usr/lib/node_modules/@anthropic-ai/claude-code/cli.js"], "ia"),
    ("python3", "/usr/bin/python3", ["python3", "-m", "aider"], "ia"),
    ("node", "/usr/bin/node", ["node", "/usr/local/bin/codex"], "ia"),
    ("VirtualBoxVM", None, [], "vm"),
    ("AnyDesk.exe", None, [], "remoto"),
    ("Telegram", None, [], "mensagem"),
])
def test_programas_bloqueados_sao_reconhecidos(nome, exe, cmd, categoria):
    assert listas.classificar_processo(nome, exe, cmd, POLITICA["processos"])[0] == categoria


@pytest.mark.parametrize("nome, cmd", [
    ("code", ["code", "/home/aluno/prova"]),
    ("vim", ["vim", "gemini.py"]),                 # arquivo com nome de IA não é o programa
    ("python3", ["python3", "prova.py"]),
    ("java", ["java", "-jar", "app.jar"]),
    ("explorer.exe", []),
])
def test_programas_comuns_nao_geram_falso_alarme(nome, cmd):
    assert listas.classificar_processo(nome, None, cmd, POLITICA["processos"]) is None


def test_dominios():
    assert listas.classificar_dominio("api.openai.com", POLITICA) == ("bloqueado", "ia")
    assert listas.classificar_dominio("web.whatsapp.com", POLITICA) == ("bloqueado", "mensagem")
    # bloqueio vence a lista de ruído do sistema (microsoft.com)
    assert listas.classificar_dominio("copilot.microsoft.com", POLITICA) == ("bloqueado", "ia")
    assert listas.classificar_dominio("suap.ifrn.edu.br", POLITICA) == ("liberado", None)
    assert listas.classificar_dominio("ctldl.windowsupdate.com", POLITICA) == ("liberado", None)
    assert listas.classificar_dominio("stackoverflow.com", POLITICA) == ("internet", None)
    assert listas.classificar_dominio("notopenai.com", POLITICA) == ("internet", None)   # sufixo ≠ pedaço
    assert listas.ip_publico("8.8.8.8") and not listas.ip_publico("10.0.0.5")
    assert not listas.ip_publico("127.0.0.1") and not listas.ip_publico("fe80::1")
    assert dominio_base("api.x.exemplo.com.br") == "exemplo.com.br"


def test_politica_normalizada_resiste_a_entrada_ruim():
    politica = listas.normalizar_politica({"internet": "qualquer", "campo_estranho": 1,
                                           "processos": {"ia": [" ChatGPT ", "", "chatgpt"]},
                                           "encerrar_processos": 1})
    assert politica["internet"] == "avisar" and "campo_estranho" not in politica
    assert politica["processos"] == {"ia": ["chatgpt"]} and politica["encerrar_processos"] is True


def test_politica_aceita_lista_de_sites_permitidos():
    politica = listas.normalizar_politica({"internet": "permitidos",
                                           "dominios_liberados": [" Docs.Python.org ", "", "ifrn.edu.br"]})
    assert politica["internet"] == "permitidos"
    assert politica["dominios_liberados"] == ["docs.python.org", "ifrn.edu.br"]
    detector = DetectorRede()
    detector.politica = politica
    saida = []
    detector._avaliar_dominio(saida, 100.0, "docs.python.org", "dns", set())       # permitido
    detector._avaliar_dominio(saida, 101.0, "stackoverflow.com", "dns", set())     # fora da lista
    assert [(o[0], o[1]) for o in saida] == [("acesso_internet", P.ALERTA)]


def test_lista_da_turma_do_suap():
    texto = "Matrícula;Nome\n20231094040001;Maria da Silva\nJoão Souza,20231094040002\n\n"
    assert ler_lista_turma(texto) == {"20231094040001": "Maria da Silva", "20231094040002": "João Souza"}


# --- pareamento e cadeia ---------------------------------------------------------

def test_codigo_de_pareamento_vai_e_volta():
    codigo = pareamento.montar_codigo("a" * 64, "b" * 64, 8443)
    assert pareamento.abrir_codigo(codigo) == {"token": "a" * 64, "impressao_digital": "b" * 64, "porta": 8443}
    with pytest.raises(ValueError):
        pareamento.abrir_codigo("ATL1-lixo")
    assert pareamento.conferir("t", "msg", pareamento.assinar("t", "msg"))
    assert not pareamento.conferir("t", "msg", pareamento.assinar("outro", "msg"))


def test_registro_nao_pode_ser_alterado_nem_apagado(tmp_path):
    banco = Banco(tmp_path / "t.db")
    sessao = banco.criar_sessao("Prova", "", "", 60, POLITICA)
    for n in range(5):
        banco.gravar_evento(P.novo_evento("t", P.ALERTA, f"evento {n}", sessao_id=sessao["id"]), "m1")
    repetido = P.novo_evento("t", P.INFO, "duplicado", sessao_id=sessao["id"])
    assert banco.gravar_evento(repetido, "m1") and banco.gravar_evento(repetido, "m1") is None
    assert banco.verificar_integridade(sessao["id"]) ["integro"]

    with pytest.raises(sqlite3.DatabaseError):
        banco.db.execute("UPDATE eventos SET descricao='nada aconteceu' WHERE seq=2")
    with pytest.raises(sqlite3.DatabaseError):
        banco.db.execute("DELETE FROM eventos WHERE seq=2")

    # Alguém com acesso ao arquivo remove os gatilhos e adultera: a cadeia denuncia.
    banco.db.execute("DROP TRIGGER eventos_sem_alterar")
    banco.db.execute("UPDATE eventos SET descricao='nada aconteceu' WHERE seq=3")
    resultado = banco.verificar_integridade(sessao["id"])
    assert not resultado["integro"] and resultado["falha_em"] == 3


def test_cadeia_detecta_linha_removida():
    registros, anterior = [], cadeia.HASH_INICIAL
    for n in range(4):
        r = {"id": str(n), "sessao_id": "s", "maquina_id": "m", "ts": n, "ts_recebido": n,
             "tipo": "t", "gravidade": "info", "descricao": "d", "detalhes": "{}",
             "hash_anterior": anterior}
        r["hash"] = anterior = cadeia.calcular_hash(anterior, r)
        registros.append(r)
    assert cadeia.verificar(registros) == (True, None)
    assert cadeia.verificar(registros[:1] + registros[2:]) == (False, 1)


# --- farejador ---------------------------------------------------------------------

def _ipv4(protocolo, conteudo):
    total = 20 + len(conteudo)
    return struct.pack("!BBHHHBBH4s4s", 0x45, 0, total, 0, 0, 64, protocolo, 0,
                       bytes([10, 0, 0, 5]), bytes([1, 1, 1, 1])) + conteudo


def _udp(origem, destino, corpo):
    return _ipv4(17, struct.pack("!HHHH", origem, destino, 8 + len(corpo), 0) + corpo)


def _tcp(origem, destino, corpo):
    return _ipv4(6, struct.pack("!HHIIBBHHH", origem, destino, 0, 0, 5 << 4, 0x18, 0, 0, 0) + corpo)


def _nome(dominio):
    return b"".join(bytes([len(p)]) + p.encode() for p in dominio.split(".")) + b"\0"


def _pergunta_dns(dominio):
    return struct.pack("!HHHHHH", 1, 0x0100, 1, 0, 0, 0) + _nome(dominio) + struct.pack("!HH", 1, 1)


def _resposta_dns(dominio, ip):
    return (struct.pack("!HHHHHH", 1, 0x8180, 1, 1, 0, 0) + _nome(dominio) + struct.pack("!HH", 1, 1)
            + b"\xc0\x0c" + struct.pack("!HHIH", 1, 1, 60, 4) + bytes(ip))


def _client_hello(dominio, enchimento=0):
    sni = dominio.encode()
    ext_sni = struct.pack("!HH", 0, len(sni) + 5) + struct.pack("!HBH", len(sni) + 3, 0, len(sni)) + sni
    ext_pad = struct.pack("!HH", 21, enchimento) + b"\0" * enchimento     # extensão de enchimento ANTES do SNI
    extensoes = ext_pad + ext_sni
    corpo = (b"\x03\x03" + b"\x11" * 32 + b"\x00" + struct.pack("!H", 2) + b"\x13\x01"
             + b"\x01\x00" + struct.pack("!H", len(extensoes)) + extensoes)
    aperto = b"\x01" + struct.pack("!I", len(corpo))[1:] + corpo
    return b"\x16\x03\x01" + struct.pack("!H", len(aperto)) + aperto


def test_farejador_le_dns_sni_e_http():
    a = F.Analisador()
    assert a.analisar(_udp(40000, 53, _pergunta_dns("chatgpt.com"))) == [("dns", "chatgpt.com")]
    assert a.analisar(_udp(53, 40000, _resposta_dns("chatgpt.com", [104, 18, 32, 47]))) == []
    assert a.ip_dominio["104.18.32.47"] == "chatgpt.com"       # aprendeu endereço → nome
    assert a.analisar(_tcp(50000, 443, _client_hello("claude.ai"))) == [("sni", "claude.ai")]
    pedido = b"GET / HTTP/1.1\r\nUser-Agent: x\r\nHost: Exemplo.com:8080\r\n\r\n"
    assert a.analisar(_tcp(50001, 80, pedido)) == [("http", "exemplo.com")]
    assert a.analisar(_tcp(50002, 3128, b"CONNECT gemini.google.com:443 HTTP/1.1\r\n\r\n")) == [
        ("http", "gemini.google.com")]


def test_farejador_junta_client_hello_partido_em_dois_pacotes():
    """Navegadores atuais mandam um ClientHello grande, que chega em dois pacotes."""
    a = F.Analisador()
    completo = _client_hello("copilot.microsoft.com", enchimento=1400)
    assert a.analisar(_tcp(50003, 443, completo[:1200])) == []
    assert a.analisar(_tcp(50003, 443, completo[1200:])) == [("sni", "copilot.microsoft.com")]


def test_farejador_ignora_lixo_sem_quebrar():
    a = F.Analisador()
    for pacote in (b"", b"\x45", os.urandom(40), _udp(1, 53, b"\x00" * 5), _tcp(1, 443, b"\x16\x03\x01"),
                   _tcp(1, 80, b"GET / HTTP/1.1\r\n\r\n"), _udp(1, 53, _pergunta_dns("a" * 10)[:-3])):
        assert a.analisar(pacote) == []


def test_farejador_desempenho():
    """Folga para tráfego pesado: o custo por pacote precisa ser de microssegundos."""
    a = F.Analisador()
    pacote = _tcp(50000, 443, b"\x17\x03\x03" + os.urandom(1200))      # dados cifrados comuns
    inicio = time.perf_counter()
    for _ in range(20000):
        a.analisar(pacote)
    assert (time.perf_counter() - inicio) / 20000 < 50e-6


# --- detectores -----------------------------------------------------------------------

@pytest.mark.skipif(sys.platform.startswith("win"), reason="usa /bin/sleep")
def test_detector_de_processos_ve_abrir_fechar_e_encerra(tmp_path):
    nome = f"zzprova{os.getpid()}"                 # um "sleep" disfarçado de programa bloqueado
    falso = tmp_path / nome
    shutil.copy(shutil.which("sleep"), falso)
    # Política só com o programa falso: o bloqueio ativo não pode tocar em mais nada.
    politica = {**POLITICA, "processos": {"ia": [nome]}}
    detector = DetectorProcessos()
    assert detector.iniciar(politica) == []
    processo = subprocess.Popen([str(falso), "30"])
    try:
        time.sleep(0.3)
        ocorrencias = detector.verificar()
        assert len(ocorrencias) == 1 and ocorrencias[0][0] == "processo_bloqueado"
        assert ocorrencias[0][1] == P.ALERTA and ocorrencias[0][3]["categoria"] == "ia"
        assert detector.verificar() == []                                    # não repete
        processo.kill(); processo.wait()
        assert [o[0] for o in detector.verificar()] == ["processo_fechado"]

        # bloqueio ativo
        detector.atualizar({**politica, "encerrar_processos": True})
        processo = subprocess.Popen([str(falso), "30"])
        time.sleep(0.3)
        ocorrencias = detector.verificar()
        assert len(ocorrencias) == 1 and "encerrado pelo agente" in ocorrencias[0][2]
        assert processo.wait(timeout=3) != 0
        assert detector.verificar() == []          # sem "fechou": já foi dito que o agente encerrou
    finally:
        processo.kill()
    assert all(set(p) == {"nome", "n"} for p in detector.listar())


def test_detector_de_extensoes(tmp_path, monkeypatch):
    extensoes = tmp_path / ".vscode" / "extensions"
    for pasta in ("github.copilot-1.250.0", "ms-python.python-2026.1.0", "codeium.codeium-1.9.1"):
        (extensoes / pasta).mkdir(parents=True)
    (extensoes / ".obsolete").write_text(json.dumps({"codeium.codeium-1.9.1": True}))
    assert extensoes_instaladas(tmp_path) == {("VS Code", "github.copilot"), ("VS Code", "ms-python.python")}

    monkeypatch.setattr("atalaia.agente.detectores.extensoes.pastas_pessoais", lambda: {"aluno": tmp_path})
    detector = DetectorExtensoes()
    inicio = detector.iniciar(POLITICA)
    assert len(inicio) == 1 and inicio[0][1] == P.AVISO and "GitHub Copilot" in inicio[0][2]
    (extensoes / "continue.continue-0.9.0").mkdir()
    durante = detector.verificar()
    assert len(durante) == 1 and durante[0][1] == P.ALERTA and "durante a avaliação" in durante[0][2]
    assert detector.verificar() == []


def test_detector_de_rede_classifica_e_nao_repete():
    detector = DetectorRede()
    detector.politica = POLITICA
    saida = []
    detector._avaliar_dominio(saida, 100.0, "chatgpt.com", "dns", {"firefox"})
    detector._avaliar_dominio(saida, 101.0, "ab.chatgpt.com", "sni", set())       # mesmo site: silêncio
    detector._avaliar_dominio(saida, 102.0, "stackoverflow.com", "sni", set())
    detector._avaliar_dominio(saida, 103.0, "suap.ifrn.edu.br", "dns", set())     # liberado
    assert [(o[0], o[1]) for o in saida] == [("dominio_bloqueado", P.ALERTA), ("acesso_internet", P.AVISO)]
    assert "firefox" in saida[0][2]
    detector.politica = {**POLITICA, "internet": "alertar"}
    detector._avaliar_ip(saida, 104.0, "93.184.216.34", 443, "curl")
    assert saida[-1][1] == P.ALERTA and "93.184.216.34:443 pelo programa curl" in saida[-1][2]
    detector._avaliar_dominio(saida, 400.0, "chatgpt.com", "dns", set())           # passado o silêncio, repete
    assert saida[-1][0] == "dominio_bloqueado"


def test_detector_de_sistema_usuarios_e_arquivos(tmp_path, monkeypatch):
    usuarios = {("aluno", "tty1"): ""}
    monkeypatch.setattr("atalaia.agente.detectores.sistema.usuarios_conectados", lambda: dict(usuarios))
    monkeypatch.setattr("atalaia.agente.detectores.sistema.dentro_de_vm", lambda: None)
    peca = tmp_path / "atalaia-agente"
    peca.write_text("x")
    detector = DetectorSistema([str(peca)])
    assert detector.iniciar(POLITICA) == []
    usuarios[("colega", "tty2")] = ""
    usuarios[("aluno", "pts/3")] = "10.0.0.77"
    tipos = {o[0]: o[1] for o in detector.verificar()}
    assert tipos == {"troca_usuario": P.ALERTA, "sessao_remota": P.ALERTA}
    peca.unlink()
    assert [o[0] for o in detector.verificar()] == ["agente_adulterado"]
    assert _remota("10.0.0.7") and not _remota(":0") and not _remota("") and not _remota("localhost")


# --- vigia e armazenamento local ----------------------------------------------------------

@pytest.mark.skipif(sys.platform.startswith("win"), reason="usa sinais POSIX")
def test_vigia_distingue_vivo_pausado_e_morto(pasta_agente):
    import signal
    processo = subprocess.Popen(["sleep", "30"])
    try:
        import psutil
        dados = {"pid": processo.pid, "criado": psutil.Process(processo.pid).create_time(),
                 "ts": time.time(), "encerrando": False}
        arquivo = local.pasta() / "pulso-nucleo.json"
        arquivo.write_text(json.dumps(dados))
        assert vigia.examinar("nucleo")[0] == "ok"
        processo.send_signal(signal.SIGSTOP)
        time.sleep(0.2)
        assert vigia.examinar("nucleo")[0] == "pausado"

        emitidos = []
        ronda = vigia.Ronda("nucleo", False, lambda *a: emitidos.append(a))
        ronda.passo()                              # retoma o processo e registra
        time.sleep(0.2)
        assert emitidos[0][0] == "agente_interrompido" and "pausado" in emitidos[0][2]
        assert psutil.Process(processo.pid).status() != psutil.STATUS_STOPPED

        arquivo.write_text(json.dumps({**dados, "ts": time.time() - 60}))
        assert vigia.examinar("nucleo")[0] == "travado"
        processo.kill(); processo.wait()
        assert vigia.examinar("nucleo")[0] == "morto"
    finally:
        processo.kill()
    assert vigia.examinar("vigia")[0] == "ausente"


def test_fila_local_e_bilhete_de_sessao(pasta_agente):
    fila = local.Fila()
    evento = P.novo_evento("t", P.INFO, "x", sessao_id="s")
    fila.adicionar(evento); fila.adicionar(evento)              # repetido não duplica
    assert fila.tamanho() == 1 and local.Fila().lote()[0]["id"] == evento["id"]   # sobrevive a reinício
    fila.confirmar([evento["id"]])
    assert fila.tamanho() == 0

    local.gravar_sessao({"id": "s", "limite": time.time() + 60, "politica": {}}, 0.0)
    assert local.ler_sessao()["sessao"]["id"] == "s"
    local.gravar_sessao({"id": "s", "limite": time.time() - 1, "politica": {}}, 0.0)
    assert local.ler_sessao() is None                           # prazo vencido: não monitora mais
    assert not (local.pasta() / "sessao.json").exists()
