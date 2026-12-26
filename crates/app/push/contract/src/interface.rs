//! What the push role keeps of a network's route and of each enrolled device, as a device reads it
//! back. Whatever program a network seats at the role answers with these.
use abi::carrier::crosspond::LinkId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Key;

pub const ROLE: &str = notifications_contract::CARRIER;

/// The app publisher's relay as a route names it: where it answers, the key a device seals its
/// provider token to, and the key a browser subscribes with, none where it reaches no browser.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RelayAt {
    pub at: String,
    pub key: Key,
    pub web: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Routed {
    pub link: Option<LinkId>,
    pub key: Key,
    pub relay: RelayAt,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Registration {
    pub generation: u64,
    pub sender: Key,
    pub order: u64,
    pub sealed: Vec<u8>,
}
