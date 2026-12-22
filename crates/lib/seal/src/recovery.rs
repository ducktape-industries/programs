//! Sealing to a recovery key, whose secret is words on paper: HPKE base mode (RFC 9180) over X-Wing,
//! which is X25519 and ML-KEM-768 together, so what stands on a public chain opens to no one who
//! breaks only one of them.
use hkdf::Hkdf;
use sha2::Sha256;
use x_wing::{
    Ciphertext, Decapsulate as _, DecapsulationKey, Decapsulator as _, EncapsulationKey,
    KeyExport as _,
};

use crate::{KEY, Refused, hpke, text};

pub const SCHEME: &str = "hpke-x-wing-06";
pub const RANDOM: usize = x_wing::ENCAPSULATION_RANDOMNESS_SIZE;
const ENC: usize = x_wing::CIPHERTEXT_SIZE;
const SECRET_LABEL: &[u8] = b"ducktape-seal/recovery/v1/x-wing";
const LABEL: &str = "ducktape-seal/recovery/v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct At<'a> {
    pub network: &'a [u8],
    pub account: u64,
    pub program: &'a str,
    pub generation: u64,
    pub epoch: u64,
}

impl At<'_> {
    pub fn info(&self) -> Vec<u8> {
        let mut out = Vec::new();
        text(&mut out, LABEL);
        out.extend_from_slice(&(self.network.len() as u32).to_le_bytes());
        out.extend_from_slice(self.network);
        text(&mut out, self.program);
        for number in [self.account, self.generation, self.epoch] {
            out.extend_from_slice(&number.to_le_bytes());
        }
        out
    }
}

pub struct Opening(DecapsulationKey);

impl Opening {
    pub fn of_words(words: &[u8; KEY]) -> Self {
        let mut secret = [0; KEY];
        let derived = Hkdf::<Sha256>::new(None, words).expand(SECRET_LABEL, &mut secret);
        derived.expect("32 bytes are one HKDF block");
        Opening(DecapsulationKey::from(secret))
    }

    pub fn sealing_key(&self) -> Vec<u8> {
        self.0.encapsulation_key().to_bytes().to_vec()
    }

    pub fn open(&self, sealed: &[u8], at: &At) -> Result<[u8; KEY], Refused> {
        let (enc, body) = sealed.split_at_checked(ENC).ok_or(Refused::Unopenable)?;
        let enc = Ciphertext::try_from(enc).map_err(|_| Refused::Unopenable)?;
        let shared_secret = self.0.decapsulate(&enc).into();
        let (key, nonce) = hpke::schedule(hpke::X_WING, &shared_secret, &at.info());
        let opened = hpke::aead_open(&key, &nonce, &[], body)?;
        <[u8; KEY]>::try_from(opened.as_slice()).map_err(|_| Refused::Unopenable)
    }
}

pub fn seal(
    sealing_key: &[u8],
    secret: &[u8; KEY],
    at: &At,
    random: [u8; RANDOM],
) -> Result<Vec<u8>, Refused> {
    let to = EncapsulationKey::try_from(sealing_key).map_err(|_| Refused::NoSealingKey)?;
    let (enc, shared_secret) = to.encapsulate_deterministic(&random.into());
    let (key, nonce) = hpke::schedule(hpke::X_WING, &shared_secret.into(), &at.info());
    let sealed = hpke::aead_seal(&key, &nonce, &[], secret)?;
    Ok([enc.as_slice(), &sealed].concat())
}
