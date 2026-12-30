//! What a device reads of an encrypted text while no app of its runs: the newest key of a thing as it was
//! lent for that, and the words that a notice of the text carries, encrypted as a text of their own.
use borsh::{BorshDeserialize, BorshSerialize};

use crate::KEY;

/// The key of the newest version of a thing, as the device's own keeping has it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Lent {
    pub bound_to: String,
    pub kind: String,
    pub id: String,
    pub version: u32,
    pub key: [u8; KEY],
}

/// What a notice of a text says.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Words {
    pub by: Option<String>,
    pub text: String,
}

impl Words {
    pub fn to_plain(&self) -> Vec<u8> {
        borsh::to_vec(self).expect("writing to memory does not fail")
    }

    pub fn of_plain(plain: &[u8]) -> Option<Self> {
        borsh::from_slice(plain).ok()
    }
}

pub fn notice_of(item: &str) -> String {
    format!("{item}/notice")
}
