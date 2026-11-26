"""Banco de dados do painel (SQLite, um arquivo só, sem servidor).

Analogia: o livro de ocorrências da sala. As páginas de eventos são
escritas a caneta: o próprio banco recusa qualquer tentativa de apagar ou
alterar uma linha (gatilhos abaixo), e cada linha carrega o "carimbo" da
anterior (ver ``comum/cadeia.py``). O livro fica no computador do
professor — o estudante nunca tem acesso a ele.
"""

from __future__ import annotations

import contextlib
import json
import math
import sqlite3
import time
import uuid
from pathlib import Path

from ..comum import cadeia
from ..comum.listas import normalizar_politica, politica_padrao
from ..comum.pareamento import novo_token

LIMITE_DETALHES = 4000          # caracteres do JSON de "detalhes" guardado por evento


def serializar_detalhes(detalhes) -> str:
    """JSON dos detalhes, limitado ANTES de gravar.

    Cortar o texto já serializado (como era feito) grava JSON pela metade:
    a linha não pode mais ser lida nem consertada (o livro é só de
    acrescentar), e a sessão inteira deixava de abrir.
    """
    texto = json.dumps(detalhes or {}, ensure_ascii=False, sort_keys=True, allow_nan=False)
    if len(texto) <= LIMITE_DETALHES:
        return texto
    return json.dumps({"truncado": True, "tamanho": len(texto), "amostra": texto[:500]},
                      ensure_ascii=False, sort_keys=True)

ESQUEMA = """
CREATE TABLE IF NOT EXISTS config (
    chave TEXT PRIMARY KEY,
    valor TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS maquinas (
    id TEXT PRIMARY KEY,              -- identidade gerada na instalação do agente
    hostname TEXT, so TEXT, versao TEXT,
    apelido TEXT,                     -- nome que o professor quiser dar (ex.: "Bancada 3")
    primeiro_contato REAL, ultimo_contato REAL
);
CREATE TABLE IF NOT EXISTS sessoes (
    id TEXT PRIMARY KEY,
    nome TEXT, turma TEXT, professor TEXT,
    inicio REAL, fim REAL,            -- fim NULL = sessão em andamento
    limite REAL,                      -- prazo máximo: o agente para sozinho ao atingi-lo
    politica TEXT,                    -- regras usadas, em JSON
    lista TEXT,                       -- lista da turma (matrícula → nome), em JSON
    hash_final TEXT,                  -- lacre: hash do último evento no encerramento
    total_eventos INTEGER             -- quantos eventos o lacre cobre
);
CREATE TABLE IF NOT EXISTS participantes (
    sessao_id TEXT, maquina_id TEXT,
    matricula TEXT, nome TEXT, usuario_so TEXT,
    PRIMARY KEY (sessao_id, maquina_id)
);
CREATE TABLE IF NOT EXISTS eventos (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,   -- ordem de chegada
    id TEXT UNIQUE,                          -- número da ficha (evita duplicar)
    sessao_id TEXT, maquina_id TEXT,
    ts REAL, ts_recebido REAL,
    tipo TEXT, gravidade TEXT, descricao TEXT, detalhes TEXT,
    hash_anterior TEXT, hash TEXT
);
CREATE INDEX IF NOT EXISTS eventos_sessao ON eventos (sessao_id, seq);
CREATE TABLE IF NOT EXISTS vistos (          -- "ciente" do professor, fora da cadeia
    evento_id TEXT PRIMARY KEY, quando REAL
);
CREATE TABLE IF NOT EXISTS capturas (
    id TEXT PRIMARY KEY, sessao_id TEXT, maquina_id TEXT, ts REAL, arquivo TEXT
);
-- Gatilhos: o livro é só de acrescentar. UPDATE e DELETE são recusados.
CREATE TRIGGER IF NOT EXISTS eventos_sem_alterar BEFORE UPDATE ON eventos
BEGIN SELECT RAISE(ABORT, 'o registro de eventos nao pode ser alterado'); END;
CREATE TRIGGER IF NOT EXISTS eventos_sem_apagar BEFORE DELETE ON eventos
BEGIN SELECT RAISE(ABORT, 'o registro de eventos nao pode ser apagado'); END;
"""


class Banco:
    def __init__(self, arquivo: Path | str, somente_leitura: bool = False):
        self.arquivo = str(arquivo)
        self._ultimo_hash: dict[str, str] = {}       # último carimbo por sessão (memória)
        self._em_lote = False
        if somente_leitura:
            # Cópia de leitura usada fora do laço principal (relatórios em outra thread).
            self.db = sqlite3.connect(Path(self.arquivo).resolve().as_uri() + "?mode=ro",
                                      uri=True, check_same_thread=False)
            self.db.row_factory = sqlite3.Row
            return
        self.db = sqlite3.connect(self.arquivo)
        self.db.row_factory = sqlite3.Row            # linhas viram "dicionários"
        self.db.execute("PRAGMA journal_mode=WAL")   # resiste melhor a queda de energia
        self.db.execute("PRAGMA synchronous=NORMAL")
        self.db.executescript(ESQUEMA)
        self._migrar()
        self.db.commit()

    def _migrar(self):
        """Acrescenta colunas novas em bancos criados por versões anteriores."""
        colunas = {l["name"] for l in self.db.execute("PRAGMA table_info(sessoes)")}
        for coluna, tipo in (("hash_final", "TEXT"), ("total_eventos", "INTEGER")):
            if coluna not in colunas:
                self.db.execute(f"ALTER TABLE sessoes ADD COLUMN {coluna} {tipo}")

    @contextlib.contextmanager
    def lote(self):
        """Agrupa várias gravações de eventos numa transação só (um commit por lote)."""
        self._em_lote = True
        try:
            yield
        finally:
            self._em_lote = False
            self.db.commit()

    def fechar(self):
        self.db.close()

    # --- configuração ------------------------------------------------------
    def config(self, chave: str, padrao=None):
        linha = self.db.execute("SELECT valor FROM config WHERE chave=?", (chave,)).fetchone()
        return json.loads(linha["valor"]) if linha else padrao

    def salvar_config(self, chave: str, valor):
        self.db.execute("INSERT INTO config (chave, valor) VALUES (?, ?) "
                        "ON CONFLICT(chave) DO UPDATE SET valor=excluded.valor",
                        (chave, json.dumps(valor, ensure_ascii=False)))
        self.db.commit()

    def token(self) -> str:
        """Segredo do laboratório; criado na primeira execução do painel."""
        token = self.config("token")
        if not token:
            token = novo_token()
            self.salvar_config("token", token)
        return token

    def politica(self) -> dict:
        return normalizar_politica(self.config("politica") or politica_padrao())

    # --- máquinas ----------------------------------------------------------
    def registrar_maquina(self, maquina_id, hostname, so, versao):
        agora = time.time()
        self.db.execute(
            "INSERT INTO maquinas (id, hostname, so, versao, primeiro_contato, ultimo_contato) "
            "VALUES (?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET "
            "hostname=excluded.hostname, so=excluded.so, versao=excluded.versao, "
            "ultimo_contato=excluded.ultimo_contato",
            (maquina_id, hostname, so, versao, agora, agora))
        self.db.commit()

    def maquinas(self) -> list[dict]:
        return [dict(l) for l in self.db.execute("SELECT * FROM maquinas ORDER BY hostname")]

    def apelidar(self, maquina_id, apelido):
        self.db.execute("UPDATE maquinas SET apelido=? WHERE id=?", (apelido or None, maquina_id))
        self.db.commit()

    def esquecer_maquina(self, maquina_id):
        """Tira a máquina da lista da sala (os eventos já gravados ficam)."""
        self.db.execute("DELETE FROM maquinas WHERE id=?", (maquina_id,))
        self.db.commit()

    # --- sessões -----------------------------------------------------------
    def criar_sessao(self, nome, turma, professor, duracao_min, politica, lista=None) -> dict:
        agora = time.time()
        sessao = {"id": uuid.uuid4().hex, "nome": nome, "turma": turma,
                  "professor": professor, "inicio": agora, "fim": None,
                  # folga de 30 min além da duração prevista, teto de 12 h
                  "limite": agora + min(max(duracao_min, 5) + 30, 720) * 60,
                  "politica": politica, "lista": lista or {}}
        self.db.execute(
            "INSERT INTO sessoes (id, nome, turma, professor, inicio, fim, limite, politica, lista) "
            "VALUES (?,?,?,?,?,?,?,?,?)",
            (sessao["id"], nome, turma, professor, agora, None, sessao["limite"],
             json.dumps(politica, ensure_ascii=False),
             json.dumps(sessao["lista"], ensure_ascii=False)))
        self.db.commit()
        return sessao

    def encerrar_sessao(self, sessao_id) -> float:
        fim = time.time()
        self.db.execute("UPDATE sessoes SET fim=? WHERE id=? AND fim IS NULL", (fim, sessao_id))
        self.db.commit()
        return fim

    def lacre(self, sessao_id) -> dict:
        """Grava o lacre da sessão (hash final + total) e o devolve.

        A cadeia de hash sozinha não tem segredo: quem mexer no arquivo do
        banco pode recalcular tudo. O lacre só prova algo se o professor o
        guardar FORA daqui (anotado, impresso, enviado por e-mail).
        """
        linha = self.db.execute("SELECT COUNT(*) total, (SELECT hash FROM eventos WHERE sessao_id=? "
                                "ORDER BY seq DESC LIMIT 1) ultimo FROM eventos WHERE sessao_id=?",
                                (sessao_id, sessao_id)).fetchone()
        lacre = {"hash_final": linha["ultimo"] or cadeia.HASH_INICIAL, "total_eventos": linha["total"]}
        self.db.execute("UPDATE sessoes SET hash_final=?, total_eventos=? WHERE id=? AND hash_final IS NULL",
                        (lacre["hash_final"], lacre["total_eventos"], sessao_id))
        self.db.commit()
        return lacre

    def atualizar_politica_sessao(self, sessao_id, politica):
        self.db.execute("UPDATE sessoes SET politica=? WHERE id=?",
                        (json.dumps(politica, ensure_ascii=False), sessao_id))
        self.db.commit()

    def sessao(self, sessao_id) -> dict | None:
        linha = self.db.execute("SELECT * FROM sessoes WHERE id=?", (sessao_id,)).fetchone()
        return self._sessao(linha) if linha else None

    def sessao_ativa(self) -> dict | None:
        linha = self.db.execute(
            "SELECT * FROM sessoes WHERE fim IS NULL ORDER BY inicio DESC LIMIT 1").fetchone()
        return self._sessao(linha) if linha else None

    def sessoes(self) -> list[dict]:
        saida = []
        for linha in self.db.execute("SELECT * FROM sessoes ORDER BY inicio DESC LIMIT 200"):
            sessao = self._sessao(linha)
            sessao.pop("politica")
            sessao.pop("lista")
            contagem = self.db.execute(
                "SELECT COUNT(*) total, SUM(gravidade='alerta') alertas, "
                "COUNT(DISTINCT NULLIF(maquina_id, 'painel')) maquinas "   # o painel não é máquina da sala
                "FROM eventos WHERE sessao_id=?",
                (sessao["id"],)).fetchone()
            sessao.update(eventos=contagem["total"], alertas=contagem["alertas"] or 0,
                          maquinas=contagem["maquinas"])
            saida.append(sessao)
        return saida

    @staticmethod
    def _sessao(linha) -> dict:
        sessao = dict(linha)
        sessao["politica"] = json.loads(sessao["politica"] or "{}")
        sessao["lista"] = json.loads(sessao.get("lista") or "{}")
        return sessao

    # --- participantes -----------------------------------------------------
    def identificar(self, sessao_id, maquina_id, matricula=None, nome=None, usuario_so=None):
        """Associa a máquina ao estudante; campos None mantêm o valor anterior."""
        atual = self.participante(sessao_id, maquina_id) or {}
        dados = (sessao_id, maquina_id,
                 matricula if matricula is not None else atual.get("matricula"),
                 nome if nome is not None else atual.get("nome"),
                 usuario_so if usuario_so is not None else atual.get("usuario_so"))
        self.db.execute("INSERT OR REPLACE INTO participantes "
                        "(sessao_id, maquina_id, matricula, nome, usuario_so) VALUES (?,?,?,?,?)", dados)
        self.db.commit()

    def participante(self, sessao_id, maquina_id) -> dict | None:
        linha = self.db.execute("SELECT * FROM participantes WHERE sessao_id=? AND maquina_id=?",
                                (sessao_id, maquina_id)).fetchone()
        return dict(linha) if linha else None

    def participantes(self, sessao_id) -> dict[str, dict]:
        return {l["maquina_id"]: dict(l) for l in self.db.execute(
            "SELECT * FROM participantes WHERE sessao_id=?", (sessao_id,))}

    # --- eventos (a parte "a caneta") ---------------------------------------
    def _hash_da_sessao(self, sessao_id) -> str:
        if sessao_id not in self._ultimo_hash:
            linha = self.db.execute("SELECT hash FROM eventos WHERE sessao_id=? "
                                    "ORDER BY seq DESC LIMIT 1", (sessao_id,)).fetchone()
            self._ultimo_hash[sessao_id] = linha["hash"] if linha else cadeia.HASH_INICIAL
        return self._ultimo_hash[sessao_id]

    def gravar_evento(self, evento: dict, maquina_id: str) -> dict | None:
        """Acrescenta um evento à cadeia da sessão. Devolve None se já existia."""
        if self.db.execute("SELECT 1 FROM eventos WHERE id=?", (evento["id"],)).fetchone():
            return None                                   # ficha repetida: ignora
        ts = float(evento["ts"])
        if not math.isfinite(ts):                     # SQLite guardaria NaN como NULL e o hash não bateria
            raise ValueError("hora do evento não é um número finito")
        registro = {
            "id": str(evento["id"]), "sessao_id": str(evento["sessao_id"]), "maquina_id": maquina_id,
            "ts": ts, "ts_recebido": time.time(),
            "tipo": str(evento["tipo"])[:60], "gravidade": evento["gravidade"],
            "descricao": str(evento["descricao"])[:500],
            "detalhes": serializar_detalhes(evento.get("detalhes")),
        }
        anterior = self._hash_da_sessao(registro["sessao_id"])
        registro["hash_anterior"] = anterior
        registro["hash"] = cadeia.calcular_hash(anterior, registro)
        cursor = self.db.execute(
            "INSERT INTO eventos (id, sessao_id, maquina_id, ts, ts_recebido, tipo, gravidade, "
            "descricao, detalhes, hash_anterior, hash) VALUES "
            "(:id, :sessao_id, :maquina_id, :ts, :ts_recebido, :tipo, :gravidade, "
            ":descricao, :detalhes, :hash_anterior, :hash)", registro)
        if not self._em_lote:
            self.db.commit()
        self._ultimo_hash[registro["sessao_id"]] = registro["hash"]
        registro["seq"] = cursor.lastrowid
        return self._para_fora(registro)

    def eventos(self, sessao_id, maquina_id=None, apos_seq=0, limite=5000,
                brutos=False) -> list[dict]:
        consulta = ("SELECT e.*, v.quando AS visto FROM eventos e "
                    "LEFT JOIN vistos v ON v.evento_id = e.id "
                    "WHERE e.sessao_id=? AND e.seq>?")
        parametros: list = [sessao_id, apos_seq]
        if maquina_id:
            consulta += " AND e.maquina_id=?"
            parametros.append(maquina_id)
        consulta += " ORDER BY e.seq LIMIT ?"
        parametros.append(limite)
        linhas = [dict(l) for l in self.db.execute(consulta, parametros)]
        return linhas if brutos else [self._para_fora(l) for l in linhas]

    @staticmethod
    def _para_fora(registro: dict) -> dict:
        saida = dict(registro)
        if isinstance(saida["detalhes"], str):
            try:
                saida["detalhes"] = json.loads(saida["detalhes"])
            except ValueError:                        # linha antiga gravada cortada: mostra, não quebra
                saida["detalhes"] = {"_ilegivel": saida["detalhes"][:500]}
        saida.setdefault("visto", None)
        return saida

    def eventos_recentes(self, sessao_id, limite=400) -> list[dict]:
        """Os ``limite`` eventos MAIS NOVOS da sessão, em ordem de chegada."""
        linhas = [dict(l) for l in self.db.execute(
            "SELECT e.*, v.quando AS visto FROM eventos e LEFT JOIN vistos v ON v.evento_id = e.id "
            "WHERE e.sessao_id=? ORDER BY e.seq DESC LIMIT ?", (sessao_id, limite))]
        return [self._para_fora(l) for l in reversed(linhas)]

    def contagem(self, sessao_id) -> dict[str, dict]:
        """Contadores por máquina calculados no próprio banco (sem carregar a sessão inteira)."""
        saida: dict[str, dict] = {}
        for l in self.db.execute(
                "SELECT e.maquina_id, SUM(e.gravidade='alerta') alertas, SUM(e.gravidade='aviso') avisos, "
                "SUM(e.gravidade='alerta' AND v.evento_id IS NULL) pendentes, MAX(e.seq) ultimo, "
                "MAX(CASE WHEN e.gravidade='alerta' THEN e.seq END) ultimo_alerta "
                "FROM eventos e LEFT JOIN vistos v ON v.evento_id = e.id "
                "WHERE e.sessao_id=? GROUP BY e.maquina_id", (sessao_id,)):
            saida[l["maquina_id"]] = {"alertas": l["alertas"] or 0, "avisos": l["avisos"] or 0,
                                      "pendentes": l["pendentes"] or 0,
                                      "ultimo": self._resumo_evento(l["ultimo"]),
                                      "ultimo_alerta": self._resumo_evento(l["ultimo_alerta"])}
        return saida

    def _resumo_evento(self, seq):
        if seq is None:
            return None
        l = self.db.execute("SELECT descricao, ts, gravidade FROM eventos WHERE seq=?", (seq,)).fetchone()
        return dict(l) if l else None

    def participou(self, sessao_id, maquina_id) -> bool:
        """A máquina esteve nesta sessão (mandou evento ou foi identificada)?"""
        return bool(self.db.execute(
            "SELECT 1 FROM eventos WHERE sessao_id=? AND maquina_id=? UNION "
            "SELECT 1 FROM participantes WHERE sessao_id=? AND maquina_id=? LIMIT 1",
            (sessao_id, maquina_id, sessao_id, maquina_id)).fetchone())

    def marcar_vistos(self, sessao_id, maquina_id=None, evento_id=None) -> int:
        """Professor deu "ciente". Não mexe no evento: anota à parte."""
        agora = time.time()
        if evento_id:
            ids = [evento_id]
        else:
            ids = [l["id"] for l in self.db.execute(
                "SELECT e.id FROM eventos e LEFT JOIN vistos v ON v.evento_id=e.id "
                "WHERE e.sessao_id=? AND e.maquina_id=? AND v.evento_id IS NULL",
                (sessao_id, maquina_id))]
        self.db.executemany("INSERT OR IGNORE INTO vistos (evento_id, quando) VALUES (?,?)",
                            [(i, agora) for i in ids])
        self.db.commit()
        return len(ids)

    def verificar_integridade(self, sessao_id) -> dict:
        """Refaz todos os carimbos da sessão e diz se o livro está intacto."""
        linhas = self.eventos(sessao_id, limite=10_000_000, brutos=True)
        integro, posicao = cadeia.verificar(linhas)
        saida = {"integro": integro, "total": len(linhas),
                 "falha_em": None if integro else linhas[posicao]["seq"],
                 "hash_final": linhas[-1]["hash"] if linhas else cadeia.HASH_INICIAL,
                 "lacre": None, "lacre_confere": None, "apos_lacre": 0}
        sessao = self.sessao(sessao_id)
        if sessao and sessao.get("hash_final"):
            total = sessao["total_eventos"] or 0
            no_lacre = linhas[total - 1]["hash"] if 0 < total <= len(linhas) else cadeia.HASH_INICIAL
            saida.update(lacre=sessao["hash_final"], lacre_confere=no_lacre == sessao["hash_final"],
                         apos_lacre=max(0, len(linhas) - total))
        return saida

    # --- capturas de tela ----------------------------------------------------
    def gravar_captura(self, sessao_id, maquina_id, arquivo) -> str:
        captura_id = uuid.uuid4().hex
        self.db.execute("INSERT INTO capturas (id, sessao_id, maquina_id, ts, arquivo) "
                        "VALUES (?,?,?,?,?)", (captura_id, sessao_id, maquina_id, time.time(), arquivo))
        self.db.commit()
        return captura_id

    def captura(self, captura_id) -> dict | None:
        linha = self.db.execute("SELECT * FROM capturas WHERE id=?", (captura_id,)).fetchone()
        return dict(linha) if linha else None
