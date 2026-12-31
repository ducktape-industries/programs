//! What a conversation's frame asks its embedder of what is encrypted there: how the next post leaves, which
//! the place's program can't say before a first one did, and the key of a reply being written, which the
//! embedder has where the place's keys are. An embedder that answers neither seals nothing beyond what the
//! place's program says. Variants and fields are only appended.
use borsh::{BorshDeserialize, BorshSerialize};
use conversations_contract::{Address, Resource, frame::SealedOpened};

use crate::talk::Shown;

pub const NEXT_POST: &str = "conversations.next_post";

pub const HEARD_KEY: &str = "conversations.heard.key";

/// How the next post in `place` leaves: a [`NextPost`]. Asked as the place opens, and again whenever the
/// embedder moves `Given::seal` or began anew (`Given::start`).
#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct NextPostAsk {
    pub place: Resource,
}

#[derive(BorshSerialize, BorshDeserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextPost {
    /// not known yet, so nothing leaves an open place until it is
    Unread,
    /// as the place's program says
    AsItStands,
    /// encrypted for its reader and this agent, though the place may stand open still: its files go up
    /// encrypted too, and no reply goes into a thread
    ToAnAgent { agent: u64 },
}

/// An encrypted reply being written in `at`: `begun`, how its feed begins, holds its key under the place's.
/// The answer is the key, or none where nobody here opens it (an `Option<[u8; 32]>`).
#[derive(BorshSerialize, BorshDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct HeardKey {
    pub at: Address,
    pub begun: Vec<u8>,
}

/// The words the frame asked for, in order, with the keys to their files.
pub fn opened(shown: Vec<Shown>) -> SealedOpened {
    let mut answer = SealedOpened::default();
    for (seq, said) in shown {
        let blocks = said.map(|said| {
            answer.files.0.extend(said.files);
            said.blocks
        });
        answer.rows.push((seq, blocks));
    }
    answer
}

/// No message opened. The frame still needs one answer for each number it asked for.
pub fn unopened(seqs: &[u64]) -> SealedOpened {
    SealedOpened {
        rows: seqs.iter().map(|seq| (*seq, None)).collect(),
        ..SealedOpened::default()
    }
}
