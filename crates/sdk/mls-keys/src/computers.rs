//! What a device leaves beside the seals it makes for its account's recovery words: which computers run
//! the network, under the archive key those seals hold. Words typed at a network others run, which shows
//! copies of the seals, are told from it by this: nobody else can write it.
use borsh::{BorshDeserialize, BorshSerialize};
use identity_contract::device_group_key;
use mls_member::{Refused, kept, share_name};

use crate::recovery::Opened;
use crate::share_label;

pub const NONCE: usize = 24;

/// Where one device group's seals of one epoch stand, with the archive key they hold.
#[derive(Clone, Copy, Debug)]
pub struct Beside<'a> {
    pub chain: &'a [u8],
    pub account: u64,
    pub program: &'a str,
    pub archive: &'a Opened,
}

#[derive(BorshSerialize, BorshDeserialize)]
struct Computers {
    keys: Vec<Vec<u8>>,
}

impl Beside<'_> {
    /// The name it is kept under among what the account's devices share (identity's `ShareSecret`).
    pub fn name(&self) -> Result<[u8; 32], Refused> {
        let chain = String::from_utf8_lossy(self.chain);
        let (devices, epoch) = (self.devices(), self.archive.epoch);
        share_name(format!("computers {chain} {devices} {epoch}").as_bytes())
    }

    pub fn seal(&self, keys: Vec<Vec<u8>>, nonce: [u8; NONCE]) -> Option<Vec<u8>> {
        let computers = abi::encode(&Computers { keys });
        kept::seal(&self.archive.key, nonce, &self.label()?, &computers)
    }

    pub fn open(&self, sealed: &[u8]) -> Option<Vec<Vec<u8>>> {
        let opened = kept::open(&self.archive.key, &self.label()?, sealed)?;
        let computers: Computers = abi::open::read(&opened)?;
        Some(computers.keys)
    }

    fn label(&self) -> Option<String> {
        let name = self.name().ok()?;
        Some(share_label(&self.devices(), self.archive.epoch, &name))
    }

    fn devices(&self) -> String {
        device_group_key(self.program, self.account, self.archive.generation)
    }
}
