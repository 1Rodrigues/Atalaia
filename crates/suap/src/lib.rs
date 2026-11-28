//! Cliente do SUAP do IFRN (API em `/api/`, documentada em `/api/docs/`).
//!
//! Por enquanto o Atalaia usa o SUAP para duas coisas: confirmar a matrícula e a senha do
//! professor e descobrir o que a API devolve para uma conta de servidor. Ninguém da equipe
//! tem uma conta de professor, então [`coletar`] faz a sequência de chamadas que o painel vai
//! precisar e guarda cada resposta. Antes de gravar, [`ocultar`] tira os dados pessoais:
//! o registro pode ser enviado à equipe sem expor ninguém.
//!
//! Nada aqui guarda a senha nem os tokens.

use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

/// Endereço do SUAP. `ATALAIA_SUAP_URL` troca o endereço (testes).
pub fn base_padrao() -> String {
    std::env::var("ATALAIA_SUAP_URL").unwrap_or_else(|_| "https://suap.ifrn.edu.br".into())
}

/// Uma chamada à API, com o corpo da resposta já sem dados pessoais.
#[derive(Clone, Debug)]
pub struct Chamada {
    pub metodo: &'static str,
    pub caminho: String,
    /// 0 quando não houve resposta (sem conexão, tempo esgotado).
    pub status: u16,
    pub ms: u128,
    pub corpo: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vinculo {
    pub tipo: String,
    pub categoria: String,
    pub cargo: String,
    pub campus: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diario {
    pub id: i64,
    pub ano_letivo: i64,
    pub periodo_letivo: i64,
    pub componente: String,
    pub locais: Vec<String>,
    pub horarios: Vec<String>,
    /// `None` quando a resposta não traz a lista de participantes.
    pub participantes: Option<usize>,
    /// (matrícula, nome) de cada participante que veio com matrícula. Só fica na memória do
    /// painel: nunca vai para o registro.
    pub alunos: Vec<(String, String)>,
}

/// O que o SUAP respondeu, já interpretado.
#[derive(Clone, Debug)]
pub struct Coleta {
    /// Nome para o painel (nome usual, ou o nome completo). Não vai para o registro.
    pub nome: String,
    pub tipo_usuario: String,
    pub vinculos: Vec<Vinculo>,
    pub diarios: Vec<Diario>,
    pub chamadas: Vec<Chamada>,
}

impl Coleta {
    /// Algum vínculo de servidor (o professor), pelo tipo do vínculo ou do usuário.
    pub fn servidor(&self) -> bool {
        let tem = |t: &str| t.to_lowercase().contains("servidor");
        tem(&self.tipo_usuario) || self.vinculos.iter().any(|v| tem(&v.tipo))
    }
}

#[derive(Clone, Debug)]
pub enum Falha {
    /// O SUAP recusou a matrícula ou a senha.
    Credenciais,
    /// Não houve resposta.
    SemConexao(String),
    /// O SUAP respondeu algo que o Atalaia não esperava.
    Resposta(String),
}

impl std::fmt::Display for Falha {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Falha::Credenciais => write!(f, "matrícula ou senha incorretas"),
            Falha::SemConexao(e) => write!(f, "sem conexão com o SUAP: {e}"),
            Falha::Resposta(e) => write!(f, "resposta inesperada do SUAP: {e}"),
        }
    }
}

struct Cliente {
    base: String,
    agente: ureq::Agent,
    token: Option<String>,
    chamadas: Vec<Chamada>,
}

impl Cliente {
    fn novo(base: &str) -> Self {
        let agente = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(8))
            .timeout(Duration::from_secs(20))
            .user_agent(concat!("Atalaia/", env!("CARGO_PKG_VERSION")))
            .build();
        Cliente { base: base.trim_end_matches('/').to_string(), agente, token: None, chamadas: Vec::new() }
    }

    /// Faz a chamada e guarda a resposta sem dados pessoais. `rotulo` é o caminho como vai para
    /// o registro (sem a matrícula, quando ela está no endereço).
    fn chamar(&mut self, metodo: &'static str, caminho: &str, rotulo: &str, corpo: Option<Value>) -> Result<(u16, Value), Falha> {
        let url = format!("{}{caminho}", self.base);
        let mut req = self.agente.request(metodo, &url).set("Accept", "application/json");
        if let Some(t) = &self.token {
            req = req.set("Authorization", &format!("Bearer {t}"));
        }
        let inicio = Instant::now();
        let resultado = match corpo {
            Some(c) => req.send_json(c),
            None => req.call(),
        };
        let (status, texto) = match resultado {
            Ok(r) => (r.status(), r.into_string().unwrap_or_default()),
            Err(ureq::Error::Status(s, r)) => (s, r.into_string().unwrap_or_default()),
            Err(ureq::Error::Transport(t)) => {
                let erro = t.to_string();
                self.chamadas.push(Chamada { metodo, caminho: rotulo.into(), status: 0, ms: inicio.elapsed().as_millis(), corpo: json!({ "erro": erro }) });
                return Err(Falha::SemConexao(erro));
            }
        };
        let valor = serde_json::from_str::<Value>(&texto).unwrap_or_else(|_| json!({ "texto_nao_json": formato(&texto) }));
        self.chamadas.push(Chamada { metodo, caminho: rotulo.into(), status, ms: inicio.elapsed().as_millis(), corpo: ocultar("", &valor) });
        Ok((status, valor))
    }

    fn get(&mut self, caminho: &str) -> Option<Value> {
        self.get_rotulado(caminho, caminho)
    }

    fn get_rotulado(&mut self, caminho: &str, rotulo: &str) -> Option<Value> {
        match self.chamar("GET", caminho, rotulo, None) {
            Ok((s, v)) if (200..300).contains(&s) => Some(v),
            _ => None,
        }
    }
}

/// Entra no SUAP e faz as chamadas que o painel do professor vai usar. Uma chamada que falha
/// (403, 404) não interrompe as outras: a falha também é informação. As chamadas feitas vêm
/// junto com a falha, para o registro.
pub fn coletar(base: &str, matricula: &str, senha: &str) -> Result<Coleta, (Falha, Vec<Chamada>)> {
    let mut c = Cliente::novo(base);
    let matricula = matricula.trim();

    // 1. Token (JWT): POST /api/token/pair {username, password} → {username, access, refresh}.
    let token = match c.chamar("POST", "/api/token/pair", "/api/token/pair", Some(json!({ "username": matricula, "password": senha }))) {
        Ok((200..=299, v)) => v.get("access").and_then(Value::as_str).map(str::to_string),
        Ok((400 | 401 | 403, _)) => return Err((Falha::Credenciais, c.chamadas)),
        Ok((s, _)) => return Err((Falha::Resposta(format!("token: HTTP {s}")), c.chamadas)),
        Err(f) => return Err((f, c.chamadas)),
    };
    let Some(token) = token else {
        return Err((Falha::Resposta("token: resposta sem \"access\"".into()), c.chamadas));
    };
    c.token = Some(token);

    // 2. Quem é: nome, tipo de usuário, campus.
    let eu = c.get("/api/rh/eu/").unwrap_or(Value::Null);
    let _ = c.get("/api/rh/meus-dados/");
    // 3. Vínculos: aluno ou servidor, com categoria e cargo.
    let vinculos = c.get("/api/rh/meus-vinculos/").map(|v| ler_vinculos(&v)).unwrap_or_default();

    // 4. Diários do professor: os abertos e os do período letivo mais recente.
    let mut diarios = c.get("/api/ensino/meus-diarios/").map(|v| ler_diarios(&v)).unwrap_or_default();
    if let Some((ano, periodo)) = c.get("/api/ensino/meus-periodos-letivos/").and_then(|v| periodo_mais_recente(&v)) {
        for d in c.get(&format!("/api/ensino/meus-diarios/{ano}/{periodo}/")).map(|v| ler_diarios(&v)).unwrap_or_default() {
            if !diarios.iter().any(|x| x.id == d.id) {
                diarios.push(d);
            }
        }
    }

    // 5. Alunos e professores de um diário: o painel precisa da lista de matrículas.
    if let Some(id) = diarios.first().map(|d| d.id) {
        let _ = c.get(&format!("/api/ensino/diarios/{id}/alunos/"));
        let _ = c.get(&format!("/api/ensino/diarios/{id}/professores/"));
    }

    // 6. A própria matrícula na busca de servidores (para conferir o formato da matrícula).
    let _ = c.get_rotulado(&format!("/api/rh/servidor-resumido/?matricula={matricula}"), &format!("/api/rh/servidor-resumido/?matricula={}", formato_de_codigo(matricula)));

    let texto = |k: &str| eu.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
    let nome = [texto("nome_usual"), texto("nome_social"), texto("nome")].into_iter().find(|n| !n.is_empty()).unwrap_or_default();
    Ok(Coleta { nome, tipo_usuario: texto("tipo_usuario"), vinculos, diarios, chamadas: c.chamadas })
}

fn resultados(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        _ => v.get("results").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default(),
    }
}

fn s(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(t)) => t.clone(),
        Some(Value::Null) | None => String::new(),
        Some(outro) => outro.to_string(),
    }
}

fn ler_vinculos(v: &Value) -> Vec<Vinculo> {
    resultados(v)
        .into_iter()
        .map(|x| {
            let d = x.get("detalhamento").unwrap_or(&Value::Null);
            Vinculo { tipo: s(x, "tipo"), categoria: s(d, "categoria"), cargo: s(d, "cargo"), campus: s(x, "campus") }
        })
        .collect()
}

fn ler_diarios(v: &Value) -> Vec<Diario> {
    resultados(v)
        .into_iter()
        .filter_map(|x| {
            Some(Diario {
                id: x.get("id")?.as_i64()?,
                ano_letivo: x.get("ano_letivo").and_then(Value::as_i64).unwrap_or(0),
                periodo_letivo: x.get("periodo_letivo").and_then(Value::as_i64).unwrap_or(0),
                componente: s(x, "componente_curricular"),
                locais: x.get("locais_de_aula").and_then(Value::as_array).map(|a| a.iter().filter_map(|l| l.as_str().map(str::to_string)).collect()).unwrap_or_default(),
                horarios: x
                    .get("horarios")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().map(|h| format!("{} {}", s(h, "dia"), s(h, "horario")).trim().to_string()).collect())
                    .unwrap_or_default(),
                participantes: x.get("participantes").and_then(Value::as_array).map(Vec::len),
                alunos: x
                    .get("participantes")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|p| {
                        let matricula = s(p, "matricula").trim().to_string();
                        let nome = [s(p, "nome_social"), s(p, "nome")].into_iter().map(|n| n.trim().to_string()).find(|n| !n.is_empty())
                            .unwrap_or_else(|| matricula.clone());
                        (!matricula.is_empty()).then_some((matricula, nome))
                    })
                    .collect(),
            })
        })
        .collect()
}

fn periodo_mais_recente(v: &Value) -> Option<(i64, i64)> {
    resultados(v)
        .into_iter()
        .filter_map(|p| Some((p.get("ano_letivo")?.as_i64()?, p.get("periodo_letivo")?.as_i64()?)))
        .max()
}

// ---------------------------------------------------------------- dados pessoais

/// Campos cujo valor fica no registro: tipos, cargos, disciplinas, salas e horários. O resto
/// (nomes, e-mails, CPF, matrículas, fotos, tokens, datas de nascimento) vira só o formato.
const MANTER: &[&str] = &[
    "tipo", "tipo_usuario", "categoria", "cargo", "campus", "campus_sigla", "estrangeiro", "ativo",
    "modalidade", "nivel_ensino", "curso", "ano_letivo", "periodo_letivo", "componente_curricular",
    "locais_de_aula", "data_inicio", "data_fim", "dia", "horario", "etapa", "quantidade", "count",
    "sala", "sigla", "status", "rotulo", "message", "detail", "code", "erro",
];

/// Códigos cujo formato interessa (quantos dígitos, se tem letras): `9` para dígito, `A` para letra.
const CODIGOS: &[&str] = &["matricula", "username", "identificacao", "identificador"];

/// Máximo de itens de uma lista no registro (as listas de alunos são longas e pessoais).
const ITENS: usize = 3;

/// Copia o JSON trocando os dados pessoais pelo formato deles. `chave` é o campo onde o valor
/// está (para listas, o campo da lista).
pub fn ocultar(chave: &str, v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), ocultar(k, x))).collect::<Map<_, _>>()),
        Value::Array(a) => {
            let mut saida: Vec<Value> = a.iter().take(ITENS).map(|x| ocultar(chave, x)).collect();
            if a.len() > ITENS {
                saida.push(Value::String(format!("‹mais {} itens›", a.len() - ITENS)));
            }
            Value::Array(saida)
        }
        Value::String(t) if MANTER.contains(&chave) => Value::String(t.clone()),
        Value::String(t) if CODIGOS.contains(&chave) => Value::String(format!("‹{}›", formato_de_codigo(t))),
        Value::String(t) if chave == "next" || chave == "previous" => Value::String(sem_query(t)),
        Value::String(t) => Value::String(formato(t)),
        outro => outro.clone(),
    }
}

/// "20231094010001" → "99999999999999"; "abc123" → "AAA999". Outros caracteres ficam.
pub fn formato_de_codigo(t: &str) -> String {
    t.chars().map(|c| if c.is_ascii_digit() { '9' } else if c.is_alphabetic() { 'A' } else { c }).collect()
}

fn sem_query(t: &str) -> String {
    match t.split_once('?') {
        Some((antes, q)) => format!("{antes}?{}", q.split('&').map(|p| p.split_once('=').map(|(k, _)| format!("{k}=…")).unwrap_or_else(|| p.into())).collect::<Vec<_>>().join("&")),
        None => t.into(),
    }
}

/// O formato de um texto pessoal, sem o conteúdo.
fn formato(t: &str) -> String {
    if t.is_empty() {
        return String::new();
    }
    if let Some((_, dominio)) = t.rsplit_once('@')
        && !dominio.contains(' ')
    {
        return format!("‹e-mail›@{dominio}");
    }
    if let Some(resto) = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://")) {
        return format!("‹endereço em {}›", resto.split('/').next().unwrap_or(""));
    }
    let n = t.chars().count();
    if t.chars().all(|c| c.is_ascii_digit()) {
        return format!("‹{n} dígitos›");
    }
    let partes = t.split_whitespace().count();
    if partes > 1 {
        return format!("‹texto: {partes} palavras›");
    }
    format!("‹texto: {n} {}›", if n == 1 { "caractere" } else { "caracteres" })
}

// ---------------------------------------------------------------- registro

/// O registro para a equipe: um resumo do que veio e cada chamada, sem dados pessoais.
/// O nome do professor não entra.
pub fn registro(base: &str, resultado: &Result<Coleta, (Falha, Vec<Chamada>)>) -> Value {
    let (resumo, chamadas) = match resultado {
        Ok(c) => (
            json!({
                "entrou": true,
                "servidor": c.servidor(),
                "tipo_usuario": c.tipo_usuario,
                "vinculos": c.vinculos.iter().map(|v| json!({ "tipo": v.tipo, "categoria": v.categoria, "cargo": v.cargo, "campus": v.campus })).collect::<Vec<_>>(),
                "diarios": c.diarios.iter().map(|d| json!({
                    "id": d.id, "ano_letivo": d.ano_letivo, "periodo_letivo": d.periodo_letivo,
                    "componente": d.componente, "locais": d.locais, "horarios": d.horarios, "participantes": d.participantes,
                })).collect::<Vec<_>>(),
            }),
            &c.chamadas,
        ),
        Err((f, ch)) => (json!({ "entrou": false, "falha": f.to_string() }), ch),
    };
    json!({
        "gerado_em": chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        "suap": base,
        "atalaia": env!("CARGO_PKG_VERSION"),
        "aviso": "Sem senha e sem tokens. Nomes, e-mails, CPF, matrículas, fotos e datas aparecem só como formato.",
        "resumo": resumo,
        "chamadas": chamadas.iter().map(|c| json!({
            "metodo": c.metodo, "caminho": c.caminho, "status": c.status, "ms": c.ms as u64, "resposta": c.corpo,
        })).collect::<Vec<_>>(),
    })
}

/// Nome do arquivo do registro, com a data e a hora.
pub fn nome_do_registro() -> String {
    format!("suap-registro-{}", chrono::Local::now().format("%Y-%m-%d-%H%M%S"))
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn ocultar_tira_os_dados_pessoais_e_deixa_a_estrutura() {
        let eu = json!({
            "nome": "Maria da Silva Souza", "nome_usual": "Maria Souza", "cpf": "123.456.789-00",
            "email": "maria.souza@ifrn.edu.br", "foto": "https://suap.ifrn.edu.br/media/fotos/x.jpg",
            "tipo_usuario": "Servidor", "campus": "PF", "data_de_nascimento": "1980-01-02",
            "identificacao": "1234567", "matricula": "1234567"
        });
        let o = ocultar("", &eu);
        assert_eq!(o["nome"], "‹texto: 4 palavras›");
        assert_eq!(o["cpf"], "‹texto: 14 caracteres›");
        assert_eq!(o["email"], "‹e-mail›@ifrn.edu.br");
        assert_eq!(o["foto"], "‹endereço em suap.ifrn.edu.br›");
        assert_eq!(o["tipo_usuario"], "Servidor");
        assert_eq!(o["campus"], "PF");
        assert_eq!(o["data_de_nascimento"], "‹texto: 10 caracteres›");
        assert_eq!(o["identificacao"], "‹9999999›");
        let texto = o.to_string();
        for pessoal in ["Maria", "Souza", "123.456", "1234567", "1980"] {
            assert!(!texto.contains(pessoal), "{pessoal} vazou: {texto}");
        }
    }

    #[test]
    fn listas_longas_ficam_com_tres_itens() {
        let v = json!({ "participantes": (0..40).map(|i| json!({ "nome": format!("Aluno {i}"), "matricula": format!("2025109400{i:04}") })).collect::<Vec<_>>() });
        let o = ocultar("", &v);
        let a = o["participantes"].as_array().unwrap();
        assert_eq!(a.len(), 4);
        assert_eq!(a[0]["matricula"], "‹99999999999999›");
        assert_eq!(a[3], "‹mais 37 itens›");
    }

    #[test]
    fn diarios_e_vinculos_sao_lidos_do_formato_documentado() {
        let d = json!({ "count": 1, "next": null, "previous": null, "results": [{
            "id": 77, "ano_letivo": 2026, "periodo_letivo": 2, "componente_curricular": "TEC.0001 - Programação",
            "locais_de_aula": ["Laboratório 03"], "horarios": [{ "dia": "Seg", "horario": "07:00 - 08:30" }],
            "participantes": [{ "nome": "A", "matricula": "1" }, { "nome": "B", "matricula": "2" }]
        }]});
        let lidos = ler_diarios(&d);
        assert_eq!(lidos.len(), 1);
        assert_eq!(lidos[0].locais, vec!["Laboratório 03"]);
        assert_eq!(lidos[0].horarios, vec!["Seg 07:00 - 08:30"]);
        assert_eq!(lidos[0].participantes, Some(2));
        assert_eq!(lidos[0].alunos, vec![("1".to_string(), "A".to_string()), ("2".to_string(), "B".to_string())]);
        let v = json!({ "results": [{ "id": 1, "identificador": "1234567", "tipo": "Servidor", "campus": "PF", "estrangeiro": false,
            "detalhamento": { "cargo": "Professor EBTT", "categoria": "docente" } }] });
        assert_eq!(ler_vinculos(&v), vec![Vinculo { tipo: "Servidor".into(), categoria: "docente".into(), cargo: "Professor EBTT".into(), campus: "PF".into() }]);
        assert_eq!(periodo_mais_recente(&json!({ "results": [{ "ano_letivo": 2025, "periodo_letivo": 2 }, { "ano_letivo": 2026, "periodo_letivo": 1 }] })), Some((2026, 1)));
    }

    #[test]
    fn sem_conexao_e_falha_de_conexao() {
        // Porta fechada no próprio computador: recusa na hora.
        let r = coletar("http://127.0.0.1:9", "1234567", "x");
        assert!(matches!(r, Err((Falha::SemConexao(_), ref ch)) if ch.len() == 1 && ch[0].status == 0));
    }
}
