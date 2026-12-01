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

pub mod oauth;

/// Um token ou senha: nunca aparece em `Debug`, em logs nem no registro.
#[derive(Clone, PartialEq, Eq)]
pub struct Segredo(pub String);

impl std::fmt::Debug for Segredo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "‹segredo›")
    }
}

/// Como o professor entrou.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entrada {
    /// Matrícula e senha digitadas no Atalaia (`/api/token/pair`, JWT de 24 h).
    Senha,
    /// Pelo navegador, no site do SUAP (OAuth2 com PKCE, token de 10 h).
    Navegador,
}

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

/// Uma aula da semana no diário. No SUAP real vem uma entrada por aula de 45 minutos, com o
/// dia por extenso: `{"dia": "Sexta", "horario": "16:30 - 17:15"}`.
#[derive(Clone, Debug, PartialEq)]
pub struct Horario {
    pub dia: String,
    pub horario: String,
}

/// Aluno do diário: só o que a lista da sala usa (sem e-mail nem foto).
#[derive(Clone, Debug, PartialEq)]
pub struct Participante {
    pub nome: String,
    pub matricula: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diario {
    pub id: i64,
    /// No SUAP real vem um código interno (73, por exemplo), não o ano: não serve para montar
    /// o caminho `meus-diarios/{ano}/{periodo}/`.
    pub ano_letivo: i64,
    pub periodo_letivo: i64,
    /// `"TEC.0164 - Seminário de Orientação de Projeto Integrador (Curso 405) - Graduação [30 h/40 Aulas]"`.
    pub componente: String,
    /// `"Laboratório 05 - DIATINF - Informática (CNAT)"`.
    pub locais: Vec<String>,
    pub horarios: Vec<Horario>,
    /// `None` quando nem o diário nem `diarios/{id}/alunos/` trouxeram a lista.
    pub participantes: Option<Vec<Participante>>,
}

/// O que o SUAP respondeu, já interpretado.
#[derive(Clone, Debug)]
pub struct Coleta {
    /// Nome para o painel (nome usual, ou o nome completo). Não vai para o registro.
    pub nome: String,
    /// Matrícula (`identificacao` de `/api/rh/eu/`): na entrada pelo navegador, o Atalaia não a
    /// conhece antes. Não vai para o registro.
    pub matricula: String,
    pub tipo_usuario: String,
    pub vinculos: Vec<Vinculo>,
    pub diarios: Vec<Diario>,
    pub chamadas: Vec<Chamada>,
    pub entrada: Entrada,
    /// O token OAuth, para encerrá-lo ao sair (`oauth::revogar`). `None` na entrada por senha.
    pub token: Option<Segredo>,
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
    /// Entrada pelo navegador: o professor clicou em "Negar" no SUAP.
    Negado,
    /// Entrada pelo navegador: o SUAP não voltou ao Atalaia a tempo.
    Expirou,
    /// Entrada pelo navegador: o professor cancelou no Atalaia.
    Cancelado,
}

impl std::fmt::Display for Falha {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Falha::Credenciais => write!(f, "matrícula ou senha incorretas"),
            Falha::SemConexao(e) => write!(f, "sem conexão com o SUAP: {e}"),
            Falha::Resposta(e) => write!(f, "resposta inesperada do SUAP: {e}"),
            Falha::Negado => write!(f, "acesso negado no SUAP"),
            Falha::Expirou => write!(f, "o SUAP não voltou ao Atalaia a tempo"),
            Falha::Cancelado => write!(f, "entrada cancelada"),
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
        Cliente {
            base: base.trim_end_matches('/').to_string(),
            agente,
            token: None,
            chamadas: Vec::new(),
        }
    }

    /// Faz a chamada e guarda a resposta sem dados pessoais. `rotulo` é o caminho como vai para
    /// o registro (sem a matrícula, quando ela está no endereço).
    fn chamar(
        &mut self,
        metodo: &'static str,
        caminho: &str,
        rotulo: &str,
        corpo: Option<Value>,
    ) -> Result<(u16, Value), Falha> {
        let url = format!("{}{caminho}", self.base);
        let mut req = self
            .agente
            .request(metodo, &url)
            .set("Accept", "application/json");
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
                self.chamadas.push(Chamada {
                    metodo,
                    caminho: rotulo.into(),
                    status: 0,
                    ms: inicio.elapsed().as_millis(),
                    corpo: json!({ "erro": erro }),
                });
                return Err(Falha::SemConexao(erro));
            }
        };
        let valor = serde_json::from_str::<Value>(&texto)
            .unwrap_or_else(|_| json!({ "texto_nao_json": formato(&texto) }));
        self.chamadas.push(Chamada {
            metodo,
            caminho: rotulo.into(),
            status,
            ms: inicio.elapsed().as_millis(),
            corpo: ocultar("", &valor),
        });
        Ok((status, valor))
    }

    fn get(&mut self, caminho: &str) -> Option<Value> {
        self.get_rotulado(caminho, caminho)
    }

    /// GET com uma nova tentativa quando não há resposta ou o SUAP devolve 5xx (instabilidade
    /// passageira). 4xx não se repete: é a resposta.
    fn get_rotulado(&mut self, caminho: &str, rotulo: &str) -> Option<Value> {
        for tentativa in 0..2 {
            match self.chamar("GET", caminho, rotulo, None) {
                Ok((s, v)) if (200..300).contains(&s) => return Some(v),
                Ok((s, _)) if s < 500 => return None,
                _ if tentativa == 0 => std::thread::sleep(Duration::from_millis(600)),
                _ => {}
            }
        }
        None
    }

    /// GET de uma lista paginada (`{results, count, next, previous}`), seguindo `next` por até
    /// 10 páginas. Devolve só os itens, numa lista.
    fn lista(&mut self, caminho: &str) -> Option<Value> {
        let mut pagina = self.get(caminho)?;
        let mut itens: Vec<Value> = resultados(&pagina).into_iter().cloned().collect();
        for _ in 0..10 {
            // `next` vem como endereço completo; o caminho começa em /api/.
            let Some(proxima) = pagina
                .get("next")
                .and_then(Value::as_str)
                .and_then(|n| n.find("/api/").map(|i| n[i..].to_string()))
            else {
                break;
            };
            let Some(v) = self.get(&proxima) else { break };
            itens.extend(resultados(&v).into_iter().cloned());
            pagina = v;
        }
        Some(Value::Array(itens))
    }
}

/// Entra no SUAP com matrícula e senha (JWT) e faz as chamadas que o painel do professor usa.
/// Uma chamada que falha (403, 404) não interrompe as outras: a falha também é informação. As
/// chamadas feitas vêm junto com a falha, para o registro.
pub fn coletar(base: &str, matricula: &str, senha: &str) -> Result<Coleta, (Falha, Vec<Chamada>)> {
    let mut c = Cliente::novo(base);
    let matricula = matricula.trim();

    // 1. Token (JWT): POST /api/token/pair {username, password} → {username, access, refresh}.
    let token = match c.chamar(
        "POST",
        "/api/token/pair",
        "/api/token/pair",
        Some(json!({ "username": matricula, "password": senha })),
    ) {
        Ok((200..=299, v)) => v.get("access").and_then(Value::as_str).map(str::to_string),
        Ok((400 | 401 | 403, _)) => return Err((Falha::Credenciais, c.chamadas)),
        Ok((s, _)) => return Err((Falha::Resposta(format!("token: HTTP {s}")), c.chamadas)),
        Err(f) => return Err((f, c.chamadas)),
    };
    let Some(token) = token else {
        return Err((
            Falha::Resposta("token: resposta sem \"access\"".into()),
            c.chamadas,
        ));
    };
    c.token = Some(token);
    ler_tudo(c, Entrada::Senha, None)
}

/// As mesmas chamadas, com um token já obtido (OAuth pelo navegador, ou um JWT guardado).
pub fn coletar_com_token(
    base: &str,
    token: &Segredo,
    entrada: Entrada,
) -> Result<Coleta, (Falha, Vec<Chamada>)> {
    let mut c = Cliente::novo(base);
    c.token = Some(token.0.clone());
    ler_tudo(
        c,
        entrada,
        (entrada == Entrada::Navegador).then(|| token.clone()),
    )
}

/// Entrada pelo navegador, do começo ao fim: prepara a autorização, chama `abrir` com o endereço
/// (o painel abre o navegador e mostra a espera), espera o SUAP voltar e faz as chamadas.
pub fn entrar_pelo_navegador(
    base: &str,
    limite: Duration,
    cancelar: &std::sync::atomic::AtomicBool,
    abrir: impl FnOnce(&str) -> std::io::Result<()>,
) -> Result<Coleta, (Falha, Vec<Chamada>)> {
    let pedido = oauth::preparar(base).map_err(|f| (f, Vec::new()))?;
    abrir(&pedido.url).map_err(|e| {
        (
            Falha::Resposta(format!("não foi possível abrir o navegador: {e}")),
            Vec::new(),
        )
    })?;
    let token = pedido
        .esperar(limite, cancelar)
        .map_err(|f| (f, Vec::new()))?;
    coletar_com_token(base, &token, Entrada::Navegador)
}

fn ler_tudo(
    mut c: Cliente,
    entrada: Entrada,
    token: Option<Segredo>,
) -> Result<Coleta, (Falha, Vec<Chamada>)> {
    // 2. Quem é: nome, tipo de usuário, campus. Sem isso, o token não serve.
    let eu = match c.chamar("GET", "/api/rh/eu/", "/api/rh/eu/", None) {
        Ok((200..=299, v)) => v,
        Ok((401 | 403, _)) => {
            return Err((Falha::Resposta("o SUAP recusou o token".into()), c.chamadas));
        }
        Ok((s, _)) => {
            return Err((
                Falha::Resposta(format!("/api/rh/eu/: HTTP {s}")),
                c.chamadas,
            ));
        }
        Err(f) => return Err((f, c.chamadas)),
    };
    // 3. Vínculos: aluno ou servidor, com categoria e cargo.
    let vinculos = c
        .lista("/api/rh/meus-vinculos/")
        .map(|v| ler_vinculos(&v))
        .unwrap_or_default();

    // 4. Diários do professor: os abertos e os do período letivo atual. O período sai da data
    // (o `ano_letivo` dos diários é um código interno); `meus-periodos-letivos` só completa.
    let mut diarios = c
        .lista("/api/ensino/meus-diarios/")
        .map(|v| ler_diarios(&v))
        .unwrap_or_default();
    let mut periodos = periodos_da_data(chrono::Local::now().date_naive());
    if let Some(p) = c
        .get("/api/ensino/meus-periodos-letivos/")
        .and_then(|v| periodo_mais_recente(&v))
        && !periodos.contains(&p)
    {
        periodos.push(p);
    }
    for (ano, periodo) in periodos {
        for d in c
            .lista(&format!("/api/ensino/meus-diarios/{ano}/{periodo}/"))
            .map(|v| ler_diarios(&v))
            .unwrap_or_default()
        {
            if !diarios.iter().any(|x| x.id == d.id) {
                diarios.push(d);
            }
        }
    }

    // 5. Alunos: no SUAP real vêm nos próprios diários (`participantes`). Se faltarem, pede.
    for d in diarios
        .iter_mut()
        .filter(|d| d.participantes.is_none())
        .take(20)
    {
        if let Some(v) = c.lista(&format!("/api/ensino/diarios/{}/alunos/", d.id)) {
            d.participantes = Some(ler_participantes(&v));
        }
    }

    let texto = |k: &str| {
        eu.get(k)
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let nome = [texto("nome_usual"), texto("nome_social"), texto("nome")]
        .into_iter()
        .find(|n| !n.is_empty())
        .unwrap_or_default();
    Ok(Coleta {
        nome,
        matricula: texto("identificacao"),
        tipo_usuario: texto("tipo_usuario"),
        vinculos,
        diarios,
        chamadas: c.chamadas,
        entrada,
        token,
    })
}

fn resultados(v: &Value) -> Vec<&Value> {
    match v {
        Value::Array(a) => a.iter().collect(),
        _ => v
            .get("results")
            .and_then(Value::as_array)
            .map(|a| a.iter().collect())
            .unwrap_or_default(),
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
            Vinculo {
                tipo: s(x, "tipo"),
                categoria: s(d, "categoria"),
                cargo: s(d, "cargo"),
                campus: s(x, "campus"),
            }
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
                locais: x
                    .get("locais_de_aula")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|l| l.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default(),
                horarios: x
                    .get("horarios")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .map(|h| Horario {
                                dia: s(h, "dia").trim().into(),
                                horario: s(h, "horario").trim().into(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                participantes: x
                    .get("participantes")
                    .filter(|p| p.is_array())
                    .map(ler_participantes),
            })
        })
        .collect()
}

/// Participantes de um diário (`participantes` em `meus-diarios` ou `diarios/{id}/alunos/`).
/// O nome social vale quando existe; nomes em CAIXA ALTA viram "Nome Próprio".
fn ler_participantes(v: &Value) -> Vec<Participante> {
    resultados(v)
        .into_iter()
        .filter_map(|p| {
            let social = s(p, "nome_social");
            let nome = if social.trim().is_empty() {
                s(p, "nome")
            } else {
                social
            };
            let nome = nome_proprio(&nome);
            (!nome.is_empty()).then(|| Participante {
                nome,
                matricula: s(p, "matricula").trim().to_string(),
            })
        })
        .collect()
}

/// O período mais recente de `meus-periodos-letivos`, se o ano for mesmo um ano.
fn periodo_mais_recente(v: &Value) -> Option<(i64, i64)> {
    resultados(v)
        .into_iter()
        .filter_map(|p| {
            Some((
                p.get("ano_letivo")?.as_i64()?,
                p.get("periodo_letivo")?.as_i64()?,
            ))
        })
        .filter(|(ano, periodo)| (2000..2100).contains(ano) && (1..=2).contains(periodo))
        .max()
}

/// Períodos letivos que podem estar em curso na data: o semestre do calendário e, em janeiro e
/// fevereiro, também o segundo semestre do ano anterior (o 2025.2 do CNAT foi até fevereiro).
pub fn periodos_da_data(data: chrono::NaiveDate) -> Vec<(i64, i64)> {
    use chrono::Datelike;
    let (ano, mes) = (data.year() as i64, data.month());
    let mut v = vec![(ano, if mes <= 6 { 1 } else { 2 })];
    if mes <= 2 {
        v.push((ano - 1, 2));
    }
    v
}

// ---------------------------------------------------------------- interpretar os diários

/// Dia da semana de um texto do SUAP ("Sexta", "sexta-feira", "Sáb"), com 0 = domingo.
pub fn dia_da_semana(dia: &str) -> Option<u32> {
    let d: String = dia
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'ç' => 'c',
            'é' | 'ê' => 'e',
            c => c,
        })
        .collect();
    [
        ("dom", 0),
        ("seg", 1),
        ("ter", 2),
        ("qua", 3),
        ("qui", 4),
        ("sex", 5),
        ("sab", 6),
    ]
    .into_iter()
    .find(|(p, _)| d.starts_with(p))
    .map(|(_, n)| n)
}

/// Nome por extenso do dia (0 = domingo), como o SUAP escreve.
pub fn nome_do_dia(n: u32) -> &'static str {
    [
        "Domingo", "Segunda", "Terça", "Quarta", "Quinta", "Sexta", "Sábado",
    ][n as usize % 7]
}

/// `"16:30 - 17:15"` (ou `"16:30 às 17:15"`, `"16h30 - 17h15"`) → minutos do dia (990, 1035).
pub fn intervalo(horario: &str) -> Option<(u32, u32)> {
    let t = horario.replace('h', ":");
    let horas: Vec<u32> = t
        .split(|c: char| !(c.is_ascii_digit() || c == ':'))
        .filter_map(|p| {
            let (h, m) = p.split_once(':')?;
            let (h, m): (u32, u32) = (h.parse().ok()?, m.get(..2)?.parse().ok()?);
            (h < 24 && m < 60).then_some(h * 60 + m)
        })
        .collect();
    match horas[..] {
        [a, b, ..] if b > a => Some((a, b)),
        _ => None,
    }
}

/// Os blocos de aula do diário num dia da semana, em minutos: as aulas de 45 minutos seguidas
/// (ou com o intervalo de até 20 minutos entre elas) viram um bloco só.
pub fn blocos(horarios: &[Horario], dia: u32) -> Vec<(u32, u32)> {
    let mut v: Vec<(u32, u32)> = horarios
        .iter()
        .filter(|h| dia_da_semana(&h.dia) == Some(dia))
        .filter_map(|h| intervalo(&h.horario))
        .collect();
    v.sort();
    let mut saida: Vec<(u32, u32)> = Vec::new();
    for (a, b) in v {
        match saida.last_mut() {
            Some(ultimo) if a <= ultimo.1 + 20 => ultimo.1 = ultimo.1.max(b),
            _ => saida.push((a, b)),
        }
    }
    saida
}

/// 990 → "16:30".
pub fn hora(min: u32) -> String {
    format!("{:02}:{:02}", min / 60, min % 60)
}

/// A sala de `locais_de_aula`: `"Laboratório 05 - DIATINF - Informática (CNAT)"` → `"Laboratório 05"`.
pub fn sala(local: &str) -> String {
    local
        .split(" - ")
        .next()
        .unwrap_or(local)
        .trim()
        .to_string()
}

/// O número da sala, para casar com o laboratório da mesa: `"Laboratório 05 - …"` → 5.
pub fn numero_da_sala(local: &str) -> Option<u32> {
    let s = sala(local);
    let digitos: String = s
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    digitos.parse().ok()
}

/// O componente curricular separado: código, disciplina e nível.
/// `"TEC.0164 - Seminário de Orientação de Projeto Integrador (Curso 405) - Graduação [30 h/40 Aulas]"`
/// → `("TEC.0164", "Seminário de Orientação de Projeto Integrador", "Graduação")`.
pub fn componente(texto: &str) -> (String, String, String) {
    let texto = texto.trim();
    let (codigo, resto) = match texto.split_once(" - ") {
        Some((c, r)) if !c.contains(' ') => (c.trim(), r),
        _ => ("", texto),
    };
    let sem_carga = resto.split(" [").next().unwrap_or(resto);
    let partes: Vec<&str> = sem_carga.split(" - ").collect();
    let disciplina = partes[0].split(" (").next().unwrap_or(partes[0]).trim();
    let nivel = if partes.len() > 1 {
        partes[partes.len() - 1].trim()
    } else {
        ""
    };
    (
        codigo.to_string(),
        disciplina.to_string(),
        nivel.to_string(),
    )
}

const PARTICULAS: &[&str] = &[
    "a", "o", "e", "de", "da", "do", "das", "dos", "em", "na", "no", "para", "com", "à", "ao",
    "aos", "as", "os",
];

/// Sigla curta para o cartão da turma: "Programação Orientada a Objetos" → "POO",
/// "Banco de Dados II" → "BDII", "Matemática" → "MAT".
pub fn sigla(disciplina: &str) -> String {
    let palavras: Vec<&str> = disciplina
        .split_whitespace()
        .filter(|p| !PARTICULAS.contains(&p.to_lowercase().as_str()))
        .collect();
    let romano = |p: &str| p.chars().all(|c| matches!(c, 'I' | 'V' | 'X')) && !p.is_empty();
    let (fim, comeco): (Vec<&str>, Vec<&str>) = palavras.iter().partition(|p| romano(p));
    let mut s: String = if comeco.len() == 1 {
        comeco[0].chars().take(3).collect::<String>().to_uppercase()
    } else {
        comeco
            .iter()
            .take(4)
            .filter_map(|p| p.chars().next())
            .collect::<String>()
            .to_uppercase()
    };
    s.extend(fim.iter().flat_map(|p| p.chars()));
    if s.is_empty() { "TURMA".into() } else { s }
}

/// "ARNALDO VILELA DE LIMA JUNIOR" e "jairo bezerra de araujo" → "Arnaldo Vilela de Lima Junior",
/// "Jairo Bezerra de Araujo". Espaços repetidos somem.
pub fn nome_proprio(nome: &str) -> String {
    nome.split_whitespace()
        .enumerate()
        .map(|(i, p)| {
            let minus = p.to_lowercase();
            if i > 0 && PARTICULAS.contains(&minus.as_str()) {
                minus
            } else {
                let mut c = minus.chars();
                c.next()
                    .map(|x| x.to_uppercase().chain(c).collect())
                    .unwrap_or_default()
            }
        })
        .collect::<Vec<String>>()
        .join(" ")
}

// ---------------------------------------------------------------- dados pessoais

/// Campos cujo valor fica no registro: tipos, cargos, disciplinas, salas e horários. O resto
/// (nomes, e-mails, CPF, matrículas, fotos, tokens, datas de nascimento) vira só o formato.
const MANTER: &[&str] = &[
    "tipo",
    "tipo_usuario",
    "categoria",
    "cargo",
    "campus",
    "campus_sigla",
    "estrangeiro",
    "ativo",
    "modalidade",
    "nivel_ensino",
    "curso",
    "ano_letivo",
    "periodo_letivo",
    "componente_curricular",
    "locais_de_aula",
    "data_inicio",
    "data_fim",
    "dia",
    "horario",
    "etapa",
    "quantidade",
    "count",
    "sala",
    "sigla",
    "status",
    "rotulo",
    "message",
    "detail",
    "code",
    "erro",
];

/// Códigos cujo formato interessa (quantos dígitos, se tem letras): `9` para dígito, `A` para letra.
const CODIGOS: &[&str] = &["matricula", "username", "identificacao", "identificador"];

/// Máximo de itens de uma lista no registro (as listas de alunos são longas e pessoais).
const ITENS: usize = 3;

/// Copia o JSON trocando os dados pessoais pelo formato deles. `chave` é o campo onde o valor
/// está (para listas, o campo da lista).
pub fn ocultar(chave: &str, v: &Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.iter()
                .map(|(k, x)| (k.clone(), ocultar(k, x)))
                .collect::<Map<_, _>>(),
        ),
        Value::Array(a) => {
            let mut saida: Vec<Value> = a.iter().take(ITENS).map(|x| ocultar(chave, x)).collect();
            if a.len() > ITENS {
                saida.push(Value::String(format!("‹mais {} itens›", a.len() - ITENS)));
            }
            Value::Array(saida)
        }
        Value::String(t) if MANTER.contains(&chave) => Value::String(t.clone()),
        Value::String(t) if CODIGOS.contains(&chave) => {
            Value::String(format!("‹{}›", formato_de_codigo(t)))
        }
        Value::String(t) if chave == "next" || chave == "previous" => Value::String(sem_query(t)),
        Value::String(t) => Value::String(formato(t)),
        outro => outro.clone(),
    }
}

/// "20231094010001" → "99999999999999"; "abc123" → "AAA999". Outros caracteres ficam.
pub fn formato_de_codigo(t: &str) -> String {
    t.chars()
        .map(|c| {
            if c.is_ascii_digit() {
                '9'
            } else if c.is_alphabetic() {
                'A'
            } else {
                c
            }
        })
        .collect()
}

fn sem_query(t: &str) -> String {
    match t.split_once('?') {
        Some((antes, q)) => format!(
            "{antes}?{}",
            q.split('&')
                .map(|p| p
                    .split_once('=')
                    .map(|(k, _)| format!("{k}=…"))
                    .unwrap_or_else(|| p.into()))
                .collect::<Vec<_>>()
                .join("&")
        ),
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
    if let Some(resto) = t
        .strip_prefix("https://")
        .or_else(|| t.strip_prefix("http://"))
    {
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
    format!(
        "‹texto: {n} {}›",
        if n == 1 { "caractere" } else { "caracteres" }
    )
}

// ---------------------------------------------------------------- registro

/// O registro para a equipe: um resumo do que veio e cada chamada, sem dados pessoais.
/// O nome do professor não entra.
pub fn registro(base: &str, resultado: &Result<Coleta, (Falha, Vec<Chamada>)>) -> Value {
    let (resumo, chamadas) = match resultado {
        Ok(c) => (
            json!({
                "entrou": true,
                "entrada": match c.entrada { Entrada::Senha => "senha", Entrada::Navegador => "navegador" },
                "servidor": c.servidor(),
                "tipo_usuario": c.tipo_usuario,
                "vinculos": c.vinculos.iter().map(|v| json!({ "tipo": v.tipo, "categoria": v.categoria, "cargo": v.cargo, "campus": v.campus })).collect::<Vec<_>>(),
                "diarios": c.diarios.iter().map(|d| json!({
                    "id": d.id, "ano_letivo": d.ano_letivo, "periodo_letivo": d.periodo_letivo,
                    "componente": d.componente, "locais": d.locais,
                    "horarios": d.horarios.iter().map(|h| format!("{} {}", h.dia, h.horario)).collect::<Vec<_>>(),
                    "participantes": d.participantes.as_ref().map(Vec::len),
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
    format!(
        "suap-registro-{}",
        chrono::Local::now().format("%Y-%m-%d-%H%M%S")
    )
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

    /// Um diário com a mesma estrutura da resposta real de `meus-diarios` (dados inventados):
    /// `ano_letivo` é um código, cada aula de 45 minutos vem separada e o dia vem por extenso.
    fn diario_real() -> Value {
        json!({ "count": 1, "next": null, "previous": null, "results": [{
            "id": 152277, "ano_letivo": 73, "periodo_letivo": 2,
            "componente_curricular": "TEC.0164 - Seminário de Orientação de Projeto Integrador (Curso 405) - Graduação [30 h/40 Aulas] ",
            "professores": [{ "foto": "https://suap.ifrn.edu.br/x/75x100/", "nome": "Ricardo Andrade", "matricula": "1234567", "email": "ricardo@ifrn.edu.br" }],
            "locais_de_aula": ["Laboratório 05 - DIATINF - Informática (CNAT)"],
            "data_inicio": "2025-09-09", "data_fim": "2026-02-10",
            "participantes": [
                { "foto": "", "nome": "MARIA EDUARDA DE SOUZA", "matricula": "20241014050036", "email": "m@academico.ifrn.edu.br" },
                { "foto": "", "nome": "joão  pedro da silva", "nome_social": null, "matricula": "20221014050011", "email": "j@academico.ifrn.edu.br" },
                { "foto": "", "nome": "Carlos Lima", "nome_social": "Clara Lima", "matricula": "20231014050039", "email": "c@academico.ifrn.edu.br" }
            ],
            "aulas": [{ "data": "2026-02-06", "etapa": 2, "quantidade": 2, "professor": "Ricardo Andrade", "conteudo": "Aula" }],
            "materiais_de_aula": [],
            "horarios": [{ "dia": "Sexta", "horario": "16:30 - 17:15" }, { "dia": "Sexta", "horario": "17:15 - 18:00" }]
        }]})
    }

    #[test]
    fn diarios_e_vinculos_sao_lidos_do_formato_real() {
        let lidos = ler_diarios(&diario_real());
        assert_eq!(lidos.len(), 1);
        let d = &lidos[0];
        assert_eq!(
            d.locais,
            vec!["Laboratório 05 - DIATINF - Informática (CNAT)"]
        );
        assert_eq!(
            d.horarios[0],
            Horario {
                dia: "Sexta".into(),
                horario: "16:30 - 17:15".into()
            }
        );
        let p = d.participantes.as_ref().unwrap();
        assert_eq!(
            p.iter().map(|x| x.nome.as_str()).collect::<Vec<_>>(),
            vec![
                "Maria Eduarda de Souza",
                "João Pedro da Silva",
                "Clara Lima"
            ]
        );
        assert_eq!(p[0].matricula, "20241014050036");
        assert_eq!(
            componente(&d.componente),
            (
                "TEC.0164".into(),
                "Seminário de Orientação de Projeto Integrador".into(),
                "Graduação".into()
            )
        );
        assert_eq!(sala(&d.locais[0]), "Laboratório 05");
        assert_eq!(numero_da_sala(&d.locais[0]), Some(5));
        // Sexta (5): as duas aulas seguidas viram um bloco de 90 minutos.
        assert_eq!(blocos(&d.horarios, 5), vec![(990, 1080)]);
        assert!(blocos(&d.horarios, 4).is_empty());
        // Sem participantes na resposta: None (o cliente pede `diarios/{id}/alunos/`).
        let sem = json!([{ "id": 1, "horarios": [] }]);
        assert_eq!(ler_diarios(&sem)[0].participantes, None);
        let v = json!({ "results": [{ "id": 1, "identificador": "1234567", "tipo": "Servidor", "campus": "PF", "estrangeiro": false,
            "detalhamento": { "cargo": "Professor EBTT", "categoria": "docente" } }] });
        assert_eq!(
            ler_vinculos(&v),
            vec![Vinculo {
                tipo: "Servidor".into(),
                categoria: "docente".into(),
                cargo: "Professor EBTT".into(),
                campus: "PF".into()
            }]
        );
        assert_eq!(
            periodo_mais_recente(
                &json!({ "results": [{ "ano_letivo": 2025, "periodo_letivo": 2 }, { "ano_letivo": 2026, "periodo_letivo": 1 }] })
            ),
            Some((2026, 1))
        );
        // Um código no lugar do ano não vira caminho.
        assert_eq!(
            periodo_mais_recente(
                &json!({ "results": [{ "ano_letivo": 73, "periodo_letivo": 2 }] })
            ),
            None
        );
    }

    #[test]
    fn horarios_dias_e_blocos() {
        assert_eq!(intervalo("16:30 - 17:15"), Some((990, 1035)));
        assert_eq!(intervalo("07:00 às 08:30"), Some((420, 510)));
        assert_eq!(intervalo("7h00 - 7h45"), Some((420, 465)));
        assert_eq!(intervalo("2M12"), None);
        assert_eq!(intervalo("18:00 - 17:00"), None);
        for (texto, n) in [
            ("Segunda", 1),
            ("terça-feira", 2),
            ("Quarta", 3),
            ("Qui", 4),
            ("Sábado", 6),
            ("Domingo", 0),
        ] {
            assert_eq!(dia_da_semana(texto), Some(n), "{texto}");
        }
        assert_eq!(dia_da_semana("2"), None);
        assert_eq!(nome_do_dia(5), "Sexta");
        // Manhã: aulas de 45 min com o intervalo de 20 min no meio formam um bloco;
        // a aula da tarde no mesmo dia é outro bloco.
        let h = |dia: &str, horario: &str| Horario {
            dia: dia.into(),
            horario: horario.into(),
        };
        let manha = vec![
            h("Segunda", "08:45 - 09:30"),
            h("Segunda", "07:00 - 07:45"),
            h("Segunda", "07:45 - 08:30"),
            h("Segunda", "13:00 - 13:45"),
            h("Quarta", "07:00 - 07:45"),
        ];
        assert_eq!(blocos(&manha, 1), vec![(420, 570), (780, 825)]);
        assert_eq!(hora(990), "16:30");
    }

    #[test]
    fn componente_sigla_e_nome() {
        assert_eq!(
            componente("TEC.0001 - Programação Orientada a Objetos"),
            (
                "TEC.0001".into(),
                "Programação Orientada a Objetos".into(),
                "".into()
            )
        );
        assert_eq!(
            componente("Banco de Dados"),
            ("".into(), "Banco de Dados".into(), "".into())
        );
        assert_eq!(sigla("Programação Orientada a Objetos"), "POO");
        assert_eq!(sigla("Banco de Dados II"), "BDII");
        assert_eq!(sigla("Matemática"), "MAT");
        assert_eq!(sigla(""), "TURMA");
        assert_eq!(
            nome_proprio("ANA  DOS SANTOS E SILVA"),
            "Ana dos Santos e Silva"
        );
        assert_eq!(
            periodos_da_data(chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()),
            vec![(2026, 2)]
        );
        assert_eq!(
            periodos_da_data(chrono::NaiveDate::from_ymd_opt(2027, 2, 3).unwrap()),
            vec![(2027, 1), (2026, 2)]
        );
    }

    #[test]
    fn sem_conexao_e_falha_de_conexao() {
        // Porta fechada no próprio computador: recusa na hora.
        let r = coletar("http://127.0.0.1:9", "1234567", "x");
        assert!(
            matches!(r, Err((Falha::SemConexao(_), ref ch)) if ch.len() == 1 && ch[0].status == 0)
        );
    }
}
