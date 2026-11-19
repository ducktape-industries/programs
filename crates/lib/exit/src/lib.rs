//! An exit's credentials, derived on both ends from one X25519 exchange of the phone's chat device
//! key and the node's exit key; the file the exit publishes; and the profile a phone runs from it.
pub mod phone;
pub mod profile;
pub mod published;

#[cfg(test)]
mod tests;

use x25519_dalek::{PublicKey, StaticSecret};

pub use seal::{KEY, Refused};

const VLESS: &str = "exit/vless";
const SHORT_ID: &str = "exit/sid";
const HY2: &str = "exit/hy2";
const SEALING: &str = "exit/seal";
const UUID_BYTES: usize = 16;
const SHORT_ID_BYTES: usize = 8;
pub const CERTIFICATE_NAME: &str = "exit";

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Credential {
    pub uuid: String,
    pub short_id: String,
    pub password: String,
}

pub fn public(secret: &[u8; KEY]) -> [u8; KEY] {
    seal::device_public(secret)
}

pub fn shared(secret: &[u8; KEY], public: &[u8; KEY]) -> Result<[u8; KEY], Refused> {
    let shared = StaticSecret::from(*secret).diffie_hellman(&PublicKey::from(*public));
    match shared.was_contributory() {
        true => Ok(shared.to_bytes()),
        false => Err(Refused::LowOrderKey),
    }
}

pub fn credential(shared: &[u8; KEY]) -> Credential {
    let mut uuid = [0u8; UUID_BYTES];
    uuid.copy_from_slice(&seal::derived(shared, VLESS)[..UUID_BYTES]);
    uuid[6] = (uuid[6] & 0x0f) | 0x40;
    uuid[8] = (uuid[8] & 0x3f) | 0x80;
    Credential {
        uuid: uuid_text(&uuid),
        short_id: hex(&seal::derived(shared, SHORT_ID)[..SHORT_ID_BYTES]),
        password: hex(&seal::derived(shared, HY2)),
    }
}

pub fn sealing(shared: &[u8; KEY]) -> [u8; KEY] {
    seal::derived(shared, SEALING)
}

pub fn sealed_to(shared: &[u8; KEY]) -> [u8; KEY] {
    public(&sealing(shared))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits: Option<Vec<u8>> = text
        .chars()
        .map(|digit| digit.to_digit(16).map(|value| value as u8))
        .collect();
    let digits = digits?;
    let whole_bytes = digits.len() % 2 == 0;
    whole_bytes.then(|| {
        digits
            .chunks(2)
            .map(|pair| (pair[0] << 4) | pair[1])
            .collect()
    })
}

fn uuid_text(uuid: &[u8; UUID_BYTES]) -> String {
    let text = hex(uuid);
    let parts = [
        &text[..8],
        &text[8..12],
        &text[12..16],
        &text[16..20],
        &text[20..],
    ];
    parts.join("-")
}
