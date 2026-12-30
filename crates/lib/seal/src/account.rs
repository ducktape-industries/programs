//! Sealing to an account's key: the X-Wing key that its devices draw from the secret they share, one for
//! each version. Whoever has the public half seals to it, bound to whose key it is, which version and
//! what for; the devices open. A later version's secret opens the ones before it, too (`earlier`).
use hkdf::Hkdf;
use sha2::Sha256;

pub use crate::hybrid::{ADDED, PUBLIC, RANDOM};
use crate::{KEY, Refused, hybrid, text};

pub const SCHEME: &str = crate::recovery::SCHEME;
const LABEL: &str = "ducktape-seal/account/v1";
const KEY_LABEL: &[u8] = b"ducktape-seal/account/v1/x-wing";
const EARLIER_LABEL: &[u8] = b"ducktape-seal/account/v1/earlier";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct At<'a> {
    pub network: &'a [u8],
    pub account: u64,
    pub version: u32,
    /// What the sealer writes to say what it seals.
    pub label: &'a [u8],
}

impl At<'_> {
    pub fn info(&self) -> Vec<u8> {
        let bytes = |out: &mut Vec<u8>, bytes: &[u8]| {
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(bytes);
        };
        let mut out = Vec::new();
        text(&mut out, LABEL);
        bytes(&mut out, self.network);
        out.extend_from_slice(&self.account.to_le_bytes());
        out.extend_from_slice(&self.version.to_le_bytes());
        bytes(&mut out, self.label);
        out
    }
}

fn drawn(secret: &[u8; KEY], label: &[u8]) -> [u8; KEY] {
    let mut key = [0; KEY];
    let derived = Hkdf::<Sha256>::new(None, secret).expand(label, &mut key);
    derived.expect("32 bytes are one HKDF block");
    key
}

/// The key under which the secrets of the versions before this one lie.
pub fn earlier(secret: &[u8; KEY]) -> [u8; KEY] {
    drawn(secret, EARLIER_LABEL)
}

/// What opens the things sealed to one version of an account's key.
pub struct Opening(hybrid::Opening);

impl Opening {
    pub fn of(secret: &[u8; KEY]) -> Self {
        Opening(hybrid::Opening::of(drawn(secret, KEY_LABEL)))
    }

    /// The version's public half.
    pub fn sealing_key(&self) -> Vec<u8> {
        self.0.sealing_key()
    }

    pub fn open(&self, sealed: &[u8], at: &At) -> Result<Vec<u8>, Refused> {
        self.0.open_bytes(sealed, &at.info())
    }
}

pub fn seal(
    public: &[u8],
    at: &At,
    plain: &[u8],
    random: [u8; RANDOM],
) -> Result<Vec<u8>, Refused> {
    hybrid::seal(public, plain, &at.info(), random)
}
