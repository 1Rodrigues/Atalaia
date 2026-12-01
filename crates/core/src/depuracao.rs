//! Modo de depuração: tudo o que o Atalaia faz vira linha de registro num arquivo fácil de achar.
//!
//! Liga com o `Atalaia-Setup-…-depuracao.exe`, que cria o arquivo `%ProgramData%\Atalaia\depuracao`.
//! `ATALAIA_DEPURACAO=1` também liga (desenvolvimento). Desligado, nada é gravado.
//!
//! Os registros ficam na pasta "Atalaia depuração" da área de trabalho pública (aparece na área de
//! trabalho de todos os usuários do computador), um arquivo por parte e por computador:
//! `PROFESSOR painel.log`, `LAB1-PC07 diagnostico.log`… Dá para copiar a pasta de vários
//! computadores para o mesmo pendrive sem um arquivo sobrescrever o outro.
//!
//! Nunca vão para o registro: senhas, tokens, o segredo do laboratório ou o conteúdo da chave.

use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Nome da pasta dos registros na área de trabalho pública.
pub const NOME_PASTA: &str = "Atalaia depuração";
/// Acima disto, o arquivo vira `.1` e começa outro.
const LIMITE: u64 = 8 * 1024 * 1024;

fn marcador() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\ProgramData".into());
    base.join("Atalaia").join("depuracao")
}

/// O modo de depuração está ligado neste computador.
pub fn ativo() -> bool {
    static ATIVO: OnceLock<bool> = OnceLock::new();
    *ATIVO.get_or_init(|| {
        if let Some(v) = std::env::var_os("ATALAIA_DEPURACAO") {
            return v != "0" && !v.is_empty();
        }
        cfg!(windows) && marcador().is_file()
    })
}

/// Pasta dos registros. `ATALAIA_DEPURACAO_PASTA` troca o endereço.
pub fn pasta() -> PathBuf {
    if let Some(p) = std::env::var_os("ATALAIA_DEPURACAO_PASTA") {
        return p.into();
    }
    if cfg!(windows) {
        let publico = std::env::var_os("PUBLIC")
            .map(PathBuf::from)
            .unwrap_or_else(|| r"C:\Users\Public".into());
        return publico.join("Desktop").join(NOME_PASTA);
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("atalaia-depuracao")
}

/// Nome deste computador, para o nome dos arquivos.
pub fn computador() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .filter(|n| !n.trim().is_empty())
        .or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|n| n.trim().to_string())
        })
        .unwrap_or_else(|| "computador".into())
}

/// Arquivo de uma parte (`painel`, `central`, `instalador`, `aluno`, `diagnostico`…).
pub fn arquivo(parte: &str) -> PathBuf {
    arquivo_em(&pasta(), parte)
}

fn arquivo_em(pasta: &std::path::Path, parte: &str) -> PathBuf {
    pasta.join(format!("{} {parte}.log", computador()))
}

/// Anota uma linha no registro da parte, com a hora e o processo. Não faz nada desligado.
pub fn anotar(parte: &str, texto: &str) {
    if !ativo() {
        return;
    }
    gravar(parte, texto);
}

/// Como [`anotar`], mas monta o texto só quando o modo está ligado.
pub fn anotar_com(parte: &str, texto: impl FnOnce() -> String) {
    if ativo() {
        gravar(parte, &texto());
    }
}

/// Grava mesmo com o modo desligado (diagnóstico pedido à mão).
pub fn anotar_sempre(parte: &str, texto: &str) {
    gravar(parte, texto);
}

fn gravar(parte: &str, texto: &str) {
    gravar_em(&pasta(), parte, texto);
}

fn gravar_em(pasta: &std::path::Path, parte: &str, texto: &str) {
    let _ = std::fs::create_dir_all(pasta);
    let arquivo = arquivo_em(pasta, parte);
    if std::fs::metadata(&arquivo).map_or(false, |m| m.len() > LIMITE) {
        let _ = std::fs::rename(&arquivo, arquivo.with_extension("log.1"));
    }
    let hora = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
    let processo = std::process::id();
    let mut linhas = String::new();
    for linha in texto.lines() {
        linhas.push_str(&format!("{hora} [{processo}] {linha}\r\n"));
    }
    if linhas.is_empty() {
        linhas = format!("{hora} [{processo}]\r\n");
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&arquivo)
    {
        let _ = f.write_all(linhas.as_bytes());
    }
}

/// Primeira linha de cada programa: versão, usuário, pasta e linha de comando.
pub fn anotar_partida(parte: &str, versao: &str) {
    anotar_com(parte, || {
        let usuario = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .unwrap_or_default();
        let exe = std::env::current_exe()
            .map(|e| e.display().to_string())
            .unwrap_or_default();
        let args: Vec<String> = std::env::args()
            .skip(1)
            .map(|a| {
                if a.len() > 120 {
                    format!("{}…", &a[..60])
                } else {
                    a
                }
            })
            .collect();
        format!(
            "==== {parte} {versao} começou · computador {} · usuário {usuario} · {exe} {}",
            computador(),
            args.join(" ")
        )
    });
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn grava_uma_linha_por_linha_do_texto() {
        let pasta =
            std::env::temp_dir().join(format!("atalaia-depuracao-teste-{}", std::process::id()));
        gravar_em(&pasta, "teste", "primeira\nsegunda");
        let texto = std::fs::read_to_string(arquivo_em(&pasta, "teste")).unwrap();
        assert_eq!(texto.lines().count(), 2);
        assert!(
            texto
                .lines()
                .all(|l| l.contains(&format!("[{}]", std::process::id())))
        );
        let _ = std::fs::remove_dir_all(&pasta);
    }
}
