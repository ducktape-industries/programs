//! The `model-adapter` program: harness-wire asks spelled in a provider's wire and its answers read
//! back, as queries anyone may ask; it keeps no state (`program.rs`).
mod program;
#[cfg(test)]
mod tests;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub use ::program::BlobId;
pub use program::ModelAdapter;

pub const PROGRAM: &str = "ducktape-industries/model-adapter";

pub fn describe(_op: &()) -> describe::Description {
    describe::Description {
        title: "model-adapter takes no ops".to_owned(),
        fields: Vec::new(),
    }
}

describe::export!((), describe);

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Ask {
    Turn,
    Summary,
    Model { name: String },
    Models,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Query {
    Head {
        provider: String,
        ask: Ask,
        header: Vec<u8>,
        sealed: bool,
        target: Vec<u8>,
    },
    Body {
        provider: String,
        ask: Ask,
        parts: Vec<BlobId>,
    },
    Translate {
        provider: String,
        ask: Ask,
        model: String,
        fold: Vec<u8>,
        events: Vec<Vec<u8>>,
    },
    Known {
        provider: String,
        ask: Ask,
    },
    Read {
        provider: String,
        ask: Ask,
        model: String,
        status: u16,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
        now: u64,
    },
    Budget {
        provider: String,
        headers: Vec<(String, String)>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Head {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub streams: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Translated {
    pub fold: Vec<u8>,
    pub lines: Vec<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Read {
    pub status: u16,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Head(Head),
    Body(Vec<u8>),
    Translated(Translated),
    Read(Read),
    Budget(Vec<(String, String)>),
    Known(Option<Read>),
}
