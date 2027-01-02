//! Sealing to a recovery key, whose secret is words on paper: `hybrid`'s seal, bound to the account,
//! the program and the epoch whose archive key it holds.
use hkdf::Hkdf;
use sha2::Sha256;

pub use crate::hybrid::RANDOM;
use crate::{KEY, Refused, hybrid, text};

pub const SCHEME: &str = "hpke-x-wing-06";
pub(crate) const SECRET_LABEL: &[u8] = b"ducktape-seal/recovery/v1/x-wing";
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

pub struct Opening(hybrid::Opening);

impl Opening {
    pub fn of_words(words: &[u8; KEY]) -> Self {
        let mut secret = [0; KEY];
        let derived = Hkdf::<Sha256>::new(None, words).expand(SECRET_LABEL, &mut secret);
        derived.expect("32 bytes are one HKDF block");
        Opening(hybrid::Opening::of(secret))
    }

    pub fn sealing_key(&self) -> Vec<u8> {
        self.0.sealing_key()
    }

    pub fn open(&self, sealed: &[u8], at: &At) -> Result<[u8; KEY], Refused> {
        self.0.open(sealed, &at.info())
    }

    /// Opens what a program sealed to the words by `hybrid::seal`, bound to what that program writes.
    pub fn open_bound(&self, sealed: &[u8], bound_to: &[u8]) -> Result<Vec<u8>, Refused> {
        self.0.open_bytes(sealed, bound_to)
    }
}

pub fn seal(
    sealing_key: &[u8],
    secret: &[u8; KEY],
    at: &At,
    random: [u8; RANDOM],
) -> Result<Vec<u8>, Refused> {
    hybrid::seal(sealing_key, secret, &at.info(), random)
}
