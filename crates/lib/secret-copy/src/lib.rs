//! A secret's value as one reader keeps it: sealed to the X-Wing key which the reader's account key
//! makes, bound to whose secret it is and who reads it, and padded so its size says little of the
//! value's. The secrets program's README gives the same bytes for a client that links none of this.
#[cfg(test)]
mod tests;

use borsh::{BorshDeserialize as _, BorshSerialize};
use hkdf::Hkdf;
pub use seal::Refused;
use seal::{KEY, hybrid};
use sha2::Sha256;

pub const PUBLIC: usize = hybrid::PUBLIC;
pub const RANDOM: usize = hybrid::RANDOM;
/// What a sealed copy is longer than the padded value in it.
pub const ADDED: usize = hybrid::ADDED;
pub const PADDED_TO: usize = 256;

/// The value's length goes before it.
const LENGTH: usize = 4;
const KEY_LABEL: &[u8] = b"ducktape-secrets/key/v1/x-wing";
const COPY_LABEL: &str = "ducktape-secrets/copy/v1";

/// Which copy it is: one reader's, of one secret, under one of the reader's account keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize)]
pub struct At<'a> {
    pub network: &'a [u8],
    /// The name the program's device groups are kept under.
    pub program: &'a str,
    pub owner: u64,
    pub name: &'a str,
    pub reader: u64,
    pub account_key: [u8; KEY],
}

impl At<'_> {
    pub fn info(&self) -> Vec<u8> {
        borsh::to_vec(&(COPY_LABEL, self)).expect("writing to memory does not fail")
    }
}

/// What opens the copies sealed under one account key.
pub struct Opening(hybrid::Opening);

impl Opening {
    pub fn of_account_key(seed: &[u8; KEY]) -> Self {
        let mut secret = [0; KEY];
        let derived = Hkdf::<Sha256>::new(None, seed).expand(KEY_LABEL, &mut secret);
        derived.expect("32 bytes are one HKDF block");
        Opening(hybrid::Opening::of(secret))
    }

    pub fn sealing_key(&self) -> Vec<u8> {
        self.0.sealing_key()
    }

    pub fn open(&self, sealed: &[u8], at: &At) -> Result<Vec<u8>, Refused> {
        let padded = self.0.open_bytes(sealed, &at.info())?;
        unpadded(&padded).ok_or(Refused::Unopenable)
    }
}

pub fn seal(
    sealing_key: &[u8],
    value: &[u8],
    at: &At,
    random: [u8; RANDOM],
) -> Result<Vec<u8>, Refused> {
    hybrid::seal(sealing_key, &padded(value)?, &at.info(), random)
}

/// How long the copy of a value of this many bytes is.
pub fn len(value: usize) -> usize {
    (LENGTH + value).next_multiple_of(PADDED_TO) + ADDED
}

fn padded(value: &[u8]) -> Result<Vec<u8>, Refused> {
    let mut padded = borsh::to_vec(value).map_err(|_| Refused::TooLong)?;
    padded.resize(padded.len().next_multiple_of(PADDED_TO), 0);
    Ok(padded)
}

fn unpadded(padded: &[u8]) -> Option<Vec<u8>> {
    let mut left = padded;
    let value = Vec::<u8>::deserialize(&mut left).ok()?;
    let is_padding = left.iter().all(|byte| *byte == 0);
    is_padding.then_some(value)
}
