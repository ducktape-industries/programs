//! What a conversation's view and the view framing it say through the embed, in borsh: `Given`,
//! `ThreadOpen` answered `ThreadOpened`, and `Shown`. A field or variant is only ever appended, and
//! `decode` reads the prefix its reader knows, so an older side reads what a newer one sends.
use borsh::{BorshDeserialize, BorshSerialize};

use crate::Address;

pub fn decode<T: BorshDeserialize>(body: &[u8]) -> Option<T> {
    T::deserialize(&mut &body[..]).ok()
}

pub fn encode<T: BorshSerialize>(body: &T) -> Vec<u8> {
    borsh::to_vec(body).expect("a frame body writes to memory")
}

pub const THREAD_OPEN: &str = "conversations.thread.open";

pub const SHOWN: &str = "conversations.shown";

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Given {
    pub entry: Option<u64>,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct ThreadOpen {
    pub at: Address,
    pub root: u64,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadOpened {
    Opened,
    Below,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub at: Address,
    pub read_to: Option<u64>,
    pub threads: Vec<(u64, u64)>,
}
