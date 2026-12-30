//! What a network tells the networks linked to it of one of its accounts.
use abi::BlobId;
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::{Account, Nature};

/// What a network tells the networks linked to it of one of its accounts. It crosses in an
/// [`Open`], so it may gain fields at its end.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Crossing {
    pub name: String,
    pub avatar: Option<BlobId>,
    pub updated_at: u64,
    pub nature: Open<Nature>,
    pub keys: Later<Vec<RoleKey>>,
}

/// The live MLS key an account sits under in the groups of the program that fills a protocol's
/// role. A linked network's program for that protocol may go by another id, so the role names it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RoleKey {
    pub role: String,
    pub mls_signature_key: [u8; 32],
}

impl Account {
    pub fn crossing(&self) -> Option<Crossing> {
        let nature = self.nature()?;
        Some(Crossing {
            name: self.card.name.clone(),
            avatar: self.card.avatar,
            updated_at: self.card.updated_at,
            nature: Open::of(&nature),
            keys: Later::default(),
        })
    }
}
