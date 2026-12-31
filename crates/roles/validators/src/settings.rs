//! What a network runs by.
use abi::AccountNumber;
use abi::kernel::validators::{Limits, QueryPolicy};
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::protocol::{Activation, Core, Start, Turns};
use crate::web::Web;

/// What the network runs by, and what a vote has coming of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Settings {
    /// Whom the network answers.
    pub queries: QueryPolicy,
    /// None where nothing bounds what a run spends.
    pub limits: Option<Limits>,
    pub next_limits: Option<NextLimits>,
    /// The milliseconds between blocks, none where the nodes keep the time they were founded with.
    pub block_time: Option<u64>,
    pub next_block_time: Option<NextBlockTime>,
    /// What the network began with.
    pub start: Option<Start>,
    /// The web app its nodes serve.
    pub web: Option<Web>,
    /// The protocol version in force at the block asked for.
    pub protocol: Option<Activation>,
    /// The binaries voted for that version.
    pub core: Option<Core>,
    /// How far the validators are with the core voted last.
    pub turns: Option<Open<Turns>>,
    /// How often the network decided what its computers run, which a vote on a core names as the ones
    /// before it. None where nobody votes on that.
    pub decisions: Option<u64>,
    /// That the network is over; none while it goes on.
    pub ended: Later<Option<Open<Ended>>>,
}

/// Who ended the network and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ended {
    /// Whose approval was the last the vote took: where several people approved, not whoever asked for it. None where a
    /// computer's key that is on nobody's account gave it.
    pub by: Option<AccountNumber>,
    /// In Unix milliseconds.
    pub at: u64,
    pub height: u64,
    /// The last notice of it was made, and the usual time for one to reach a phone has passed since. It is no proof
    /// that a phone rang.
    pub told: Later<bool>,
}

/// The limits a vote has coming, `None` for none at all, and the block they begin at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NextLimits {
    pub limits: Option<Limits>,
    pub from: u64,
}

/// The milliseconds between blocks a vote has coming, and the block they begin at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NextBlockTime {
    pub millis: u64,
    pub from: u64,
}
