//! The Hysteria2 certificate: a self-signed Ed25519 X.509 certificate for the name `exit`, built
//! from one made secret, so the same secret always gives the same certificate a phone pins.
use base64::Engine as _;
use ed25519_dalek::{Signer as _, SigningKey};

pub const NAME: &str = exit::CERTIFICATE_NAME;

const ED25519: [u8; 5] = [0x06, 0x03, 0x2b, 0x65, 0x70];
const COMMON_NAME: [u8; 5] = [0x06, 0x03, 0x55, 0x04, 0x03];
const ALT_NAMES: [u8; 5] = [0x06, 0x03, 0x55, 0x1d, 0x11];
const NOT_BEFORE: &[u8] = b"20000101000000Z";
const NOT_AFTER: &[u8] = b"99991231235959Z";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Certificate {
    pub der: Vec<u8>,
    pub key_pkcs8: Vec<u8>,
}

fn tagged(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    match body.len() {
        len @ 0..=0x7f => out.push(len as u8),
        len @ 0x80..=0xff => out.extend([0x81, len as u8]),
        len => out.extend([0x82, (len >> 8) as u8, len as u8]),
    }
    out.extend_from_slice(body);
    out
}

fn sequence(parts: &[&[u8]]) -> Vec<u8> {
    tagged(0x30, &parts.concat())
}

fn name() -> Vec<u8> {
    let common = sequence(&[&COMMON_NAME, &tagged(0x0c, NAME.as_bytes())]);
    sequence(&[&tagged(0x31, &common)])
}

fn algorithm() -> Vec<u8> {
    sequence(&[&ED25519])
}

fn serial(public: &[u8; 32]) -> Vec<u8> {
    let mut number = public[..16].to_vec();
    number[0] &= 0x7f;
    number[0] |= 0x40;
    tagged(0x02, &number)
}

fn extensions() -> Vec<u8> {
    let names = sequence(&[&tagged(0x82, NAME.as_bytes())]);
    let alt = sequence(&[&ALT_NAMES, &tagged(0x04, &names)]);
    tagged(0xa3, &sequence(&[&alt]))
}

pub fn tbs(public: &[u8; 32]) -> Vec<u8> {
    let version = tagged(0xa0, &tagged(0x02, &[2]));
    let validity = sequence(&[&tagged(0x18, NOT_BEFORE), &tagged(0x18, NOT_AFTER)]);
    let key_bits = tagged(0x03, &[&[0u8][..], public].concat());
    let key_info = sequence(&[&algorithm(), &key_bits]);
    sequence(&[
        &version,
        &serial(public),
        &algorithm(),
        &name(),
        &validity,
        &name(),
        &key_info,
        &extensions(),
    ])
}

pub fn certificate(secret: &[u8; 32]) -> Certificate {
    let key = SigningKey::from_bytes(secret);
    let tbs = tbs(&key.verifying_key().to_bytes());
    let signature = key.sign(&tbs).to_bytes();
    let signature = tagged(0x03, &[&[0u8][..], &signature].concat());
    let key_pkcs8 = sequence(&[
        &tagged(0x02, &[0]),
        &algorithm(),
        &tagged(0x04, &tagged(0x04, secret)),
    ]);
    Certificate {
        der: sequence(&[&tbs, &algorithm(), &signature]),
        key_pkcs8,
    }
}

pub fn pem(label: &str, der: &[u8]) -> Vec<String> {
    let text = base64::engine::general_purpose::STANDARD.encode(der);
    let lines = text.as_bytes().chunks(64);
    let body = lines.map(|line| String::from_utf8_lossy(line).into_owned());
    std::iter::once(format!("-----BEGIN {label}-----"))
        .chain(body)
        .chain([format!("-----END {label}-----")])
        .collect()
}
