"""Certificado TLS do painel.

Analogia: o crachá com foto do painel. Ele é feito uma única vez, na
primeira execução; a "foto" (impressão digital SHA-256) vai dentro do
código de pareamento. O agente só conversa com quem apresentar exatamente
esse crachá — um computador que tente se passar pelo painel é recusado.
"""

from __future__ import annotations

import datetime
import hashlib
import os
import ssl
from pathlib import Path

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.x509.oid import NameOID


def garantir(pasta: Path) -> tuple[Path, Path]:
    """Cria (se faltar) o par chave + certificado e devolve os caminhos."""
    arquivo_cert, arquivo_chave = pasta / "painel.crt", pasta / "painel.key"
    if arquivo_cert.exists() and arquivo_chave.exists():
        return arquivo_cert, arquivo_chave
    chave = ec.generate_private_key(ec.SECP256R1())          # curva P-256
    nome = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "Atalaia Painel")])
    agora = datetime.datetime.now(datetime.timezone.utc)
    certificado = (
        x509.CertificateBuilder()
        .subject_name(nome).issuer_name(nome)                # autoassinado
        .public_key(chave.public_key())
        .serial_number(x509.random_serial_number())
        .not_valid_before(agora - datetime.timedelta(days=1))
        .not_valid_after(agora + datetime.timedelta(days=3650))
        .sign(chave, hashes.SHA256())
    )
    arquivo_chave.write_bytes(chave.private_bytes(
        serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8,
        serialization.NoEncryption()))
    try:
        os.chmod(arquivo_chave, 0o600)                        # chave: só o dono lê
    except OSError:
        pass
    arquivo_cert.write_bytes(certificado.public_bytes(serialization.Encoding.PEM))
    return arquivo_cert, arquivo_chave


def impressao_digital(arquivo_cert: Path) -> str:
    """SHA-256 do certificado em formato binário (DER), em hexadecimal."""
    der = ssl.PEM_cert_to_DER_cert(arquivo_cert.read_text())
    return hashlib.sha256(der).hexdigest()


def contexto_servidor(arquivo_cert: Path, arquivo_chave: Path) -> ssl.SSLContext:
    contexto = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    contexto.minimum_version = ssl.TLSVersion.TLSv1_2
    contexto.load_cert_chain(str(arquivo_cert), str(arquivo_chave))
    return contexto
