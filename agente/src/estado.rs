//! O que o agente guarda no disco da máquina do estudante.
//!
//! `config.json` (credencial do laboratório), `sessao.json` (a avaliação em curso), `aluno.json`
//! (quem está identificado nela, com o login do Windows em que vale), `pulso-*.json` (prova de
//! vida de cada processo) e a pasta `fila/` (eventos ainda não confirmados pelo painel).
//! No Windows tudo fica em `%ProgramData%\Atalaia\agente`, com acesso só para SYSTEM e
//! Administradores.

use crate::pareamento;
use crate::protocolo::relogio;
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn pasta() -> PathBuf {
    if let Ok(dados) = std::env::var("ATALAIA_DADOS") {
        if !dados.is_empty() {
            return PathBuf::from(dados);
        }
    }
    if cfg!(windows) {
        let base = std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into());
        PathBuf::from(base).join("Atalaia").join("agente")
    } else {
        PathBuf::from("/var/lib/atalaia-agente")
    }
}

/// Grava um arquivo inteiro de uma vez: escreve ao lado e troca o nome (nunca fica pela metade).
pub fn gravar_atomico(arquivo: &Path, conteudo: &[u8]) -> std::io::Result<()> {
    let temporario = arquivo.with_extension(format!("tmp{}", std::process::id()));
    {
        let mut f = fs::File::create(&temporario)?;
        f.write_all(conteudo)?;
        f.sync_data()?;
    }
    fs::rename(&temporario, arquivo).or_else(|erro| {
        let _ = fs::remove_file(&temporario);
        Err(erro)
    })
}

#[derive(Debug, Clone)]
pub struct Config {
    pub token: String,
    pub impressao_digital: String,
    pub porta: u16,
    /// Endereço fixo do painel; vazio = descobrir na rede local.
    pub painel: Option<String>,
    pub instalacao: String,
    /// Lugar escolhido na instalação (laboratório e número do PC); a central põe a máquina na planta.
    pub local: Option<Local>,
}

/// Lugar da máquina no laboratório, informado por quem instala.
#[derive(Debug, Clone, PartialEq)]
pub struct Local {
    pub laboratorio: String,
    pub pc: u32,
}

impl Local {
    /// Lê `--laboratorio` e `--pc`. Os dois vêm juntos, ou nenhum (`Ok(None)`).
    pub fn das_opcoes(laboratorio: Option<&str>, pc: Option<&str>) -> Result<Option<Local>, String> {
        let (laboratorio, pc) = match (laboratorio.map(str::trim), pc.map(str::trim)) {
            (None, None) => return Ok(None),
            (Some(l), Some(p)) => (l, p),
            _ => return Err("informe --laboratorio e --pc juntos (ex.: --laboratorio LAB3 --pc 12)".into()),
        };
        let nome_valido = (1..=32).contains(&laboratorio.chars().count())
            && laboratorio.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'));
        if !nome_valido {
            return Err("--laboratorio deve ter de 1 a 32 letras, números, espaço, - ou _ (ex.: LAB3)".into());
        }
        match pc.parse::<u32>() {
            Ok(n) if (1..=999).contains(&n) => Ok(Some(Local { laboratorio: laboratorio.to_string(), pc: n })),
            _ => Err("--pc deve ser um número de 1 a 999".into()),
        }
    }

    fn de_valor(v: &Value) -> Option<Local> {
        let laboratorio = v["laboratorio"].as_str().filter(|l| !l.is_empty())?.to_string();
        let pc = u32::try_from(v["pc"].as_u64()?).ok().filter(|n| *n > 0)?;
        Some(Local { laboratorio, pc })
    }

    pub fn valor(&self) -> Value {
        json!({"laboratorio": self.laboratorio, "pc": self.pc})
    }
}

impl Config {
    pub fn carregar() -> Result<Config, String> {
        let arquivo = pasta().join("config.json");
        let texto = fs::read_to_string(&arquivo)
            .map_err(|_| "Agente não configurado. Rode:  atalaia-agente configurar --codigo ATL1-...".to_string())?;
        let v: Value = serde_json::from_str(&texto).map_err(|e| format!("config.json inválido: {e}"))?;
        Ok(Config {
            token: v["token"].as_str().ok_or("config.json sem token")?.to_string(),
            impressao_digital: v["impressao_digital"].as_str().ok_or("config.json sem impressão digital")?.to_lowercase(),
            porta: v["porta"].as_u64().unwrap_or(8443) as u16,
            painel: v["painel"].as_str().filter(|p| !p.is_empty()).map(str::to_string),
            instalacao: v["instalacao"].as_str().unwrap_or("").to_string(),
            local: Local::de_valor(&v["local"]),
        })
    }

    /// `local` como vai no `ola`: o lugar, ou `null` se não foi informado.
    pub fn local_valor(&self) -> Value {
        self.local.as_ref().map_or(Value::Null, Local::valor)
    }

    /// Identidade da máquina = instalação + nome do computador (clones de disco não colidem).
    pub fn maquina_id(&self) -> String {
        let bruto = format!("{}|{}", self.instalacao, crate::plataforma::nome_do_computador().to_lowercase());
        pareamento::sha256_hex(bruto.as_bytes())[..32].to_string()
    }
}

/// Grava a credencial a partir do código de pareamento. `painel` aceita "host" ou "host:porta".
/// Sem `local`, uma reconfiguração mantém o lugar que já estava gravado.
pub fn configurar(codigo: &str, painel: Option<&str>, local: Option<Local>) -> Result<Config, String> {
    let aberto = pareamento::abrir_codigo(codigo)?;
    let pasta = pasta();
    fs::create_dir_all(&pasta).map_err(|e| format!("não consegui criar {}: {e}", pasta.display()))?;
    let arquivo = pasta.join("config.json");
    let anterior: Value = fs::read_to_string(&arquivo).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    let config = montar_config(&anterior, &aberto, painel, local);
    gravar_atomico(&arquivo, serde_json::to_string_pretty(&config).unwrap().as_bytes())
        .map_err(|e| format!("não consegui gravar {}: {e}", arquivo.display()))?;
    Config::carregar()
}

/// O conteúdo do `config.json`, a partir do código e do que já estava gravado (`anterior`).
fn montar_config(anterior: &Value, aberto: &pareamento::Codigo, painel: Option<&str>, local: Option<Local>) -> Value {
    let instalacao = anterior["instalacao"].as_str().map(str::to_string).unwrap_or_else(crate::protocolo::novo_id);
    let local = local.or_else(|| Local::de_valor(&anterior["local"]));
    let (mut host, mut porta) = (None, aberto.porta);
    if let Some(p) = painel.filter(|p| !p.trim().is_empty()) {
        match p.rsplit_once(':') {
            Some((h, n)) if !h.contains(':') && n.parse::<u16>().is_ok() => {
                host = Some(h.to_string());
                porta = n.parse().unwrap();
            }
            _ => host = Some(p.trim().to_string()),
        }
    }
    json!({"token": aberto.token, "impressao_digital": aberto.impressao_digital, "porta": porta, "painel": host,
           "servico": cfg!(windows), "instalacao": instalacao, "local": local.as_ref().map(Local::valor)})
}

// --- Registro de diagnóstico ---------------------------------------------------------------

/// Anota uma linha no registro de diagnóstico do agente (`agente.log`, na pasta de dados).
/// Só fatos do próprio agente: partidas, paradas e falhas. Nada sobre o estudante.
pub fn registrar(mensagem: &str) {
    let arquivo = pasta().join("agente.log");
    if fs::metadata(&arquivo).map_or(false, |m| m.len() > 512 * 1024) {
        let _ = fs::rename(&arquivo, pasta().join("agente.log.1"));
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&arquivo) {
        let _ = writeln!(f, "{:.3} [{}] {}", relogio(), std::process::id(), mensagem);
    }
}

// --- Bilhete da sessão -------------------------------------------------------------------

/// Sessão em curso gravada no disco: (sessão, desvio do relógio). Bilhete vencido é apagado.
/// Quanto de pausa, no máximo, empurra o prazo. Se a central sumir com a avaliação pausada, a
/// coleta não pode ficar ligada para sempre: passado o teto, o prazo volta a correr.
pub const TETO_PAUSA: f64 = 2.0 * 3600.0;

/// Prazo que vale agora, na régua do painel. Pausada, a avaliação não gasta tempo: o prazo anda
/// junto com o relógio (até `TETO_PAUSA`), como a central faz ao retomar.
pub fn prazo_efetivo(limite: f64, pausada_desde: Option<f64>, agora: f64) -> f64 {
    match pausada_desde {
        Some(desde) => limite + (agora - desde).clamp(0.0, TETO_PAUSA),
        None => limite,
    }
}

/// Sessão gravada: o que a central mandou, o desvio do relógio e desde quando está pausada.
pub fn ler_sessao() -> Option<(Value, f64, Option<f64>)> {
    let texto = fs::read_to_string(pasta().join("sessao.json")).ok()?;
    let v: Value = serde_json::from_str(&texto).ok()?;
    let limite = v["sessao"]["limite"].as_f64()?;
    let desvio = v["desvio"].as_f64().unwrap_or(0.0);
    let pausada_desde = v["pausada_desde"].as_f64();
    let agora = relogio() + desvio;
    if agora > prazo_efetivo(limite, pausada_desde, agora) {
        limpar_sessao();
        return None;
    }
    Some((v["sessao"].clone(), desvio, pausada_desde))
}

pub fn gravar_sessao(sessao: &Value, desvio: f64, pausada_desde: Option<f64>) {
    let dados = json!({"sessao": sessao, "desvio": desvio, "pausada_desde": pausada_desde});
    let _ = gravar_atomico(&pasta().join("sessao.json"), dados.to_string().as_bytes());
}

pub fn limpar_sessao() {
    let _ = fs::remove_file(pasta().join("sessao.json"));
    esquecer_aluno();
}

// --- Aluno identificado ------------------------------------------------------------------

/// Situação do aluno guardado em `aluno.json`.
pub mod situacao {
    /// A identificação saiu para a central e a resposta ainda não chegou.
    pub const ENVIADA: &str = "enviada";
    /// Pedido novo (depois de reiniciar ou de entrar de novo na conta) sem resposta ainda: se a
    /// linha cair, repete como pedido, nunca como continuação.
    pub const PEDIDA: &str = "pedida";
    /// A central aceitou: a prova é desta máquina.
    pub const ACEITO: &str = "aceito";
    /// A central pediu a autorização do professor.
    pub const AGUARDANDO: &str = "aguardando";
}

/// Em que ligação do computador e em que login vale o aluno guardado: depois de reiniciar ou de
/// sair da conta, o aluno saiu da sessão de trabalho e não volta sozinho.
pub fn mesmo_momento(guardado: &Value, agora: &Value) -> bool {
    if guardado["logon"].is_null() || guardado["logon"] != agora["logon"] {
        return false;
    }
    // No Windows, `logon` é a hora do login, gravada uma vez: muda a cada reinício ou nova
    // entrada na conta e não anda quando o relógio é acertado. O horário de ligar (relógio menos
    // o tempo ligado) anda junto com o acerto do relógio, então só conta onde `logon` é o nome do
    // usuário e não distingue os reinícios.
    if guardado["logon"].is_i64() {
        return true;
    }
    let ligado = |v: &Value| v["ligado"].as_i64();
    matches!((ligado(guardado), ligado(agora)), (Some(a), Some(b)) if (a - b).abs() <= 30)
}

/// Guarda quem está identificado nesta máquina na avaliação em curso, para o agente que
/// reconecta (ou reinicia no mesmo login) continuar com o mesmo aluno sem pedir de novo.
pub fn guardar_aluno(matricula: &str, situacao: &str) {
    let Some((sessao, _, _)) = ler_sessao() else { return };
    let dados = json!({"sessao": sessao["id"], "matricula": matricula, "situacao": situacao,
                       "usuario": crate::plataforma::usuario_logado(), "momento": crate::plataforma::momento_da_sessao()});
    let _ = gravar_atomico(&pasta().join("aluno.json"), dados.to_string().as_bytes());
}

pub fn ler_aluno() -> Option<Value> {
    serde_json::from_slice(&fs::read(pasta().join("aluno.json")).ok()?).ok()
}

pub fn esquecer_aluno() {
    let _ = fs::remove_file(pasta().join("aluno.json"));
}

/// A identificação que o agente manda à central quando conecta (ou quando o login muda).
///
/// Com o mesmo aluno guardado nesta avaliação, no mesmo login e na mesma ligação do computador,
/// é a continuação dele (`retomada: true`), ou a repetição do pedido que espera o professor.
/// Senão, é um pedido novo com a conta do Windows (`retomada: false`).
pub fn identificacao(guardado: Option<&Value>, sessao_id: &str, usuario: &str, momento: &Value) -> Value {
    let vale = guardado.filter(|g| {
        g["sessao"].as_str() == Some(sessao_id) && g["usuario"].as_str() == Some(usuario) && mesmo_momento(&g["momento"], momento)
            && g["matricula"].as_str().is_some_and(|m| !m.is_empty())
    });
    match vale {
        Some(g) => json!({"t": "identificacao", "matricula": g["matricula"], "nome": "",
                          "retomada": g["situacao"] == situacao::ACEITO || g["situacao"] == situacao::ENVIADA}),
        None => json!({"t": "identificacao", "matricula": usuario, "nome": "", "retomada": false}),
    }
}

/// O que fazer com o aluno guardado depois de uma resposta `aluno` da central.
#[derive(Debug, PartialEq)]
pub enum Guardar {
    Aluno(String, &'static str),
    Esquecer,
    /// Resposta sem decisão (conta genérica do laboratório, sem nome): fica como estava.
    Manter,
}

pub fn aluno_da_resposta(resposta: &Value) -> Guardar {
    if resposta["aguardando"] == true {
        return match resposta["matricula_pedida"].as_str().filter(|m| !m.is_empty()) {
            Some(m) => Guardar::Aluno(m.to_string(), situacao::AGUARDANDO),
            None => Guardar::Esquecer,
        };
    }
    if resposta["recusado"] == true {
        return Guardar::Esquecer;
    }
    match (resposta["aceito"] == true, resposta["matricula"].as_str().filter(|m| !m.is_empty())) {
        (true, Some(m)) => Guardar::Aluno(m.to_string(), situacao::ACEITO),
        _ => Guardar::Manter,
    }
}

// --- Pulso -------------------------------------------------------------------------------

/// Registra "estou vivo agora" para o parceiro (núcleo ou vigia) conferir. `motivo` é preenchido
/// quando a parada é ordenada (serviço parado, computador desligando).
pub fn carimbar_pulso(papel: &str, motivo: Option<&str>) {
    let dados = json!({"pid": std::process::id(), "ts": relogio(), "ligado_em": crate::plataforma::ligado_em(),
                       "motivo": motivo});
    let _ = fs::write(pasta().join(format!("pulso-{papel}.json")), dados.to_string());
}

pub fn ler_pulso(papel: &str) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(pasta().join(format!("pulso-{papel}.json"))).ok()?).ok()
}

/// O desinstalador cria este arquivo para o agente sair sem se reerguer.
pub fn em_manutencao() -> bool {
    pasta().join("manutencao").exists()
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn reconexao_no_mesmo_login_continua_com_o_aluno() {
        let momento = json!({"ligado": 1000, "logon": 7});
        let guardado = |situacao: &str| json!({"sessao": "s1", "matricula": "20231234", "situacao": situacao,
                                                "usuario": "aluno", "momento": {"ligado": 1010, "logon": 7}});
        let aceito = guardado(situacao::ACEITO);
        let msg = identificacao(Some(&aceito), "s1", "aluno", &momento);
        assert_eq!((msg["matricula"].as_str(), msg["retomada"].as_bool()), (Some("20231234"), Some(true)));
        // Identificação que saiu sem resposta (a linha caiu): também continua.
        let enviada = guardado(situacao::ENVIADA);
        assert_eq!(identificacao(Some(&enviada), "s1", "aluno", &momento)["retomada"], true);
        // Pedido depois de reiniciar que saiu sem resposta: repete como pedido.
        assert_eq!(identificacao(Some(&guardado(situacao::PEDIDA)), "s1", "aluno", &momento)["retomada"], false);
        // Relógio acertado no meio da prova (o horário de ligar muda), mesmo login: continua.
        let acertado = json!({"ligado": 1300, "logon": 7});
        assert_eq!(identificacao(Some(&aceito), "s1", "aluno", &acertado)["retomada"], true);
        // Esperando o professor: repete o pedido, nunca diz que é continuação.
        let espera = guardado(situacao::AGUARDANDO);
        let msg = identificacao(Some(&espera), "s1", "aluno", &momento);
        assert_eq!((msg["matricula"].as_str(), msg["retomada"].as_bool()), (Some("20231234"), Some(false)));
        // Reiniciou, saiu da conta, trocou de usuário ou é outra avaliação: pedido novo com o login.
        for (sessao, usuario, momento) in [("s1", "aluno", json!({"ligado": 5000, "logon": 9})),
                                           ("s1", "aluno", json!({"ligado": 1000, "logon": 8})),
                                           ("s1", "outro", json!({"ligado": 1000, "logon": 7})),
                                           ("s2", "aluno", json!({"ligado": 1000, "logon": 7}))] {
            let msg = identificacao(Some(&aceito), sessao, usuario, &momento);
            assert_eq!((msg["matricula"].as_str(), msg["retomada"].as_bool()), (Some(usuario), Some(false)));
        }
        assert_eq!(identificacao(None, "s1", "20231234", &momento)["retomada"], false);
    }

    #[test]
    fn resposta_da_central_decide_o_que_guardar() {
        let aceito = json!({"t": "aluno", "matricula": "20231234", "nome": "Ana", "aceito": true});
        assert_eq!(aluno_da_resposta(&aceito), Guardar::Aluno("20231234".into(), situacao::ACEITO));
        let espera = json!({"t": "aluno", "matricula": "", "recusado": true, "aguardando": true, "matricula_pedida": "20231234"});
        assert_eq!(aluno_da_resposta(&espera), Guardar::Aluno("20231234".into(), situacao::AGUARDANDO));
        assert_eq!(aluno_da_resposta(&json!({"t": "aluno", "matricula": "", "recusado": true})), Guardar::Esquecer);
        // Conta genérica e central anterior (sem `aceito`): não decide nada.
        assert_eq!(aluno_da_resposta(&json!({"t": "aluno", "matricula": "aluno", "nome": ""})), Guardar::Manter);
        assert_eq!(aluno_da_resposta(&json!({"t": "aluno", "matricula": "20231234", "nome": "Ana"})), Guardar::Manter);
    }

    #[test]
    fn gravacao_atomica_substitui_o_arquivo() {
        let pasta = std::env::temp_dir().join(format!("atalaia-teste-{}", crate::protocolo::novo_id()));
        fs::create_dir_all(&pasta).unwrap();
        let arquivo = pasta.join("a.json");
        gravar_atomico(&arquivo, b"um").unwrap();
        gravar_atomico(&arquivo, b"dois").unwrap();
        assert_eq!(fs::read_to_string(&arquivo).unwrap(), "dois");
        assert_eq!(fs::read_dir(&pasta).unwrap().count(), 1);
        fs::remove_dir_all(&pasta).unwrap();
    }

    fn codigo() -> pareamento::Codigo {
        pareamento::Codigo { token: "t".into(), impressao_digital: "ab".into(), porta: 8443 }
    }

    fn lab3_pc12() -> Option<Local> {
        Some(Local { laboratorio: "LAB3".into(), pc: 12 })
    }

    #[test]
    fn lugar_das_opcoes() {
        assert_eq!(Local::das_opcoes(None, None), Ok(None));
        assert_eq!(Local::das_opcoes(Some(" LAB3 "), Some("12")), Ok(lab3_pc12()));
        assert_eq!(Local::das_opcoes(Some("Lab de Redes"), Some("1")).unwrap().unwrap().laboratorio, "Lab de Redes");
        for (lab, pc) in [(Some("LAB3"), None), (None, Some("12")), (Some(""), Some("1")), (Some("LAB3"), Some("0")),
                          (Some("LAB3"), Some("1000")), (Some("LAB3"), Some("doze")), (Some("../x"), Some("1")),
                          (Some(&*"L".repeat(33)), Some("1"))] {
            assert!(Local::das_opcoes(lab, pc).is_err(), "deveria recusar {lab:?} {pc:?}");
        }
    }

    #[test]
    fn lugar_gravado_e_mantido_na_reconfiguracao() {
        let primeira = montar_config(&Value::Null, &codigo(), None, lab3_pc12());
        assert_eq!(primeira["local"], json!({"laboratorio": "LAB3", "pc": 12}));
        // Reinstalação sem --laboratorio/--pc: mantém o lugar e a instalação.
        let segunda = montar_config(&primeira, &codigo(), None, None);
        assert_eq!(segunda["local"], primeira["local"]);
        assert_eq!(segunda["instalacao"], primeira["instalacao"]);
        // Com lugar novo, troca.
        let terceira = montar_config(&segunda, &codigo(), None, Some(Local { laboratorio: "LAB1".into(), pc: 3 }));
        assert_eq!(terceira["local"], json!({"laboratorio": "LAB1", "pc": 3}));
        // Sem lugar nenhum: null, que vai assim no ola.
        assert_eq!(montar_config(&Value::Null, &codigo(), None, None)["local"], Value::Null);
    }

    #[test]
    fn lugar_estragado_no_arquivo_e_ignorado() {
        for v in [json!(null), json!("LAB3"), json!({"laboratorio": "LAB3"}), json!({"laboratorio": "", "pc": 1}),
                  json!({"laboratorio": "LAB3", "pc": 0}), json!({"laboratorio": "LAB3", "pc": -1})] {
            assert_eq!(Local::de_valor(&v), None, "{v}");
        }
    }

    #[test]
    fn prazo_congela_na_pausa() {
        // Sem pausa (ou painel que não manda o campo), o prazo é o limite.
        assert_eq!(prazo_efetivo(1000.0, None, 5000.0), 1000.0);
        // Pausada 10 min antes do limite e há 30 min: o limite já passou, mas o prazo não.
        let desde = 400.0;
        let agora = desde + 1800.0;
        assert!(agora > 1000.0);
        assert_eq!(prazo_efetivo(1000.0, Some(desde), agora), 1000.0 + 1800.0);
        assert!(agora < prazo_efetivo(1000.0, Some(desde), agora));
        // Relógio voltando para antes da pausa não encurta o prazo.
        assert_eq!(prazo_efetivo(1000.0, Some(desde), desde - 50.0), 1000.0);
        // Passado o teto, o prazo volta a correr e a trava de privacidade dispara.
        let muito_depois = desde + TETO_PAUSA + 3600.0;
        assert_eq!(prazo_efetivo(1000.0, Some(desde), muito_depois), 1000.0 + TETO_PAUSA);
        assert!(muito_depois > prazo_efetivo(1000.0, Some(desde), muito_depois));
    }
}
