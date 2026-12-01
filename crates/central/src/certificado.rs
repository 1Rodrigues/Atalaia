//! Certificado TLS da central: feito uma vez, na primeira execução.
//!
//! A impressão digital (SHA-256 do DER) vai no código de pareamento; o agente só conversa com
//! quem apresentar exatamente este certificado. Os arquivos são os mesmos do painel Python
//! (`painel.crt` e `painel.key`, em PEM), então um laboratório já pareado continua pareado.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::path::Path;
use std::sync::Arc;

pub struct Certificado {
    pub der: Vec<u8>,
    pub chave_pkcs8: Vec<u8>,
}

impl Certificado {
    /// Lê da pasta ou cria um novo (ECDSA P-256, autoassinado, 10 anos).
    pub fn garantir(pasta: &Path) -> Result<Certificado, String> {
        let (arquivo_cert, arquivo_chave) = (pasta.join("painel.crt"), pasta.join("painel.key"));
        if arquivo_cert.exists() && arquivo_chave.exists() {
            let der = pem_para_der(&ler(&arquivo_cert)?, "CERTIFICATE")?;
            let chave_pkcs8 = pem_para_der(&ler(&arquivo_chave)?, "PRIVATE KEY")?;
            return Ok(Certificado { der, chave_pkcs8 });
        }
        let mut parametros = rcgen::CertificateParams::new(Vec::<String>::new())
            .map_err(|e| format!("certificado: {e}"))?;
        parametros
            .distinguished_name
            .push(rcgen::DnType::CommonName, "Atalaia Painel");
        let agora = std::time::SystemTime::now();
        parametros.not_before = (agora - std::time::Duration::from_secs(86_400)).into();
        parametros.not_after = (agora + std::time::Duration::from_secs(3650 * 86_400)).into();
        let par = rcgen::KeyPair::generate().map_err(|e| format!("chave do certificado: {e}"))?;
        let certificado = parametros
            .self_signed(&par)
            .map_err(|e| format!("certificado: {e}"))?;
        std::fs::write(&arquivo_chave, par.serialize_pem())
            .map_err(|e| format!("gravar a chave: {e}"))?;
        privar(&arquivo_chave);
        std::fs::write(&arquivo_cert, certificado.pem())
            .map_err(|e| format!("gravar o certificado: {e}"))?;
        Ok(Certificado {
            der: certificado.der().to_vec(),
            chave_pkcs8: par.serialize_der(),
        })
    }

    pub fn impressao_digital(&self) -> String {
        crate::pareamento::sha256_hex(&self.der)
    }

    pub fn configuracao_tls(&self) -> Result<Arc<rustls::ServerConfig>, String> {
        let provedor = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provedor)
            .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
            .map_err(|e| format!("TLS: {e}"))?
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(self.der.clone())],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.chave_pkcs8.clone())),
            )
            .map_err(|e| format!("TLS: {e}"))?;
        Ok(Arc::new(config))
    }
}

fn ler(arquivo: &Path) -> Result<String, String> {
    std::fs::read_to_string(arquivo).map_err(|e| format!("ler {}: {e}", arquivo.display()))
}

/// Tira o miolo base64 de um bloco PEM (`-----BEGIN <rotulo>-----`).
fn pem_para_der(texto: &str, rotulo: &str) -> Result<Vec<u8>, String> {
    let inicio = format!("-----BEGIN {rotulo}-----");
    let fim = format!("-----END {rotulo}-----");
    let corpo = texto
        .split_once(&inicio)
        .and_then(|(_, resto)| resto.split_once(&fim))
        .map(|(miolo, _)| miolo.split_whitespace().collect::<String>())
        .ok_or_else(|| format!("PEM sem o bloco {rotulo}"))?;
    STANDARD
        .decode(corpo)
        .map_err(|e| format!("PEM inválido: {e}"))
}

#[cfg(unix)]
fn privar(arquivo: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(arquivo, std::fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn privar(_arquivo: &Path) {}
