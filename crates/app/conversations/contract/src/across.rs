//! A direct conversation two networks hold together, sealed. Each network orders the MLS group its
//! own person posts to and follows a copy of the other's; what one side must tell the other of it is
//! its [`News`], which the resource's program carries over the link.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

use ::program::AccountNumber;
use abi::Refusal;

use crate::LinkId;

/// What one side tells the other.
#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub enum News {
    /// Its person writes to one of the other network: it asks for that one's reusable KeyPackage
    /// and lends its own person's, where there is one.
    Asked { package: Option<Vec<u8>> },
    /// The reusable KeyPackage it was asked for.
    Lent { package: Vec<u8> },
    /// The next commit of the group it orders, with the welcome of whom it adds and the MLS key its
    /// committer's leaf signs with. The first one, at epoch 0, starts the copy.
    Committed {
        commit: Vec<u8>,
        welcome: Option<Vec<u8>>,
        signed_by: [u8; 32],
    },
}

/// What no longer stands here once the other network refuses a news: the ask, or the group of that
/// generation.
#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
pub enum Undone {
    Ask,
    Group { generation: u64 },
}

/// News as the resource's program hears it, to carry from `ours` to `theirs`, an account of the
/// other network by its number here. `undone` is what it answers `NewsRefused` with; none where a
/// refusal changes nothing here.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct NewsTold {
    pub kind: String,
    pub id: String,
    pub ours: AccountNumber,
    pub theirs: AccountNumber,
    pub news: News,
    pub undone: Option<Undone>,
}

/// How the last ask for the other person's KeyPackage stands.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum KeysAsked {
    /// Not answered yet.
    Open,
    /// Refused by a network that had not told it takes such an ask: made again once it has.
    Untaken,
    /// Refused, with why, by one that had, or answered with a KeyPackage of another key than the
    /// person's card gives.
    Refused(Refusal),
}

/// The other side of a direct conversation with a person of another network, as `Across` answers it.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Across {
    pub ours: AccountNumber,
    pub theirs: AccountNumber,
    pub link: LinkId,
    pub account: AccountNumber,
    pub network: String,
    pub next_group: Vec<u8>,
    pub asked: Option<KeysAsked>,
    pub refused: bool,
}
