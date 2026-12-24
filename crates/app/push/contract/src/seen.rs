//! What a device tells its network's sender its person saw, and what the sender keeps back for it.
use abi::AccountNumber;
use abi::open::Open;
use abi::role::halo::MAX_PAGE;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::device::to_sender;
use crate::{Key, Sealed};

pub const WAIT_MS: u64 = 60_000;

/// The notices a device knows its person saw, by the numbers of their changes at the notifications role.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Saw {
    pub changes: Vec<u64>,
}

/// What one device said its person saw, by its place among what the account's devices said.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SeenAt {
    pub account: AccountNumber,
    pub order: u64,
}

/// An account's alerts up to a change, which wait for their person to see them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Waiting {
    pub account: AccountNumber,
    pub through: u64,
}

impl Saw {
    pub const MOST: usize = MAX_PAGE as usize;

    pub fn seal(
        &self,
        program: &str,
        sender: &Key,
        random: &delivery::Seeds,
    ) -> Result<Sealed<Open<Saw>>, delivery::Refused> {
        to_sender(abi::encode(&Open::of(self)), program, sender, random).map(Sealed::new)
    }

    pub fn of(opened: &[u8]) -> Vec<u64> {
        let saw = abi::decode::<Open<Saw>>(opened).ok();
        let saw = saw.and_then(|saw| saw.read());
        let mut changes = saw.map(|saw| saw.changes).unwrap_or_default();
        changes.truncate(Self::MOST);
        changes
    }
}
