//! An answer's words as they form, heard over the lane `<model's name>/live-model-feed` from the node
//! that answers the call. A view asks with what LiveFeed says (`lane.follow`), and the node writes the
//! answer's events from the first (`model_wire::forming::line`) to whom the ask lets hear them.
//! Nothing on chain says who does.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const NAME: &str = "live-model-feed";

pub fn lane(program: &str) -> String {
    format!("{program}/{NAME}")
}

/// Where one open call's answer is heard, as `lane.follow` takes it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LiveFeed {
    pub lane: String,
    pub node: Vec<u8>,
    /// A [`Hearing`], for the node to read.
    pub ask: Vec<u8>,
}

/// One attempt at a call, and the height from which the chain names it to its node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Hearing {
    pub call: u64,
    pub turn: u64,
    pub since: u64,
}

/// The name one attempt's words are said under on the node that makes it.
pub fn named(call: u64, turn: u64) -> Vec<u8> {
    abi::encode(&(call, turn))
}
