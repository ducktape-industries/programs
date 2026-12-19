//! messaging-protocol: what crosses a link to the `crosspond/messaging` role. Each write in a
//! linked room or a direct room with a user there, as its author wrote it, and every file a post or
//! an edit attaches named by its chunks, which the receiving network fetches by crosspond's Request.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations_contract::{AccountNumber, Block, Notice};
use protocol::{Protocol, Version};

include!(concat!(env!("OUT_DIR"), "/versions.rs"));

pub struct Messaging;

impl Protocol for Messaging {
    const ROLE: &'static str = "crosspond/messaging";
    const VERSIONS: &'static [Version] = VERSIONS;
    type Op = Op;
    type Answer = Answer;

    fn records() -> &'static [&'static [u8]] {
        RECORDS
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    Post {
        room: String,
        message_id: String,
        thread: Option<Named>,
        blocks: Vec<Block>,
        files: Vec<File>,
    } = 0,
    Notify {
        room: String,
        message_id: String,
        thread: Option<Named>,
        notice: Notice,
    } = 1,
    Edit {
        room: String,
        message: Named,
        blocks: Vec<Block>,
        base_rev: Option<u32>,
        files: Vec<File>,
    } = 2,
    Delete {
        room: String,
        message: Named,
    } = 3,
    React {
        room: String,
        message: Named,
        emoji: String,
        on: bool,
    } = 4,
    Seats {
        room: String,
        first: bool,
        seated: Vec<AccountNumber>,
        risen: Vec<AccountNumber>,
    } = 5,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Answer {
    Taken = 0,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Named {
    Here(String) = 0,
    There(String) = 1,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct File {
    pub path: String,
    pub snapshot: [u8; 32],
    pub size: u64,
    pub chunks: Vec<Chunk>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Chunk {
    pub sha256: [u8; 32],
    pub len: u64,
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
