//! What an account's recovery words open: the archive key of each device group the account's devices
//! sealed to the words' key in identity. The app opens them as the words are typed and leaves each
//! program's to its view under `SECRET`; the words themselves are kept nowhere.
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSerialize};
use identity_contract::RecoverySeal;
use seal::recovery::{At, Opening};

pub use seal::recovery::{RANDOM, SCHEME};

pub const SECRET: &str = "recovery/opened";

pub const LABEL_ON_THE_ACCOUNT: &str = identity_contract::RECOVERY_KEY_LABEL;

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Opened {
    pub generation: u64,
    pub epoch: u64,
    pub key: [u8; 32],
}

pub struct Words(Opening);

fn at<'a>(
    network: &'a [u8],
    account: u64,
    program: &'a str,
    (generation, epoch): (u64, u64),
) -> At<'a> {
    At {
        network,
        account,
        program,
        generation,
        epoch,
    }
}

impl Words {
    pub fn of(secret: &[u8; 32]) -> Self {
        Words(Opening::of_words(secret))
    }

    pub fn sealing_key(&self) -> Vec<u8> {
        self.0.sealing_key()
    }

    /// Opens what a program sealed to the words under what that program writes, or nothing.
    pub fn open_bound(&self, sealed: &[u8], bound_to: &[u8]) -> Option<Vec<u8>> {
        self.0.open_bound(sealed, bound_to).ok()
    }

    pub fn open(
        &self,
        chain_id: &str,
        account: u64,
        seals: &[RecoverySeal],
    ) -> BTreeMap<String, Vec<Opened>> {
        let network = crate::network(chain_id);
        let mut opened: BTreeMap<String, Vec<Opened>> = BTreeMap::new();
        for seal in seals {
            let sealed_at = (seal.generation, seal.epoch);
            let at = at(network.as_bytes(), account, &seal.program, sealed_at);
            if let Ok(key) = self.0.open(&seal.sealed, &at) {
                opened
                    .entry(seal.program.clone())
                    .or_default()
                    .push(Opened {
                        generation: seal.generation,
                        epoch: seal.epoch,
                        key,
                    });
            }
        }
        opened
    }
}

pub fn seal(
    sealing_key: &[u8],
    network: &[u8],
    account: u64,
    program: &str,
    archive: &Opened,
    random: [u8; RANDOM],
) -> Result<Vec<u8>, seal::Refused> {
    let at = at(
        network,
        account,
        program,
        (archive.generation, archive.epoch),
    );
    seal::recovery::seal(sealing_key, &archive.key, &at, random)
}
