//! Banco da central (SQLite, um arquivo só). Porte de `atalaia/painel/banco.py`.
//!
//! A tabela `eventos` é só de acrescentar: gatilhos recusam `UPDATE` e `DELETE`, e cada linha
//! carrega o hash da anterior (`cadeia.rs`). O "visto" do professor fica em outra tabela.
//! O esquema é o mesmo do painel Python, com algumas colunas a mais; um banco antigo é
//! completado ao abrir.

use crate::{agora, cadeia, pareamento, politica};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

const ESQUEMA: &str = "
CREATE TABLE IF NOT EXISTS config (chave TEXT PRIMARY KEY, valor TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS maquinas (
    id TEXT PRIMARY KEY, hostname TEXT, so TEXT, versao TEXT, apelido TEXT,
    primeiro_contato REAL, ultimo_contato REAL
);
CREATE TABLE IF NOT EXISTS sessoes (
    id TEXT PRIMARY KEY, nome TEXT, turma TEXT, professor TEXT,
    inicio REAL, fim REAL, limite REAL, politica TEXT, lista TEXT
);
CREATE TABLE IF NOT EXISTS participantes (
    sessao_id TEXT, maquina_id TEXT, matricula TEXT, nome TEXT, usuario_so TEXT,
    PRIMARY KEY (sessao_id, maquina_id)
);
CREATE TABLE IF NOT EXISTS eventos (
    seq INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT UNIQUE,
    sessao_id TEXT, maquina_id TEXT, ts REAL, ts_recebido REAL,
    tipo TEXT, gravidade TEXT, descricao TEXT, detalhes TEXT,
    hash_anterior TEXT, hash TEXT
);
CREATE INDEX IF NOT EXISTS eventos_sessao ON eventos (sessao_id, seq);
CREATE TABLE IF NOT EXISTS vistos (evento_id TEXT PRIMARY KEY, quando REAL);
CREATE TABLE IF NOT EXISTS capturas (id TEXT PRIMARY KEY, sessao_id TEXT, maquina_id TEXT, ts REAL, arquivo TEXT);
CREATE TABLE IF NOT EXISTS participacoes (
    sessao_id TEXT NOT NULL, matricula TEXT NOT NULL, maquina_id TEXT NOT NULL, estado TEXT NOT NULL,
    inicio REAL, atualizado REAL, confirmada REAL, entregue_em REAL, entrega_id TEXT,
    PRIMARY KEY (sessao_id, matricula)
);
CREATE TABLE IF NOT EXISTS autorizacoes (
    id TEXT PRIMARY KEY, sessao_id TEXT NOT NULL, matricula TEXT NOT NULL, maquina_anterior TEXT NOT NULL,
    maquina_destino TEXT NOT NULL, motivo TEXT, estado TEXT NOT NULL, criada REAL, decidida REAL, consumida REAL
);
CREATE INDEX IF NOT EXISTS autorizacoes_sessao ON autorizacoes (sessao_id, matricula, estado);
CREATE TRIGGER IF NOT EXISTS eventos_sem_alterar BEFORE UPDATE ON eventos
BEGIN SELECT RAISE(ABORT, 'o registro de eventos nao pode ser alterado'); END;
CREATE TRIGGER IF NOT EXISTS eventos_sem_apagar BEFORE DELETE ON eventos
BEGIN SELECT RAISE(ABORT, 'o registro de eventos nao pode ser apagado'); END;
";

/// Colunas acrescentadas depois do primeiro esquema: (tabela, coluna, tipo). As do lacre têm o
/// mesmo nome no painel Python.
const COLUNAS_NOVAS: [(&str, &str, &str); 10] = [
    ("sessoes", "responsavel", "TEXT"),
    ("sessoes", "pausas_seg", "REAL DEFAULT 0"),
    ("sessoes", "hash_final", "TEXT"),
    ("sessoes", "total_eventos", "INTEGER"),
    ("maquinas", "laboratorio", "TEXT"),
    ("maquinas", "pc", "INTEGER"),
    ("maquinas", "local_manual", "INTEGER DEFAULT 0"),
    ("sessoes", "pausada_em", "REAL"),
    ("sessoes", "duracao_min", "INTEGER"),
    ("participantes", "nome_origem", "TEXT"),
];

/// De onde veio o nome do participante (`participantes.nome_origem`). Só `LISTA` e `PROFESSOR`
/// são conferidos; os outros vêm da máquina do aluno e aparecem marcados no painel e no
/// relatório. Sem origem (banco antigo), vale como conferido se houver lista.
pub mod origem {
    /// Lista da turma.
    pub const LISTA: &str = "lista";
    /// O professor associou a máquina ao aluno.
    pub const PROFESSOR: &str = "professor";
    /// Nome completo da conta do Windows (a conta é a matrícula).
    pub const WINDOWS: &str = "windows";
    /// O aluno digitou no app, porque a matrícula não está na lista.
    pub const ALUNO: &str = "aluno";
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sessao {
    pub id: String,
    pub nome: String,
    pub turma: String,
    pub professor: String,
    pub inicio: f64,
    pub fim: Option<f64>,
    /// Prazo máximo: o agente encerra sozinho se a central sumir. Duração + 30 min, até 12 h.
    pub limite: f64,
    pub duracao_min: u32,
    pub politica: Value,
    /// Lista da turma (matrícula → nome). Nunca vai para as máquinas dos estudantes.
    pub lista: BTreeMap<String, String>,
    pub pausada_em: Option<f64>,
    /// Segundos de pausa já encerrados (a pausa em curso conta só na retomada).
    pub pausas_seg: f64,
}

impl Sessao {
    /// Quando a avaliação deve acabar: início + duração (com o tempo acrescentado) + pausas.
    /// Diferente do `limite`, que é o prazo máximo de segurança do agente.
    pub fn fim_previsto(&self) -> f64 {
        self.inicio + self.duracao_min as f64 * 60.0 + self.pausas_seg
    }

    /// O que vai para o agente (sem a lista da turma). `turma` e `professor` são para o app do
    /// aluno mostrar.
    pub fn para_agente(&self) -> Value {
        json!({"id": self.id, "nome": self.nome, "turma": self.turma, "professor": self.professor,
               "inicio": self.inicio, "limite": self.limite, "fim_previsto": self.fim_previsto(),
               "politica": self.politica, "pausada": self.pausada_em.is_some()})
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Participante {
    pub matricula: Option<String>,
    pub nome: Option<String>,
    pub usuario_so: Option<String>,
    /// Ver [`origem`].
    pub nome_origem: Option<String>,
}

impl Participante {
    /// O nome não foi conferido com a lista da turma nem dado pelo professor.
    pub fn nome_nao_conferido(&self) -> bool {
        matches!(
            self.nome_origem.as_deref(),
            Some(origem::WINDOWS | origem::ALUNO)
        )
    }
}

/// Estados de uma participação (`participacoes.estado`): a prova de um aluno numa avaliação.
pub mod estado_participacao {
    /// O aluno está fazendo a prova na máquina da participação.
    pub const EM_ANDAMENTO: &str = "em_andamento";
    /// Foi interrompida (outra máquina, reinício, saída da conta): só volta com o professor.
    pub const AGUARDANDO: &str = "aguardando_autorizacao";
    /// O aluno entregou: é final, não reabre.
    pub const ENTREGUE: &str = "entregue";
}

/// Estados de um pedido de volta (`autorizacoes.estado`). Só `PENDENTE` e `AUTORIZADA` estão
/// vivos; os outros são finais.
pub mod estado_autorizacao {
    pub const PENDENTE: &str = "pendente";
    /// O professor autorizou; vale uma vez, para a máquina que pediu.
    pub const AUTORIZADA: &str = "autorizada";
    pub const CONSUMIDA: &str = "consumida";
    pub const RECUSADA: &str = "recusada";
    /// Outro pedido (ou a volta à máquina anterior) tomou o lugar deste.
    pub const SUBSTITUIDA: &str = "substituida";
    /// A avaliação acabou ou o aluno entregou antes de o pedido ser usado.
    pub const INVALIDADA: &str = "invalidada";
}

/// A participação de um aluno numa avaliação: uma por matrícula, presa a uma máquina.
#[derive(Clone, Debug, PartialEq)]
pub struct Participacao {
    pub sessao_id: String,
    pub matricula: String,
    /// Máquina em que a prova está (ou estava, se interrompida).
    pub maquina_id: String,
    /// Ver [`estado_participacao`].
    pub estado: String,
    pub inicio: f64,
    /// O aluno leu o aviso ("Estou ciente") nesta participação.
    pub confirmada: Option<f64>,
    pub entregue_em: Option<f64>,
    /// Id do evento `entrega` que valeu.
    pub entrega_id: Option<String>,
}

/// Pedido de volta de uma participação interrompida, decidido pelo professor.
#[derive(Clone, Debug, PartialEq)]
pub struct Autorizacao {
    pub id: String,
    pub sessao_id: String,
    pub matricula: String,
    pub maquina_anterior: String,
    pub maquina_destino: String,
    pub motivo: String,
    /// Ver [`estado_autorizacao`].
    pub estado: String,
    pub criada: f64,
}

#[derive(Clone, Debug)]
pub struct MaquinaSalva {
    pub id: String,
    pub hostname: String,
    pub so: String,
    pub versao: String,
    pub apelido: Option<String>,
    pub local: Option<(String, u32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Evento {
    pub seq: i64,
    pub id: String,
    pub sessao_id: String,
    pub maquina_id: String,
    pub ts: f64,
    pub ts_recebido: f64,
    pub tipo: String,
    pub gravidade: String,
    pub descricao: String,
    pub detalhes: Value,
    pub hash: String,
    pub visto: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct ResumoSessao {
    pub sessao: Sessao,
    pub eventos: u64,
    /// Eventos de gravidade "alerta" e "aviso" vindos das máquinas (o painel só registra "info").
    pub alertas: u64,
    pub avisos: u64,
    pub maquinas: u64,
    /// Participações (alunos que entraram), ou, em registro anterior a elas, matrículas
    /// diferentes identificadas nas máquinas.
    pub presentes: u64,
    /// Participações entregues (ou, em registro anterior a elas, máquinas com `entrega`).
    pub entregas: u64,
    /// Lacre do encerramento: (total de eventos, último hash). `None` com a avaliação aberta.
    pub lacre: Option<(u64, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Integridade {
    /// A cadeia confere do primeiro ao último evento **e** passa pelo lacre do encerramento.
    pub integro: bool,
    pub total: usize,
    /// `seq` do primeiro evento que não confere.
    pub falha_em: Option<i64>,
    pub hash_final: String,
    /// Hash gravado no encerramento (`None` com a avaliação aberta).
    pub lacre: Option<String>,
    /// O evento de número `total_eventos` ainda tem o hash do lacre. `false` = apagaram ou
    /// trocaram eventos e refizeram a cadeia.
    pub lacre_confere: Option<bool>,
    /// Eventos que chegaram depois do encerramento (entrega atrasada de máquina sem rede).
    pub apos_lacre: usize,
}

/// Tamanho máximo do texto de `detalhes`; acima disso fica só uma amostra.
pub const LIMITE_DETALHES: usize = 4000;

pub struct Banco {
    db: Connection,
    ultimo_hash: HashMap<String, String>,
}

type R<T> = Result<T, String>;

fn erro(e: rusqlite::Error) -> String {
    format!("banco: {e}")
}

impl Banco {
    pub fn abrir(arquivo: &Path) -> R<Banco> {
        let db = Connection::open(arquivo).map_err(erro)?;
        db.pragma_update(None, "journal_mode", "WAL")
            .map_err(erro)?;
        db.pragma_update(None, "synchronous", "NORMAL")
            .map_err(erro)?;
        db.execute_batch(ESQUEMA).map_err(erro)?;
        for (tabela, coluna, tipo) in COLUNAS_NOVAS {
            let existe: bool = db
                .prepare(&format!(
                    "SELECT 1 FROM pragma_table_info('{tabela}') WHERE name = ?1"
                ))
                .and_then(|mut c| c.exists([coluna]))
                .map_err(erro)?;
            if !existe {
                db.execute_batch(&format!("ALTER TABLE {tabela} ADD COLUMN {coluna} {tipo}"))
                    .map_err(erro)?;
            }
        }
        Ok(Banco {
            db,
            ultimo_hash: HashMap::new(),
        })
    }

    // ------------------------------------------------------------------ configuração
    pub fn config(&self, chave: &str) -> Option<Value> {
        self.db
            .query_row("SELECT valor FROM config WHERE chave = ?1", [chave], |l| {
                l.get::<_, String>(0)
            })
            .optional()
            .ok()
            .flatten()
            .and_then(|texto| serde_json::from_str(&texto).ok())
    }

    pub fn salvar_config(&self, chave: &str, valor: &Value) -> R<()> {
        self.db
            .execute(
                "INSERT INTO config (chave, valor) VALUES (?1, ?2) \
                      ON CONFLICT(chave) DO UPDATE SET valor = excluded.valor",
                params![chave, valor.to_string()],
            )
            .map(|_| ())
            .map_err(erro)
    }

    /// Segredo do laboratório; criado na primeira execução.
    pub fn token(&self) -> R<String> {
        if let Some(token) = self
            .config("token")
            .and_then(|v| v.as_str().map(str::to_string))
        {
            return Ok(token);
        }
        let token = pareamento::novo_token();
        self.salvar_config("token", &json!(token))?;
        Ok(token)
    }

    /// Troca o segredo do laboratório: as chaves de instalação antigas deixam de valer, e os
    /// PCs instalados com elas só voltam depois de instalados com a chave nova.
    pub fn trocar_token(&self) -> R<String> {
        let token = pareamento::novo_token();
        self.salvar_config("token", &json!(token))?;
        Ok(token)
    }

    pub fn atribuir_responsavel(&self, sessao: &str, responsavel: &str) -> R<()> {
        self.db.execute("UPDATE sessoes SET responsavel = ?2 WHERE id = ?1 AND responsavel IS NULL",
            params![sessao, responsavel]).map_err(erro)?;
        Ok(())
    }

    pub fn responsavel(&self, sessao: &str) -> R<Option<String>> {
        self.db.query_row("SELECT responsavel FROM sessoes WHERE id = ?1", [sessao],
            |r| r.get::<_, Option<String>>(0)).optional().map(Option::flatten).map_err(erro)
    }

    pub fn sessao_da_captura(&self, captura: &str) -> R<Option<String>> {
        self.db.query_row("SELECT sessao_id FROM capturas WHERE id = ?1", [captura], |r| r.get(0))
            .optional().map_err(erro)
    }

    pub fn politica(&self) -> Value {
        politica::normalizar(&self.config("politica").unwrap_or_else(politica::padrao))
    }

    // ------------------------------------------------------------------ máquinas
    /// Cadastra ou atualiza a máquina. O lugar informado pelo agente só vale se o professor
    /// ainda não tiver movido a máquina à mão.
    pub fn registrar_maquina(
        &self,
        id: &str,
        hostname: &str,
        so: &str,
        versao: &str,
        local: Option<&(String, u32)>,
    ) -> R<()> {
        let agora = agora();
        self.db
            .execute(
                "INSERT INTO maquinas (id, hostname, so, versao, primeiro_contato, ultimo_contato) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5) ON CONFLICT(id) DO UPDATE SET \
                 hostname = excluded.hostname, so = excluded.so, versao = excluded.versao, \
                 ultimo_contato = excluded.ultimo_contato",
                params![id, hostname, so, versao, agora],
            )
            .map_err(erro)?;
        if let Some((laboratorio, pc)) = local {
            self.db
                .execute(
                    "UPDATE maquinas SET laboratorio = ?2, pc = ?3 \
                          WHERE id = ?1 AND COALESCE(local_manual, 0) = 0",
                    params![id, laboratorio, pc],
                )
                .map_err(erro)?;
        }
        Ok(())
    }

    pub fn maquinas(&self) -> R<Vec<MaquinaSalva>> {
        let mut consulta = self
            .db
            .prepare("SELECT id, hostname, so, versao, apelido, laboratorio, pc FROM maquinas ORDER BY hostname")
            .map_err(erro)?;
        let linhas = consulta
            .query_map([], |l| {
                let laboratorio: Option<String> = l.get(5)?;
                let pc: Option<u32> = l.get(6)?;
                Ok(MaquinaSalva {
                    id: l.get(0)?,
                    hostname: l.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    so: l.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    versao: l.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    apelido: l.get(4)?,
                    local: laboratorio.zip(pc),
                })
            })
            .map_err(erro)?;
        linhas.collect::<Result<_, _>>().map_err(erro)
    }

    /// O professor põe a máquina num lugar (ou tira, com `None`). Vale mais que o da instalação.
    pub fn mover(&self, id: &str, local: Option<&(String, u32)>) -> R<()> {
        self.db
            .execute(
                "UPDATE maquinas SET laboratorio = ?2, pc = ?3, local_manual = 1 WHERE id = ?1",
                params![id, local.map(|l| &l.0), local.map(|l| l.1)],
            )
            .map(|_| ())
            .map_err(erro)
    }

    pub fn apelidar(&self, id: &str, apelido: Option<&str>) -> R<()> {
        self.db
            .execute(
                "UPDATE maquinas SET apelido = ?2 WHERE id = ?1",
                params![id, apelido.filter(|a| !a.is_empty())],
            )
            .map(|_| ())
            .map_err(erro)
    }

    /// Tira a máquina da sala; os eventos já gravados ficam.
    pub fn esquecer_maquina(&self, id: &str) -> R<()> {
        self.db
            .execute("DELETE FROM maquinas WHERE id = ?1", [id])
            .map(|_| ())
            .map_err(erro)
    }

    // ------------------------------------------------------------------ sessões
    pub fn criar_sessao(
        &self,
        nome: &str,
        turma: &str,
        professor: &str,
        duracao_min: u32,
        politica: Value,
        lista: BTreeMap<String, String>,
    ) -> R<Sessao> {
        let inicio = agora();
        let sessao = Sessao {
            id: pareamento::aleatorio_hex(16),
            nome: nome.into(),
            turma: turma.into(),
            professor: professor.into(),
            inicio,
            fim: None,
            limite: inicio + (duracao_min.max(5) + 30).min(720) as f64 * 60.0,
            duracao_min,
            politica,
            lista,
            pausada_em: None,
            pausas_seg: 0.0,
        };
        self.db
            .execute(
                "INSERT INTO sessoes (id, nome, turma, professor, inicio, fim, limite, politica, lista, duracao_min) \
                 VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, ?7, ?8, ?9)",
                params![sessao.id, nome, turma, professor, inicio, sessao.limite, sessao.politica.to_string(),
                        json!(sessao.lista).to_string(), duracao_min],
            )
            .map_err(erro)?;
        Ok(sessao)
    }

    /// Fecha a avaliação e grava o lacre (último hash e total de eventos), uma vez só.
    pub fn encerrar_sessao(&self, id: &str) -> R<f64> {
        let fim = agora();
        self.db
            .execute(
                "UPDATE sessoes SET fim = ?2, pausada_em = NULL WHERE id = ?1 AND fim IS NULL",
                params![id, fim],
            )
            .map_err(erro)?;
        self.db
            .execute(
                "UPDATE sessoes SET \
                 hash_final = COALESCE((SELECT hash FROM eventos WHERE sessao_id = ?1 ORDER BY seq DESC LIMIT 1), ?2), \
                 total_eventos = (SELECT COUNT(*) FROM eventos WHERE sessao_id = ?1) \
                 WHERE id = ?1 AND hash_final IS NULL",
                params![id, cadeia::HASH_INICIAL],
            )
            .map_err(erro)?;
        Ok(fim)
    }

    /// A máquina esteve nesta avaliação (mandou evento ou foi identificada)?
    pub fn participou(&self, sessao_id: &str, maquina_id: &str) -> bool {
        self.db
            .prepare(
                "SELECT 1 FROM eventos WHERE sessao_id = ?1 AND maquina_id = ?2 \
                 UNION SELECT 1 FROM participantes WHERE sessao_id = ?1 AND maquina_id = ?2 LIMIT 1",
            )
            .and_then(|mut c| c.exists([sessao_id, maquina_id]))
            .unwrap_or(false)
    }

    pub fn atualizar_sessao(&self, sessao: &Sessao) -> R<()> {
        self.db
            .execute("UPDATE sessoes SET politica = ?2, limite = ?3, pausada_em = ?4, duracao_min = ?5, pausas_seg = ?6 WHERE id = ?1",
                     params![sessao.id, sessao.politica.to_string(), sessao.limite, sessao.pausada_em, sessao.duracao_min,
                             sessao.pausas_seg])
            .map(|_| ())
            .map_err(erro)
    }

    fn ler_sessao(l: &Row) -> rusqlite::Result<Sessao> {
        let texto = |i: usize| -> rusqlite::Result<String> {
            Ok(l.get::<_, Option<String>>(i)?.unwrap_or_default())
        };
        let limite: f64 = l.get(6)?;
        let inicio: f64 = l.get(4)?;
        Ok(Sessao {
            id: l.get(0)?,
            nome: texto(1)?,
            turma: texto(2)?,
            professor: texto(3)?,
            inicio,
            fim: l.get(5)?,
            limite,
            politica: serde_json::from_str(&texto(7)?).unwrap_or_else(|_| json!({})),
            lista: serde_json::from_str(&texto(8)?).unwrap_or_default(),
            pausada_em: l.get(9)?,
            pausas_seg: l.get::<_, Option<f64>>(11)?.unwrap_or(0.0),
            duracao_min: l
                .get::<_, Option<u32>>(10)?
                .unwrap_or(((limite - inicio) / 60.0 - 30.0).max(5.0) as u32),
        })
    }

    const COLUNAS_SESSAO: &'static str =
        "id, nome, turma, professor, inicio, fim, limite, politica, lista, pausada_em, duracao_min, pausas_seg";

    pub fn sessao(&self, id: &str) -> R<Option<Sessao>> {
        self.db
            .query_row(
                &format!("SELECT {} FROM sessoes WHERE id = ?1", Self::COLUNAS_SESSAO),
                [id],
                Self::ler_sessao,
            )
            .optional()
            .map_err(erro)
    }

    pub fn sessao_ativa(&self) -> R<Option<Sessao>> {
        self.db
            .query_row(
                &format!(
                    "SELECT {} FROM sessoes WHERE fim IS NULL ORDER BY inicio DESC LIMIT 1",
                    Self::COLUNAS_SESSAO
                ),
                [],
                Self::ler_sessao,
            )
            .optional()
            .map_err(erro)
    }

    pub fn sessoes(&self) -> R<Vec<ResumoSessao>> {
        let mut consulta = self
            .db
            .prepare(&format!(
                "SELECT {} FROM sessoes ORDER BY inicio DESC LIMIT 200",
                Self::COLUNAS_SESSAO
            ))
            .map_err(erro)?;
        let sessoes: Vec<Sessao> = consulta
            .query_map([], Self::ler_sessao)
            .map_err(erro)?
            .collect::<Result<_, _>>()
            .map_err(erro)?;
        sessoes
            .into_iter()
            .map(|sessao| {
                let (eventos, alertas, avisos, maquinas, entregas) = self
                    .db
                    .query_row(
                        "SELECT COUNT(*), COALESCE(SUM(gravidade = 'alerta' AND maquina_id <> 'painel'), 0), \
                         COALESCE(SUM(gravidade = 'aviso' AND maquina_id <> 'painel'), 0), \
                         COUNT(DISTINCT CASE WHEN maquina_id <> 'painel' THEN maquina_id END), \
                         COUNT(DISTINCT CASE WHEN tipo = 'entrega' THEN maquina_id END) \
                         FROM eventos WHERE sessao_id = ?1",
                        [&sessao.id],
                        |l| {
                            let n = |i: usize| -> rusqlite::Result<u64> { Ok(l.get::<_, i64>(i)?.max(0) as u64) };
                            Ok((n(0)?, n(1)?, n(2)?, n(3)?, n(4)?))
                        },
                    )
                    .map_err(erro)?;
                let presentes = self
                    .db
                    .query_row(
                        "SELECT COUNT(DISTINCT matricula) FROM participantes \
                         WHERE sessao_id = ?1 AND matricula IS NOT NULL AND matricula <> ''",
                        [&sessao.id],
                        |l| l.get::<_, i64>(0),
                    )
                    .map_err(erro)?
                    .max(0) as u64;
                // Com participações (centrais desde a participação única), conta quem fez a
                // prova, não as máquinas: o aluno que trocou de computador conta uma vez.
                let (participacoes, entregues) = self
                    .db
                    .query_row(
                        "SELECT COUNT(*), COALESCE(SUM(estado = ?2), 0) FROM participacoes WHERE sessao_id = ?1",
                        params![&sessao.id, estado_participacao::ENTREGUE],
                        |l| Ok((l.get::<_, i64>(0)?.max(0) as u64, l.get::<_, i64>(1)?.max(0) as u64)),
                    )
                    .map_err(erro)?;
                let (presentes, entregas) = if participacoes > 0 { (participacoes, entregues) } else { (presentes, entregas) };
                let lacre = self
                    .db
                    .query_row("SELECT total_eventos, hash_final FROM sessoes WHERE id = ?1", [&sessao.id], |l| {
                        Ok((l.get::<_, Option<i64>>(0)?, l.get::<_, Option<String>>(1)?))
                    })
                    .map_err(erro)?;
                let lacre = match lacre {
                    (Some(total), Some(hash)) => Some((total.max(0) as u64, hash)),
                    _ => None,
                };
                Ok(ResumoSessao { sessao, eventos, alertas, avisos, maquinas, presentes, entregas, lacre })
            })
            .collect()
    }

    /// Apaga de vez uma avaliação encerrada: a sessão, os eventos, os vistos, os participantes e
    /// o registro das capturas. Devolve os arquivos de captura, para quem chamou apagar do disco.
    ///
    /// Editar ou apagar eventos soltos continua recusado pelos gatilhos. Aqui a cadeia inteira da
    /// sessão sai de uma vez (prazo de guarda ou pedido do professor), numa transação que suspende
    /// o gatilho de apagar só para isso; as cadeias das outras sessões não mudam.
    pub fn apagar_sessao(&mut self, id: &str) -> R<Vec<String>> {
        let encerrada: Option<bool> = self
            .db
            .query_row(
                "SELECT fim IS NOT NULL FROM sessoes WHERE id = ?1",
                [id],
                |l| l.get(0),
            )
            .optional()
            .map_err(erro)?;
        match encerrada {
            None => return Ok(Vec::new()),
            Some(false) => return Err("a avaliação ainda está em andamento".into()),
            Some(true) => {}
        }
        let arquivos: Vec<String> = {
            let mut consulta = self
                .db
                .prepare("SELECT arquivo FROM capturas WHERE sessao_id = ?1")
                .map_err(erro)?;
            let linhas = consulta
                .query_map([id], |l| l.get::<_, Option<String>>(0))
                .map_err(erro)?;
            linhas.filter_map(|l| l.ok().flatten()).collect()
        };
        let tx = self.db.unchecked_transaction().map_err(erro)?;
        tx.execute_batch("DROP TRIGGER IF EXISTS eventos_sem_apagar")
            .map_err(erro)?;
        tx.execute(
            "DELETE FROM vistos WHERE evento_id IN (SELECT id FROM eventos WHERE sessao_id = ?1)",
            [id],
        )
        .map_err(erro)?;
        tx.execute("DELETE FROM eventos WHERE sessao_id = ?1", [id])
            .map_err(erro)?;
        tx.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS eventos_sem_apagar BEFORE DELETE ON eventos \
             BEGIN SELECT RAISE(ABORT, 'o registro de eventos nao pode ser apagado'); END;",
        )
        .map_err(erro)?;
        tx.execute("DELETE FROM participantes WHERE sessao_id = ?1", [id])
            .map_err(erro)?;
        tx.execute("DELETE FROM participacoes WHERE sessao_id = ?1", [id])
            .map_err(erro)?;
        tx.execute("DELETE FROM autorizacoes WHERE sessao_id = ?1", [id])
            .map_err(erro)?;
        tx.execute("DELETE FROM capturas WHERE sessao_id = ?1", [id])
            .map_err(erro)?;
        tx.execute("DELETE FROM sessoes WHERE id = ?1", [id])
            .map_err(erro)?;
        tx.commit().map_err(erro)?;
        self.ultimo_hash.remove(id);
        Ok(arquivos)
    }

    /// Avaliações encerradas antes de `antes` (segundos desde 1970), da mais antiga à mais recente.
    pub fn encerradas_antes(&self, antes: f64) -> R<Vec<String>> {
        let mut consulta = self
            .db
            .prepare("SELECT id FROM sessoes WHERE fim IS NOT NULL AND fim < ?1 ORDER BY fim")
            .map_err(erro)?;
        let linhas = consulta
            .query_map([antes], |l| l.get::<_, String>(0))
            .map_err(erro)?;
        linhas.collect::<Result<_, _>>().map_err(erro)
    }

    // ------------------------------------------------------------------ participantes
    /// Associa a máquina ao estudante; `None` mantém o valor anterior.
    /// Grava quem está na máquina. `None` mantém o que já estava; `nome_origem` acompanha o nome.
    pub fn identificar(
        &self,
        sessao_id: &str,
        maquina_id: &str,
        matricula: Option<&str>,
        nome: Option<&str>,
        usuario_so: Option<&str>,
        nome_origem: Option<&str>,
    ) -> R<()> {
        let atual = self
            .participante(sessao_id, maquina_id)?
            .unwrap_or_default();
        self.db
            .execute(
                "INSERT OR REPLACE INTO participantes (sessao_id, maquina_id, matricula, nome, usuario_so, nome_origem) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    sessao_id,
                    maquina_id,
                    matricula.map(str::to_string).or(atual.matricula),
                    nome.map(str::to_string).or(atual.nome),
                    usuario_so.map(str::to_string).or(atual.usuario_so),
                    nome_origem.map(str::to_string).or(atual.nome_origem),
                ],
            )
            .map(|_| ())
            .map_err(erro)
    }

    pub fn participante(&self, sessao_id: &str, maquina_id: &str) -> R<Option<Participante>> {
        self.db
            .query_row(
                "SELECT matricula, nome, usuario_so, nome_origem FROM participantes WHERE sessao_id = ?1 AND maquina_id = ?2",
                [sessao_id, maquina_id],
                |l| Ok(Participante { matricula: l.get(0)?, nome: l.get(1)?, usuario_so: l.get(2)?, nome_origem: l.get(3)? }),
            )
            .optional()
            .map_err(erro)
    }

    pub fn participantes(&self, sessao_id: &str) -> R<HashMap<String, Participante>> {
        let mut consulta = self
            .db
            .prepare("SELECT maquina_id, matricula, nome, usuario_so, nome_origem FROM participantes WHERE sessao_id = ?1")
            .map_err(erro)?;
        let linhas = consulta
            .query_map([sessao_id], |l| {
                Ok((
                    l.get(0)?,
                    Participante {
                        matricula: l.get(1)?,
                        nome: l.get(2)?,
                        usuario_so: l.get(3)?,
                        nome_origem: l.get(4)?,
                    },
                ))
            })
            .map_err(erro)?;
        linhas.collect::<Result<_, _>>().map_err(erro)
    }

    // ------------------------------------------------------------------ participações
    const COLUNAS_PARTICIPACAO: &'static str =
        "sessao_id, matricula, maquina_id, estado, inicio, confirmada, entregue_em, entrega_id";

    fn ler_participacao(l: &Row) -> rusqlite::Result<Participacao> {
        Ok(Participacao {
            sessao_id: l.get(0)?,
            matricula: l.get(1)?,
            maquina_id: l.get(2)?,
            estado: l.get(3)?,
            inicio: l.get::<_, Option<f64>>(4)?.unwrap_or_default(),
            confirmada: l.get(5)?,
            entregue_em: l.get(6)?,
            entrega_id: l.get(7)?,
        })
    }

    pub fn participacao(&self, sessao_id: &str, matricula: &str) -> R<Option<Participacao>> {
        self.db
            .query_row(
                &format!(
                    "SELECT {} FROM participacoes WHERE sessao_id = ?1 AND matricula = ?2",
                    Self::COLUNAS_PARTICIPACAO
                ),
                [sessao_id, matricula],
                Self::ler_participacao,
            )
            .optional()
            .map_err(erro)
    }

    pub fn participacoes(&self, sessao_id: &str) -> R<Vec<Participacao>> {
        let mut consulta = self
            .db
            .prepare(&format!(
                "SELECT {} FROM participacoes WHERE sessao_id = ?1 ORDER BY inicio",
                Self::COLUNAS_PARTICIPACAO
            ))
            .map_err(erro)?;
        let linhas = consulta
            .query_map([sessao_id], Self::ler_participacao)
            .map_err(erro)?;
        linhas.collect::<Result<_, _>>().map_err(erro)
    }

    /// Primeira entrada do aluno nesta avaliação, na máquina dada. `false` se a participação já
    /// existia: duas primeiras entradas ao mesmo tempo não criam duas provas.
    pub fn abrir_participacao(
        &self,
        sessao_id: &str,
        matricula: &str,
        maquina_id: &str,
    ) -> R<bool> {
        let agora = agora();
        self.db
            .execute(
                "INSERT OR IGNORE INTO participacoes (sessao_id, matricula, maquina_id, estado, inicio, atualizado) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![sessao_id, matricula, maquina_id, estado_participacao::EM_ANDAMENTO, agora],
            )
            .map(|n| n == 1)
            .map_err(erro)
    }

    /// Muda o estado da participação, e a máquina com `maquina_id`. Uma participação entregue
    /// nunca sai desse estado. `false` se nada mudou.
    pub fn mudar_participacao(
        &self,
        sessao_id: &str,
        matricula: &str,
        estado: &str,
        maquina_id: Option<&str>,
    ) -> R<bool> {
        self.db
            .execute(
                "UPDATE participacoes SET estado = ?3, maquina_id = COALESCE(?4, maquina_id), atualizado = ?5 \
                 WHERE sessao_id = ?1 AND matricula = ?2 AND estado <> ?6",
                params![sessao_id, matricula, estado, maquina_id, agora(), estado_participacao::ENTREGUE],
            )
            .map(|n| n == 1)
            .map_err(erro)
    }

    /// O aluno leu o aviso na máquina da participação.
    pub fn confirmar_participacao(
        &self,
        sessao_id: &str,
        matricula: &str,
        maquina_id: &str,
    ) -> R<()> {
        self.db
            .execute(
                "UPDATE participacoes SET confirmada = COALESCE(confirmada, ?4) \
                      WHERE sessao_id = ?1 AND matricula = ?2 AND maquina_id = ?3",
                params![sessao_id, matricula, maquina_id, agora()],
            )
            .map(|_| ())
            .map_err(erro)
    }

    /// Desfaz uma primeira entrada que o aluno negou ("Não sou eu") antes de ler o aviso.
    pub fn desfazer_participacao(
        &self,
        sessao_id: &str,
        matricula: &str,
        maquina_id: &str,
    ) -> R<bool> {
        self.db
            .execute("DELETE FROM participacoes WHERE sessao_id = ?1 AND matricula = ?2 AND maquina_id = ?3 \
                      AND estado = ?4 AND confirmada IS NULL",
                     params![sessao_id, matricula, maquina_id, estado_participacao::EM_ANDAMENTO])
            .map(|n| n == 1)
            .map_err(erro)
    }

    /// Entrega final: só a participação em andamento, na máquina dada. `false` se já estava
    /// entregue (ou é de outra máquina): a segunda entrega não conta.
    pub fn entregar(
        &self,
        sessao_id: &str,
        matricula: &str,
        maquina_id: &str,
        evento_id: &str,
        quando: f64,
    ) -> R<bool> {
        let tx = self.db.unchecked_transaction().map_err(erro)?;
        let mudou = tx
            .execute(
                "UPDATE participacoes SET estado = ?4, entregue_em = ?5, entrega_id = ?6, atualizado = ?5 \
                 WHERE sessao_id = ?1 AND matricula = ?2 AND maquina_id = ?3 AND estado = ?7",
                params![sessao_id, matricula, maquina_id, estado_participacao::ENTREGUE, quando, evento_id,
                        estado_participacao::EM_ANDAMENTO],
            )
            .map_err(erro)?;
        if mudou == 1 {
            tx.execute("UPDATE autorizacoes SET estado = ?3, decidida = ?4 WHERE sessao_id = ?1 AND matricula = ?2 \
                        AND estado IN (?5, ?6)",
                       params![sessao_id, matricula, estado_autorizacao::INVALIDADA, quando,
                               estado_autorizacao::PENDENTE, estado_autorizacao::AUTORIZADA])
                .map_err(erro)?;
        }
        tx.commit().map_err(erro)?;
        Ok(mudou == 1)
    }

    // ------------------------------------------------------------------ pedidos de volta
    const COLUNAS_AUTORIZACAO: &'static str =
        "id, sessao_id, matricula, maquina_anterior, maquina_destino, motivo, estado, criada";

    fn ler_autorizacao(l: &Row) -> rusqlite::Result<Autorizacao> {
        Ok(Autorizacao {
            id: l.get(0)?,
            sessao_id: l.get(1)?,
            matricula: l.get(2)?,
            maquina_anterior: l.get(3)?,
            maquina_destino: l.get(4)?,
            motivo: l.get::<_, Option<String>>(5)?.unwrap_or_default(),
            estado: l.get(6)?,
            criada: l.get::<_, Option<f64>>(7)?.unwrap_or_default(),
        })
    }

    pub fn autorizacao(&self, id: &str) -> R<Option<Autorizacao>> {
        self.db
            .query_row(
                &format!(
                    "SELECT {} FROM autorizacoes WHERE id = ?1",
                    Self::COLUNAS_AUTORIZACAO
                ),
                [id],
                Self::ler_autorizacao,
            )
            .optional()
            .map_err(erro)
    }

    /// O pedido vivo (pendente ou autorizado) da participação, se houver: há no máximo um.
    pub fn autorizacao_viva(&self, sessao_id: &str, matricula: &str) -> R<Option<Autorizacao>> {
        self.db
            .query_row(
                &format!(
                    "SELECT {} FROM autorizacoes WHERE sessao_id = ?1 AND matricula = ?2 \
                                 AND estado IN (?3, ?4) ORDER BY criada DESC LIMIT 1",
                    Self::COLUNAS_AUTORIZACAO
                ),
                params![
                    sessao_id,
                    matricula,
                    estado_autorizacao::PENDENTE,
                    estado_autorizacao::AUTORIZADA
                ],
                Self::ler_autorizacao,
            )
            .optional()
            .map_err(erro)
    }

    /// Pedidos vivos da avaliação, do mais antigo ao mais novo.
    pub fn autorizacoes_vivas(&self, sessao_id: &str) -> R<Vec<Autorizacao>> {
        let mut consulta = self
            .db
            .prepare(&format!("SELECT {} FROM autorizacoes WHERE sessao_id = ?1 AND estado IN (?2, ?3) ORDER BY criada",
                              Self::COLUNAS_AUTORIZACAO))
            .map_err(erro)?;
        let linhas = consulta
            .query_map(
                params![
                    sessao_id,
                    estado_autorizacao::PENDENTE,
                    estado_autorizacao::AUTORIZADA
                ],
                Self::ler_autorizacao,
            )
            .map_err(erro)?;
        linhas.collect::<Result<_, _>>().map_err(erro)
    }

    /// Algum pedido desta participação já levou a prova para fora de `maquina_id`?
    pub fn saiu_da_maquina(&self, sessao_id: &str, matricula: &str, maquina_id: &str) -> R<bool> {
        self.db
            .prepare("SELECT 1 FROM autorizacoes WHERE sessao_id = ?1 AND matricula = ?2 AND maquina_anterior = ?3 \
                      AND maquina_destino <> ?3 AND estado = ?4")
            .and_then(|mut c| c.exists(params![sessao_id, matricula, maquina_id, estado_autorizacao::CONSUMIDA]))
            .map_err(erro)
    }

    /// Interrompe a participação e registra o pedido de volta em `destino`, numa transação: o
    /// pedido vivo para outra máquina é substituído. Devolve o pedido e se ele é novo (o mesmo
    /// pedido repetido pela mesma máquina não gera outro).
    pub fn pedir_volta(
        &self,
        sessao_id: &str,
        matricula: &str,
        anterior: &str,
        destino: &str,
        motivo: &str,
    ) -> R<(Autorizacao, bool)> {
        let tx = self.db.unchecked_transaction().map_err(erro)?;
        let agora = agora();
        let viva = tx
            .query_row(
                &format!(
                    "SELECT {} FROM autorizacoes WHERE sessao_id = ?1 AND matricula = ?2 \
                                 AND estado IN (?3, ?4) ORDER BY criada DESC LIMIT 1",
                    Self::COLUNAS_AUTORIZACAO
                ),
                params![
                    sessao_id,
                    matricula,
                    estado_autorizacao::PENDENTE,
                    estado_autorizacao::AUTORIZADA
                ],
                Self::ler_autorizacao,
            )
            .optional()
            .map_err(erro)?;
        if let Some(viva) = viva.filter(|v| v.maquina_destino == destino) {
            return Ok((viva, false));
        }
        tx.execute("UPDATE autorizacoes SET estado = ?3, decidida = ?4 WHERE sessao_id = ?1 AND matricula = ?2 \
                    AND estado IN (?5, ?6)",
                   params![sessao_id, matricula, estado_autorizacao::SUBSTITUIDA, agora,
                           estado_autorizacao::PENDENTE, estado_autorizacao::AUTORIZADA])
            .map_err(erro)?;
        let mudou = tx
            .execute("UPDATE participacoes SET estado = ?3, atualizado = ?4 WHERE sessao_id = ?1 AND matricula = ?2 \
                      AND estado <> ?5",
                     params![sessao_id, matricula, estado_participacao::AGUARDANDO, agora, estado_participacao::ENTREGUE])
            .map_err(erro)?;
        if mudou != 1 {
            return Err("a participação já foi entregue ou não existe".into());
        }
        let pedido = Autorizacao {
            id: pareamento::aleatorio_hex(16),
            sessao_id: sessao_id.into(),
            matricula: matricula.into(),
            maquina_anterior: anterior.into(),
            maquina_destino: destino.into(),
            motivo: motivo.into(),
            estado: estado_autorizacao::PENDENTE.into(),
            criada: agora,
        };
        tx.execute("INSERT INTO autorizacoes (id, sessao_id, matricula, maquina_anterior, maquina_destino, motivo, estado, criada) \
                    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                   params![pedido.id, sessao_id, matricula, anterior, destino, motivo, pedido.estado, agora])
            .map_err(erro)?;
        tx.commit().map_err(erro)?;
        Ok((pedido, true))
    }

    /// Passa o pedido de um dos estados `de` para `para`. `false` se ele já estava em outro.
    pub fn decidir_volta(&self, id: &str, de: &[&str], para: &str) -> R<bool> {
        let lista = de
            .iter()
            .map(|e| format!("'{}'", e.replace('\'', "")))
            .collect::<Vec<_>>()
            .join(", ");
        let coluna = if para == estado_autorizacao::CONSUMIDA {
            "consumida"
        } else {
            "decidida"
        };
        self.db
            .execute(&format!("UPDATE autorizacoes SET estado = ?2, {coluna} = ?3 WHERE id = ?1 AND estado IN ({lista})"),
                     params![id, para, agora()])
            .map(|n| n == 1)
            .map_err(erro)
    }

    /// Usa a autorização: a prova passa para a máquina que pediu, uma vez só, numa transação.
    pub fn consumir_volta(&self, pedido: &Autorizacao) -> R<bool> {
        let tx = self.db.unchecked_transaction().map_err(erro)?;
        let agora = agora();
        let usada = tx
            .execute(
                "UPDATE autorizacoes SET estado = ?2, consumida = ?3 WHERE id = ?1 AND estado = ?4",
                params![
                    pedido.id,
                    estado_autorizacao::CONSUMIDA,
                    agora,
                    estado_autorizacao::AUTORIZADA
                ],
            )
            .map_err(erro)?;
        if usada != 1 {
            return Ok(false);
        }
        let mudou = tx
            .execute(
                "UPDATE participacoes SET estado = ?3, maquina_id = ?4, atualizado = ?5 \
                      WHERE sessao_id = ?1 AND matricula = ?2 AND estado = ?6",
                params![
                    pedido.sessao_id,
                    pedido.matricula,
                    estado_participacao::EM_ANDAMENTO,
                    pedido.maquina_destino,
                    agora,
                    estado_participacao::AGUARDANDO
                ],
            )
            .map_err(erro)?;
        if mudou != 1 {
            return Ok(false); // a transação cai sem o `commit`: a autorização continua como estava
        }
        tx.commit().map_err(erro)?;
        Ok(true)
    }

    /// Fim da avaliação: nenhum pedido continua valendo.
    pub fn invalidar_voltas(&self, sessao_id: &str) -> R<usize> {
        self.db
            .execute("UPDATE autorizacoes SET estado = ?2, decidida = ?3 WHERE sessao_id = ?1 AND estado IN (?4, ?5)",
                     params![sessao_id, estado_autorizacao::INVALIDADA, agora(), estado_autorizacao::PENDENTE,
                             estado_autorizacao::AUTORIZADA])
            .map_err(erro)
    }

    // ------------------------------------------------------------------ eventos
    fn hash_da_sessao(&mut self, sessao_id: &str) -> R<String> {
        if let Some(hash) = self.ultimo_hash.get(sessao_id) {
            return Ok(hash.clone());
        }
        let hash = self
            .db
            .query_row(
                "SELECT hash FROM eventos WHERE sessao_id = ?1 ORDER BY seq DESC LIMIT 1",
                [sessao_id],
                |l| l.get::<_, String>(0),
            )
            .optional()
            .map_err(erro)?
            .unwrap_or_else(|| cadeia::HASH_INICIAL.to_string());
        self.ultimo_hash.insert(sessao_id.to_string(), hash.clone());
        Ok(hash)
    }

    /// Acrescenta um evento à cadeia da sessão. `None` se o `id` já existia (reentrega).
    pub fn gravar_evento(&mut self, evento: &Value, maquina_id: &str) -> R<Option<Evento>> {
        let id = evento["id"].as_str().unwrap_or_default();
        let repetido = self
            .db
            .prepare("SELECT 1 FROM eventos WHERE id = ?1")
            .and_then(|mut c| c.exists([id]));
        if id.is_empty() || repetido.map_err(erro)? {
            return Ok(None);
        }
        let sessao_id = evento["sessao_id"].as_str().unwrap_or_default().to_string();
        let mut detalhes = if evento["detalhes"].is_object() {
            evento["detalhes"].clone()
        } else {
            json!({})
        };
        let mut texto_detalhes = detalhes_como_python(&detalhes);
        let tamanho = texto_detalhes.chars().count();
        if tamanho > LIMITE_DETALHES {
            // Cortar o JSON no meio estragaria a leitura: fica uma amostra marcada.
            detalhes = json!({"truncado": true, "tamanho": tamanho, "amostra": cortar(&texto_detalhes, 500)});
            texto_detalhes = detalhes_como_python(&detalhes);
        }
        let mut registro = json!({
            "id": id,
            "sessao_id": sessao_id,
            "maquina_id": maquina_id,
            "ts": evento["ts"].as_f64().unwrap_or_else(agora),
            "ts_recebido": agora(),
            "tipo": cortar(evento["tipo"].as_str().unwrap_or("?"), 60),
            "gravidade": evento["gravidade"].as_str().unwrap_or("info"),
            "descricao": cortar(evento["descricao"].as_str().unwrap_or_default(), 500),
            "detalhes": texto_detalhes,
        });
        let anterior = self.hash_da_sessao(&sessao_id)?;
        let hash = cadeia::calcular_hash(&anterior, &registro);
        registro["hash_anterior"] = json!(anterior);
        registro["hash"] = json!(hash);
        let r = &registro;
        let texto = |campo: &str| r[campo].as_str().unwrap_or_default().to_string();
        self.db
            .execute(
                "INSERT INTO eventos (id, sessao_id, maquina_id, ts, ts_recebido, tipo, gravidade, descricao, \
                 detalhes, hash_anterior, hash) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    texto("id"), texto("sessao_id"), texto("maquina_id"), r["ts"].as_f64(), r["ts_recebido"].as_f64(),
                    texto("tipo"), texto("gravidade"), texto("descricao"), texto("detalhes"), texto("hash_anterior"),
                    texto("hash")
                ],
            )
            .map_err(erro)?;
        self.ultimo_hash.insert(sessao_id, hash);
        let seq = self.db.last_insert_rowid();
        Ok(Some(Evento {
            seq,
            id: texto("id"),
            sessao_id: texto("sessao_id"),
            maquina_id: texto("maquina_id"),
            ts: r["ts"].as_f64().unwrap_or_default(),
            ts_recebido: r["ts_recebido"].as_f64().unwrap_or_default(),
            tipo: texto("tipo"),
            gravidade: texto("gravidade"),
            descricao: texto("descricao"),
            detalhes,
            hash: texto("hash"),
            visto: None,
        }))
    }

    pub fn eventos(&self, sessao_id: &str, maquina_id: Option<&str>) -> R<Vec<Evento>> {
        let mut consulta = self
            .db
            .prepare(
                "SELECT e.seq, e.id, e.sessao_id, e.maquina_id, e.ts, e.ts_recebido, e.tipo, e.gravidade, \
                 e.descricao, e.detalhes, e.hash, v.quando FROM eventos e LEFT JOIN vistos v ON v.evento_id = e.id \
                 WHERE e.sessao_id = ?1 AND (?2 IS NULL OR e.maquina_id = ?2) ORDER BY e.seq",
            )
            .map_err(erro)?;
        let linhas = consulta
            .query_map(params![sessao_id, maquina_id], |l| {
                let detalhes: Option<String> = l.get(9)?;
                Ok(Evento {
                    seq: l.get(0)?,
                    id: l.get(1)?,
                    sessao_id: l.get(2)?,
                    maquina_id: l.get(3)?,
                    ts: l.get(4)?,
                    ts_recebido: l.get(5)?,
                    tipo: l.get(6)?,
                    gravidade: l.get(7)?,
                    descricao: l.get(8)?,
                    detalhes: detalhes
                        .and_then(|d| serde_json::from_str(&d).ok())
                        .unwrap_or_else(|| json!({})),
                    hash: l.get(10)?,
                    visto: l.get(11)?,
                })
            })
            .map_err(erro)?;
        linhas.collect::<Result<_, _>>().map_err(erro)
    }

    /// Professor deu "ciente" nos eventos ainda não vistos da máquina. Não mexe no evento.
    pub fn marcar_vistos(&self, sessao_id: &str, maquina_id: &str) -> R<usize> {
        self.db
            .execute(
                "INSERT OR IGNORE INTO vistos (evento_id, quando) SELECT e.id, ?3 FROM eventos e \
                 LEFT JOIN vistos v ON v.evento_id = e.id \
                 WHERE e.sessao_id = ?1 AND e.maquina_id = ?2 AND v.evento_id IS NULL",
                params![sessao_id, maquina_id, agora()],
            )
            .map_err(erro)
    }

    /// Refaz todos os hashes da sessão e diz se o registro está intacto. `Err` se a sessão não
    /// existe.
    pub fn verificar_integridade(&self, sessao_id: &str) -> R<Integridade> {
        let lacre: (Option<String>, Option<i64>) = self
            .db
            .query_row(
                "SELECT hash_final, total_eventos FROM sessoes WHERE id = ?1",
                [sessao_id],
                |l| Ok((l.get(0)?, l.get(1)?)),
            )
            .optional()
            .map_err(erro)?
            .ok_or_else(|| "avaliação não encontrada".to_string())?;
        let mut consulta = self
            .db
            .prepare(&format!("SELECT seq, {}, hash_anterior, hash FROM eventos WHERE sessao_id = ?1 ORDER BY seq",
                              cadeia::CAMPOS.join(", ")))
            .map_err(erro)?;
        let linhas: Vec<(i64, Value)> = consulta
            .query_map([sessao_id], |l| {
                let mut registro = serde_json::Map::new();
                for (i, campo) in cadeia::CAMPOS
                    .iter()
                    .chain(["hash_anterior", "hash"].iter())
                    .enumerate()
                {
                    let valor = match l.get_ref(i + 1)? {
                        rusqlite::types::ValueRef::Null => Value::Null,
                        rusqlite::types::ValueRef::Integer(n) => json!(n as f64),
                        rusqlite::types::ValueRef::Real(f) => json!(f),
                        rusqlite::types::ValueRef::Text(t) => json!(String::from_utf8_lossy(t)),
                        rusqlite::types::ValueRef::Blob(_) => Value::Null,
                    };
                    registro.insert(campo.to_string(), valor);
                }
                Ok((l.get(0)?, Value::Object(registro)))
            })
            .map_err(erro)?
            .collect::<Result<_, _>>()
            .map_err(erro)?;
        let registros: Vec<Value> = linhas.iter().map(|(_, r)| r.clone()).collect();
        let resultado = cadeia::verificar(&registros);
        let (lacre, lacre_confere, apos_lacre) = match lacre {
            (Some(hash), total) => {
                let total = total.unwrap_or(0).max(0) as usize;
                let no_lacre = match total {
                    0 => Some(cadeia::HASH_INICIAL.to_string()),
                    n => registros
                        .get(n - 1)
                        .and_then(|r| r["hash"].as_str().map(str::to_string)),
                };
                let confere = no_lacre.as_deref() == Some(hash.as_str());
                (
                    Some(hash),
                    Some(confere),
                    registros.len().saturating_sub(total),
                )
            }
            (None, _) => (None, None, 0),
        };
        Ok(Integridade {
            integro: resultado.is_ok() && lacre_confere != Some(false),
            lacre,
            lacre_confere,
            apos_lacre,
            total: linhas.len(),
            falha_em: resultado.err().map(|posicao| linhas[posicao].0),
            hash_final: registros
                .last()
                .and_then(|r| r["hash"].as_str().map(str::to_string))
                .unwrap_or_else(|| cadeia::HASH_INICIAL.to_string()),
        })
    }

    // ------------------------------------------------------------------ capturas
    pub fn gravar_captura(&self, sessao_id: &str, maquina_id: &str, arquivo: &str) -> R<String> {
        let id = pareamento::aleatorio_hex(16);
        self.db
            .execute("INSERT INTO capturas (id, sessao_id, maquina_id, ts, arquivo) VALUES (?1, ?2, ?3, ?4, ?5)",
                     params![id, sessao_id, maquina_id, agora(), arquivo])
            .map_err(erro)?;
        Ok(id)
    }

    pub fn captura(&self, id: &str) -> R<Option<String>> {
        self.db
            .query_row("SELECT arquivo FROM capturas WHERE id = ?1", [id], |l| {
                l.get(0)
            })
            .optional()
            .map_err(erro)
    }
}

/// Corta em `limite` caracteres (não bytes), como o fatiamento do Python.
fn cortar(texto: &str, limite: usize) -> String {
    texto.chars().take(limite).collect()
}

/// `json.dumps(detalhes, ensure_ascii=False, sort_keys=True)`: com espaço depois de `,` e `:`,
/// como o painel Python gravava. Assim o texto guardado é o mesmo nos dois.
fn detalhes_como_python(valor: &Value) -> String {
    match valor {
        Value::Object(mapa) => {
            let itens: Vec<String> = mapa
                .iter()
                .map(|(k, v)| format!("{}: {}", Value::String(k.clone()), detalhes_como_python(v)))
                .collect();
            format!("{{{}}}", itens.join(", "))
        }
        Value::Array(lista) => format!(
            "[{}]",
            lista
                .iter()
                .map(detalhes_como_python)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        outro => outro.to_string(),
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    fn banco() -> Banco {
        Banco::abrir(Path::new(":memory:")).unwrap()
    }

    #[test]
    fn registro_so_de_acrescentar_e_cadeia_confere() {
        let mut b = banco();
        let s = b
            .criar_sessao(
                "Prova",
                "TADS",
                "Prof",
                60,
                politica::padrao(),
                BTreeMap::new(),
            )
            .unwrap();
        for i in 0..3 {
            let e = json!({"id": format!("e{i}"), "sessao_id": s.id, "ts": agora(), "tipo": "teste",
                           "gravidade": "alerta", "descricao": "ação", "detalhes": {"b": 1, "a": "ç"}});
            assert!(b.gravar_evento(&e, "m1").unwrap().is_some());
        }
        let repetido = json!({"id": "e0", "sessao_id": s.id, "ts": 0.0, "tipo": "x", "gravidade": "info", "descricao": ""});
        assert!(b.gravar_evento(&repetido, "m1").unwrap().is_none());
        let integridade = b.verificar_integridade(&s.id).unwrap();
        assert!(integridade.integro && integridade.total == 3);
        assert!(b
            .db
            .execute("UPDATE eventos SET descricao = 'x'", [])
            .is_err());
        assert!(b.db.execute("DELETE FROM eventos", []).is_err());
        // Tirando o gatilho e mexendo numa linha, a conferência aponta onde.
        b.db.execute_batch(
            "DROP TRIGGER eventos_sem_alterar; UPDATE eventos SET descricao = 'x' WHERE id = 'e1'",
        )
        .unwrap();
        let integridade = b.verificar_integridade(&s.id).unwrap();
        assert_eq!(
            (integridade.integro, integridade.falha_em),
            (false, Some(2))
        );
    }

    #[test]
    fn resumo_conta_o_que_esta_no_registro() {
        let mut b = banco();
        let lista: BTreeMap<String, String> = [
            ("1".to_string(), "Ana".to_string()),
            ("2".into(), "Bia".into()),
        ]
        .into();
        let s = b
            .criar_sessao(
                "Prova 1",
                "POO · Programação",
                "Prof",
                60,
                politica::padrao(),
                lista,
            )
            .unwrap();
        let evento = |id: &str, tipo: &str, gravidade: &str| json!({"id": id, "sessao_id": s.id, "ts": agora(), "tipo": tipo, "gravidade": gravidade, "descricao": "x"});
        b.identificar(&s.id, "m1", Some("1"), Some("Ana"), None, None)
            .unwrap();
        b.identificar(&s.id, "m2", None, None, Some("aluno"), None)
            .unwrap();
        b.gravar_evento(&evento("a", "processo_bloqueado", "alerta"), "m1")
            .unwrap();
        b.gravar_evento(&evento("b", "site_bloqueado", "aviso"), "m1")
            .unwrap();
        b.gravar_evento(&evento("c", "entrega", "info"), "m1")
            .unwrap();
        b.gravar_evento(&evento("d", "sessao_iniciada", "info"), "painel")
            .unwrap();
        let aberta = &b.sessoes().unwrap()[0];
        assert_eq!(
            (
                aberta.eventos,
                aberta.alertas,
                aberta.avisos,
                aberta.presentes,
                aberta.entregas
            ),
            (4, 1, 1, 1, 1)
        );
        assert!(aberta.lacre.is_none() && aberta.sessao.fim.is_none());
        b.encerrar_sessao(&s.id).unwrap();
        let encerrada = &b.sessoes().unwrap()[0];
        assert_eq!(encerrada.lacre.as_ref().map(|l| l.0), Some(4));
        assert_eq!(encerrada.sessao.lista.len(), 2);
    }

    #[test]
    fn apagar_tira_a_sessao_inteira_e_so_ela() {
        let mut b = banco();
        let evento = |sessao: &str, id: &str| json!({"id": id, "sessao_id": sessao, "ts": agora(), "tipo": "t", "gravidade": "info", "descricao": ""});
        let velha = b
            .criar_sessao(
                "Velha",
                "A · B",
                "Prof",
                60,
                politica::padrao(),
                BTreeMap::new(),
            )
            .unwrap();
        b.gravar_evento(&evento(&velha.id, "v1"), "m1").unwrap();
        b.gravar_captura(&velha.id, "m1", "/tmp/nao-existe.jpg")
            .unwrap();
        // Aberta não se apaga.
        assert!(b.apagar_sessao(&velha.id).is_err());
        b.encerrar_sessao(&velha.id).unwrap();
        let nova = b
            .criar_sessao(
                "Nova",
                "A · B",
                "Prof",
                60,
                politica::padrao(),
                BTreeMap::new(),
            )
            .unwrap();
        b.gravar_evento(&evento(&nova.id, "n1"), "m1").unwrap();
        assert_eq!(
            b.encerradas_antes(agora() + 1.0).unwrap(),
            vec![velha.id.clone()]
        );
        assert_eq!(
            b.apagar_sessao(&velha.id).unwrap(),
            vec!["/tmp/nao-existe.jpg".to_string()]
        );
        assert!(b.sessao(&velha.id).unwrap().is_none());
        assert!(b.eventos(&velha.id, None).unwrap().is_empty());
        // A outra sessão segue íntegra, e o gatilho voltou.
        assert!(b.verificar_integridade(&nova.id).unwrap().integro);
        assert!(b.db.execute("DELETE FROM eventos", []).is_err());
        assert_eq!(b.sessoes().unwrap().len(), 1);
    }

    #[test]
    fn fim_previsto_soma_tempo_acrescentado_e_pausas() {
        let b = banco();
        let mut s = b
            .criar_sessao(
                "Prova",
                "TADS",
                "Prof",
                60,
                politica::padrao(),
                BTreeMap::new(),
            )
            .unwrap();
        assert_eq!(s.fim_previsto(), s.inicio + 3600.0);
        s.duracao_min += 10;
        s.pausas_seg += 90.0;
        b.atualizar_sessao(&s).unwrap();
        let lida = b.sessao(&s.id).unwrap().unwrap();
        assert_eq!(lida.fim_previsto(), s.inicio + 4290.0);
        assert_eq!(lida.para_agente()["fim_previsto"], 4290.0 + s.inicio);
        assert!(lida.limite > lida.fim_previsto());
    }

    #[test]
    fn detalhes_iguais_ao_python() {
        assert_eq!(
            detalhes_como_python(&json!({"pid": 42, "b": [1, "x"], "a": {"c": null}})),
            r#"{"a": {"c": null}, "b": [1, "x"], "pid": 42}"#
        );
    }

    #[test]
    fn lugar_manual_vence_o_da_instalacao() {
        let b = banco();
        let lab3 = ("LAB3".to_string(), 12);
        b.registrar_maquina("m1", "pc", "Windows", "0.3.0", Some(&lab3))
            .unwrap();
        assert_eq!(b.maquinas().unwrap()[0].local, Some(lab3.clone()));
        b.mover("m1", Some(&("LAB4".to_string(), 2))).unwrap();
        b.registrar_maquina("m1", "pc", "Windows", "0.3.0", Some(&lab3))
            .unwrap();
        assert_eq!(
            b.maquinas().unwrap()[0].local,
            Some(("LAB4".to_string(), 2))
        );
    }
}
