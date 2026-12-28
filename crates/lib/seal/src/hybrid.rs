//! Sealing 32 bytes to a key whose holder may open them years later: HPKE base mode (RFC 9180) over
//! X-Wing, which is X25519 and ML-KEM-768 together, so what stands on a public chain opens to no one
//! who breaks only one of them.
use x_wing::{
    Ciphertext, Decapsulate as _, DecapsulationKey, Decapsulator as _, EncapsulationKey,
    KeyExport as _,
};

use crate::{KEY, Refused, hpke};

pub const RANDOM: usize = x_wing::ENCAPSULATION_RANDOMNESS_SIZE;
pub const PUBLIC: usize = x_wing::ENCAPSULATION_KEY_SIZE;
pub const SEALED: usize = ENC + KEY + hpke::TAG;
const ENC: usize = x_wing::CIPHERTEXT_SIZE;

pub struct Opening(DecapsulationKey);

impl Opening {
    pub fn of(secret: [u8; KEY]) -> Self {
        Opening(DecapsulationKey::from(secret))
    }

    pub fn sealing_key(&self) -> Vec<u8> {
        self.0.encapsulation_key().to_bytes().to_vec()
    }

    pub fn open(&self, sealed: &[u8], info: &[u8]) -> Result<[u8; KEY], Refused> {
        let (enc, body) = sealed.split_at_checked(ENC).ok_or(Refused::Unopenable)?;
        let enc = Ciphertext::try_from(enc).map_err(|_| Refused::Unopenable)?;
        let shared_secret = self.0.decapsulate(&enc).into();
        let (key, nonce) = hpke::schedule(hpke::X_WING, &shared_secret, info);
        let opened = hpke::aead_open(&key, &nonce, &[], body)?;
        <[u8; KEY]>::try_from(opened.as_slice()).map_err(|_| Refused::Unopenable)
    }
}

pub fn seal(
    sealing_key: &[u8],
    secret: &[u8; KEY],
    info: &[u8],
    random: [u8; RANDOM],
) -> Result<Vec<u8>, Refused> {
    let to = EncapsulationKey::try_from(sealing_key).map_err(|_| Refused::NoSealingKey)?;
    let (enc, shared_secret) = to.encapsulate_deterministic(&random.into());
    let (key, nonce) = hpke::schedule(hpke::X_WING, &shared_secret.into(), info);
    let sealed = hpke::aead_seal(&key, &nonce, &[], secret)?;
    Ok([enc.as_slice(), &sealed].concat())
}
