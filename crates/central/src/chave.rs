//! Chave de instalação: o arquivo que o PC da mesa do professor gera na instalação e que
//! acompanha o `Atalaia-Setup.exe` até os computadores dos alunos.
//!
//! Por dentro vão o código de pareamento (`ATL1-…`), o nome do computador da mesa, a data e os
//! laboratórios cadastrados (para o instalador mostrar a planta). O conteúdo é cifrado com
//! AES-256-GCM: sem o Atalaia, o arquivo não se lê nem se altera sem ser percebido. A cifra não
//! dispensa guardar bem o arquivo, porque a chave dela está dentro do programa.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN};
use ring::rand::{SecureRandom, SystemRandom};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const PREFIXO: &str = "ATK1-";
/// Nome do arquivo ao lado do Setup. O instalador também aceita outros nomes com esta extensão.
pub const NOME_ARQUIVO: &str = "atalaia-chave.atalaia";
pub const EXTENSAO: &str = "atalaia";

const CONTEXTO: &[u8] = b"atalaia-chave-de-instalacao-1";

#[derive(Debug, Clone, PartialEq)]
pub struct ChaveInstalacao {
    /// Código de pareamento que o agente recebe (`ATL1-…`).
    pub codigo: String,
    /// Nome do computador da mesa que gerou a chave.
    pub computador: String,
    /// Data e hora em que foi gerada, já no formato de mostrar.
    pub criada: String,
    /// Laboratórios no formato de `atalaia_core::lab::escrever` (pode vir vazio).
    pub labs: String,
}

fn cifra() -> LessSafeKey {
    let chave = ring::digest::digest(&ring::digest::SHA256, b"Atalaia/IFRN/NADIC - chave de instalacao - v1");
    LessSafeKey::new(UnboundKey::new(&AES_256_GCM, chave.as_ref()).expect("chave de 32 bytes"))
}

/// `ATK1-` + base64url(nonce || conteúdo cifrado || etiqueta).
pub fn cifrar(chave: &ChaveInstalacao) -> String {
    let mut dados = json!({"c": chave.codigo, "pc": chave.computador, "em": chave.criada, "labs": chave.labs})
        .to_string()
        .into_bytes();
    let mut nonce = [0u8; NONCE_LEN];
    SystemRandom::new().fill(&mut nonce).expect("gerador de números aleatórios do sistema");
    cifra()
        .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(CONTEXTO), &mut dados)
        .expect("cifrar a chave");
    let mut saida = nonce.to_vec();
    saida.extend(dados);
    format!("{PREFIXO}{}", URL_SAFE_NO_PAD.encode(saida))
}

/// Acha o `ATK1-…` num texto (o arquivo inteiro, com o cabeçalho) e decifra.
pub fn decifrar(texto: &str) -> Result<ChaveInstalacao, String> {
    let bloco = texto
        .split_whitespace()
        .find(|p| p.starts_with(PREFIXO))
        .ok_or("o arquivo não tem uma chave de instalação do Atalaia")?;
    let bytes = URL_SAFE_NO_PAD
        .decode(bloco[PREFIXO.len()..].trim_end_matches('='))
        .map_err(|_| "a chave de instalação está incompleta ou foi alterada")?;
    if bytes.len() <= NONCE_LEN {
        return Err("a chave de instalação está incompleta".into());
    }
    let (nonce, resto) = bytes.split_at(NONCE_LEN);
    let mut resto = resto.to_vec();
    let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| "chave de instalação inválida")?;
    let claro = cifra()
        .open_in_place(nonce, Aad::from(CONTEXTO), &mut resto)
        .map_err(|_| "a chave de instalação foi alterada ou não é do Atalaia")?;
    let dados: Value = serde_json::from_slice(claro).map_err(|_| "chave de instalação ilegível")?;
    let texto = |k: &str| dados[k].as_str().unwrap_or_default().to_string();
    let chave = ChaveInstalacao { codigo: texto("c"), computador: texto("pc"), criada: texto("em"), labs: texto("labs") };
    if !chave.codigo.starts_with(crate::pareamento::PREFIXO) {
        return Err("a chave de instalação não traz um código de pareamento".into());
    }
    Ok(chave)
}

/// Conteúdo do arquivo: um aviso para quem abrir no Bloco de Notas e a chave cifrada.
pub fn texto_do_arquivo(chave: &ChaveInstalacao) -> String {
    format!(
        "Chave de instalação do Atalaia\r\n\
         Gerada em {} no computador {}.\r\n\r\n\
         Deixe este arquivo na mesma pasta do Atalaia-Setup.exe (no pendrive, por exemplo) e rode o\r\n\
         Setup em cada computador dos alunos: ele encontra a chave sozinho.\r\n\r\n\
         Guarde com cuidado: com esta chave, um computador passa a se ligar ao painel do professor.\r\n\r\n\
         {}\r\n",
        chave.criada, chave.computador, cifrar(chave)
    )
}

/// Nome deste computador (o que aparece na chave e no instalador do aluno).
pub fn nome_do_computador() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok().map(|t| t.trim().to_string()))
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "este computador".into())
}

/// Monta a chave da central guardada em `pasta` (cria o segredo e o certificado na primeira vez).
pub fn da_pasta(pasta: &Path, labs: &str, criada: &str) -> Result<ChaveInstalacao, String> {
    Ok(ChaveInstalacao {
        codigo: crate::codigo_da_pasta(pasta)?,
        computador: nome_do_computador(),
        criada: criada.to_string(),
        labs: labs.to_string(),
    })
}

/// Grava o arquivo da chave em `destino` (uma pasta ou o caminho do arquivo).
pub fn gravar(chave: &ChaveInstalacao, destino: &Path) -> Result<PathBuf, String> {
    let arquivo = if destino.is_dir() { destino.join(NOME_ARQUIVO) } else { destino.to_path_buf() };
    std::fs::write(&arquivo, texto_do_arquivo(chave)).map_err(|e| format!("{}: {e}", arquivo.display()))?;
    Ok(arquivo)
}

/// Procura a chave numa pasta: primeiro o nome padrão, depois qualquer `*.atalaia`.
pub fn procurar(pasta: &Path) -> Option<PathBuf> {
    let padrao = pasta.join(NOME_ARQUIVO);
    if padrao.is_file() {
        return Some(padrao);
    }
    let mut achados: Vec<PathBuf> = std::fs::read_dir(pasta)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case(EXTENSAO)))
        .collect();
    // Mais de uma (chaves de mesas diferentes): a mais recente.
    achados.sort_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
    achados.pop()
}

#[cfg(test)]
mod testes {
    use super::*;

    fn exemplo() -> ChaveInstalacao {
        ChaveInstalacao {
            codigo: crate::pareamento::montar_codigo("segredo", &"ab".repeat(32), 8443),
            computador: "MESA-LAB03".into(),
            criada: "27/11/2026 14:03".into(),
            labs: "Laboratório 3|LAB03|5|4|4".into(),
        }
    }

    #[test]
    fn cifra_e_decifra_o_arquivo_inteiro() {
        let chave = exemplo();
        let texto = texto_do_arquivo(&chave);
        assert!(!texto.contains("segredo") && !texto.contains("ATL1-"));
        assert_eq!(decifrar(&texto).unwrap(), chave);
        // Cada geração sai diferente (nonce novo), com o mesmo conteúdo.
        assert_ne!(cifrar(&chave), cifrar(&chave));
    }

    #[test]
    fn recusa_chave_alterada_ou_estranha() {
        let mut bloco = cifrar(&exemplo()).into_bytes();
        let meio = bloco.len() / 2;
        bloco[meio] = if bloco[meio] == b'A' { b'B' } else { b'A' };
        assert!(decifrar(&String::from_utf8(bloco).unwrap()).is_err());
        assert!(decifrar("sem chave nenhuma").is_err());
        assert!(decifrar("ATK1-abc").is_err());
    }

    #[test]
    fn grava_e_acha_na_pasta() {
        let pasta = std::env::temp_dir().join(format!("atalaia-chave-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        assert!(procurar(&pasta).is_none());
        let arquivo = gravar(&exemplo(), &pasta).unwrap();
        assert_eq!(procurar(&pasta).unwrap(), arquivo);
        assert_eq!(decifrar(&std::fs::read_to_string(&arquivo).unwrap()).unwrap(), exemplo());
        std::fs::remove_dir_all(&pasta).unwrap();
    }
}
