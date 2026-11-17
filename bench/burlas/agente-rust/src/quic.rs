// Lê o nome do site (SNI) do primeiro pacote do HTTP/3 (QUIC versão 1).
//
// O pacote Initial do QUIC é cifrado, mas com chaves derivadas só do "Destination Connection ID",
// que vai aberto no próprio pacote (RFC 9001, seção 5.2). Qualquer um no caminho pode decifrar:
// é isso que permite ver o ClientHello e, nele, o SNI, mesmo com DNS cifrado.
// O ClientHello pode vir partido em vários frames CRYPTO, fora de ordem e em mais de um pacote
// (o Chrome faz isso), então os pedaços são guardados por conexão até o SNI aparecer.

use aes::cipher::{BlockEncrypt, KeyInit};
use aes::Aes128;
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes128Gcm, Nonce};
use hkdf::Hkdf;
use sha2::Sha256;
use std::collections::HashMap;
use std::time::{Duration, Instant};

const SAL_V1: [u8; 20] = [
    0x38, 0x76, 0x2c, 0xf7, 0xf5, 0x59, 0x34, 0xb3, 0x4d, 0x17, 0x9a, 0xe6, 0xa4, 0xc8, 0x0c, 0xad, 0xcc, 0xbb, 0x7f, 0x0a,
];

fn expand_label(segredo: &[u8], rotulo: &str, tam: usize) -> Vec<u8> {
    let hk = Hkdf::<Sha256>::from_prk(segredo).expect("prk");
    let completo = format!("tls13 {}", rotulo);
    let mut info = vec![(tam >> 8) as u8, tam as u8, completo.len() as u8];
    info.extend_from_slice(completo.as_bytes());
    info.push(0);
    let mut out = vec![0u8; tam];
    hk.expand(&info, &mut out).expect("expand");
    out
}

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let primeiro = *b.get(*i)?;
    let n = 1usize << (primeiro >> 6);
    let mut v = (primeiro & 0x3f) as u64;
    for k in 1..n {
        v = (v << 8) | *b.get(*i + k)? as u64;
    }
    *i += n;
    Some(v)
}

/// Decifra um pacote Initial do cliente e devolve (DCID, frames CRYPTO como (offset, dados)).
fn abrir_initial(pkt: &[u8]) -> Option<(Vec<u8>, Vec<(u64, Vec<u8>)>)> {
    let b0 = *pkt.first()?;
    if b0 & 0xC0 != 0xC0 || (b0 >> 4) & 0x03 != 0 {
        return None; // não é cabeçalho longo do tipo Initial
    }
    if pkt.get(1..5)? != [0, 0, 0, 1] {
        return None; // só QUIC v1
    }
    let mut i = 5;
    let dl = *pkt.get(i)? as usize;
    let dcid = pkt.get(i + 1..i + 1 + dl)?.to_vec();
    i += 1 + dl;
    let sl = *pkt.get(i)? as usize;
    i += 1 + sl;
    let token = varint(pkt, &mut i)? as usize;
    i += token;
    let tamanho = varint(pkt, &mut i)? as usize;
    let pn_off = i;
    if pkt.len() < pn_off + tamanho || tamanho < 20 {
        return None;
    }

    let (sal_ext, _) = Hkdf::<Sha256>::extract(Some(&SAL_V1), &dcid);
    let cliente = expand_label(&sal_ext, "client in", 32);
    let chave = expand_label(&cliente, "quic key", 16);
    let iv = expand_label(&cliente, "quic iv", 12);
    let hp = expand_label(&cliente, "quic hp", 16);

    // tira a proteção do cabeçalho
    let mut amostra = aes::Block::clone_from_slice(pkt.get(pn_off + 4..pn_off + 20)?);
    Aes128::new_from_slice(&hp).ok()?.encrypt_block(&mut amostra);
    let mut cab = pkt[..pn_off + 4].to_vec();
    cab[0] ^= amostra[0] & 0x0f;
    let pn_len = (cab[0] & 0x03) as usize + 1;
    let mut pn: u64 = 0;
    for k in 0..pn_len {
        cab[pn_off + k] ^= amostra[1 + k];
        pn = (pn << 8) | cab[pn_off + k] as u64;
    }
    cab.truncate(pn_off + pn_len);

    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&iv);
    for k in 0..8 {
        nonce[11 - k] ^= (pn >> (8 * k)) as u8;
    }
    let cifrado = &pkt[pn_off + pn_len..pn_off + tamanho];
    let claro = Aes128Gcm::new_from_slice(&chave).ok()?
        .decrypt(Nonce::from_slice(&nonce), Payload { msg: cifrado, aad: &cab })
        .ok()?;

    let mut frames = Vec::new();
    let mut j = 0;
    while j < claro.len() {
        match claro[j] {
            0x00 | 0x01 => j += 1, // PADDING, PING
            0x06 => {
                j += 1;
                let off = varint(&claro, &mut j)?;
                let n = varint(&claro, &mut j)? as usize;
                frames.push((off, claro.get(j..j + n)?.to_vec()));
                j += n;
            }
            0x02 | 0x03 => {
                // ACK: pula (raro no primeiro pacote do cliente)
                j += 1;
                varint(&claro, &mut j)?;
                varint(&claro, &mut j)?;
                let faixas = varint(&claro, &mut j)?;
                varint(&claro, &mut j)?;
                for _ in 0..faixas {
                    varint(&claro, &mut j)?;
                    varint(&claro, &mut j)?;
                }
                if claro[j - 1] == 0x03 {
                    for _ in 0..3 {
                        varint(&claro, &mut j)?;
                    }
                }
            }
            _ => break,
        }
    }
    Some((dcid, frames))
}

/// SNI dentro de uma mensagem ClientHello (sem o cabeçalho de registro TLS).
fn sni_do_hello(h: &[u8]) -> Option<String> {
    if *h.first()? != 0x01 {
        return None;
    }
    let u16be = |i: usize| -> Option<usize> { Some(((*h.get(i)? as usize) << 8) | *h.get(i + 1)? as usize) };
    let mut i = 4 + 2 + 32;
    i += 1 + *h.get(i)? as usize;
    i += 2 + u16be(i)?;
    i += 1 + *h.get(i)? as usize;
    let fim = (i + 2 + u16be(i)?).min(h.len());
    i += 2;
    while i + 4 <= fim {
        let tipo = u16be(i)?;
        let tam = u16be(i + 2)?;
        if tipo == 0 {
            let j = i + 6;
            if *h.get(j)? == 0 {
                let n = u16be(j + 1)?;
                return Some(String::from_utf8_lossy(h.get(j + 3..j + 3 + n)?).to_lowercase());
            }
        }
        i += 4 + tam;
    }
    None
}

#[derive(Default)]
pub struct LeitorQuic {
    conexoes: HashMap<Vec<u8>, (Instant, Vec<(u64, Vec<u8>)>, bool)>,
}

impl LeitorQuic {
    /// Recebe a carga de um datagrama UDP para a porta 443; devolve o SNI quando ele aparece.
    pub fn ver(&mut self, udp: &[u8]) -> Option<String> {
        if self.conexoes.len() > 256 {
            self.conexoes.retain(|_, (t, _, _)| t.elapsed() < Duration::from_secs(10));
        }
        let (dcid, frames) = abrir_initial(udp)?;
        let entrada = self.conexoes.entry(dcid).or_insert_with(|| (Instant::now(), Vec::new(), false));
        if entrada.2 {
            return None; // já achou o nome dessa conexão
        }
        entrada.1.extend(frames);
        entrada.1.sort_by_key(|(o, _)| *o);
        // monta o trecho contínuo a partir do zero
        let mut junto: Vec<u8> = Vec::new();
        for (off, dados) in &entrada.1 {
            let off = *off as usize;
            if off > junto.len() {
                break;
            }
            let fim = off + dados.len();
            if fim > junto.len() {
                junto.extend_from_slice(&dados[junto.len() - off..]);
            }
        }
        let nome = sni_do_hello(&junto);
        if nome.is_some() {
            entrada.2 = true;
        }
        nome
    }
}
