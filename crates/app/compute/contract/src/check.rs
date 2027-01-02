//! How a CI program asked for a check's run before the `runner` trait: the shape of an op that is only
//! refused now, kept so that nobody reads another in its place.
use abi::BlobId;
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Asked {
    Offered(Open<CheckOffer>),
    Withdrawn { check: u64, at: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CheckOffer {
    pub check: u64,
    pub repo: String,
    pub commit: String,
    pub workflow: String,
    pub job: String,
    pub attempt: u32,
    pub runs_on: Vec<String>,
    pub toolchain: Option<String>,
    pub folder: String,
    pub steps: Vec<String>,
    pub env: Vec<(String, String)>,
    pub inputs: Vec<Input>,
    pub keep: String,
    pub outputs: Keep,
    pub cache: Cache,
    pub ahead: bool,
    pub first: Later<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Input {
    pub path: String,
    pub from: From,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum From {
    Forge {
        repo: String,
        commit: String,
        depth: u64,
        beside: Option<Branch>,
    },
    Files {
        path: String,
    },
    Blob(BlobId),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Branch {
    pub name: String,
    pub commit: String,
    pub depth: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Keep {
    Files,
    Blobs { kind: Option<String> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Cache {
    pub line: String,
    pub writes: bool,
}
