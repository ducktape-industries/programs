//! What a program that shares a conversation's keeping with this one tells it of a resource (the
//! group it is sealed to, whether it hears each post, whether its older history still moves here),
//! and what one built before the `resource` trait does: the hooks it registered (each a variant
//! tag of its own Op or Query read raw as `[tag] ++ borsh(fields)`), its switches, and what it is told.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

use ::program::{AccountNumber, Principal};

use crate::{Block, Notice};
pub use resource_trait::before::{Access, Linked};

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
pub struct Tags {
    pub query: u8,
    pub reply: u8,
}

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
pub struct Hooks {
    pub discussable: Tags,
    pub may_post: Option<Tags>,
    pub told: Option<u8>,
    pub link: Option<Tags>,
    pub hand: Option<Hand>,
    pub label: Option<Tags>,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Switch {
    /// A new message at a part of a resource leaves an activity notice in the conversation above it.
    NotifyParent = 0,
    /// A resource's conversations take thread replies.
    Threads = 1,
}

impl Switch {
    pub const ALL: [Switch; 2] = [Switch::NotifyParent, Switch::Threads];

    pub const fn default_on(self) -> bool {
        match self {
            Switch::NotifyParent => false,
            Switch::Threads => true,
        }
    }
}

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
pub struct Hand {
    pub held: Tags,
    pub handed: u8,
    pub holds: Tags,
}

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
pub enum Event {
    Posted {
        thread: Option<String>,
        blocks: Vec<Block>,
        notice: bool,
        mentions: Vec<AccountNumber>,
    },
    Edited {
        blocks: Vec<Block>,
        base_rev: Option<u32>,
    },
    Deleted,
    Reacted {
        emoji: String,
        on: bool,
    },
}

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
pub struct Told {
    pub kind: String,
    pub id: String,
    pub seq: u64,
    pub message_id: String,
    pub author: Principal,
    pub event: Event,
}

/// A write at one of a program's resources, as that program hears it: which message, whose, and
/// what was done. A block or a kind of write its build does not know leaves the rest of it read.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub kind: String,
    pub id: String,
    pub seq: u64,
    pub message_id: String,
    pub author: Principal,
    pub writing: Open<Writing>,
}

/// What a [`Written`] did.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum Writing {
    /// A new message.
    Posted {
        thread: Option<String>,
        blocks: Open<Vec<Block>>,
        notice: bool,
        mentions: Vec<AccountNumber>,
    },
    /// Its blocks written again.
    Edited {
        blocks: Open<Vec<Block>>,
        base_rev: Option<u32>,
    },
    /// Taken back.
    Deleted,
    /// A reaction put on or taken off.
    Reacted { emoji: String, on: bool },
}

impl From<Told> for Written {
    fn from(told: Told) -> Self {
        let writing = match told.event {
            Event::Posted {
                thread,
                blocks,
                notice,
                mentions,
            } => Writing::Posted {
                thread,
                blocks: blocks.into(),
                notice,
                mentions,
            },
            Event::Edited { blocks, base_rev } => Writing::Edited {
                blocks: blocks.into(),
                base_rev,
            },
            Event::Deleted => Writing::Deleted,
            Event::Reacted { emoji, on } => Writing::Reacted { emoji, on },
        };
        Self {
            kind: told.kind,
            id: told.id,
            seq: told.seq,
            message_id: told.message_id,
            author: told.author,
            writing: writing.into(),
        }
    }
}

impl Written {
    pub fn told(self) -> Option<Told> {
        let event = match self.writing.read()? {
            Writing::Posted {
                thread,
                blocks,
                notice,
                mentions,
            } => Event::Posted {
                thread,
                blocks: blocks.read()?,
                notice,
                mentions,
            },
            Writing::Edited { blocks, base_rev } => Event::Edited {
                blocks: blocks.read()?,
                base_rev,
            },
            Writing::Deleted => Event::Deleted,
            Writing::Reacted { emoji, on } => Event::Reacted { emoji, on },
        };
        Some(Told {
            kind: self.kind,
            id: self.id,
            seq: self.seq,
            message_id: self.message_id,
            author: self.author,
            event,
        })
    }
}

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
pub enum Carried {
    Post {
        thread: Option<String>,
        message_id: String,
        blocks: Vec<Block>,
    },
    Notify {
        thread: Option<String>,
        message_id: String,
        notice: Notice,
        text: Option<String>,
    },
    Edit {
        message_id: String,
        blocks: Vec<Block>,
        base_rev: Option<u32>,
    },
    Delete {
        message_id: String,
    },
    React {
        message_id: String,
        emoji: String,
        on: bool,
    },
    Sealed {
        thread: Option<String>,
        message_id: String,
        message: Vec<u8>,
    },
}

impl store::KeyCodec for crate::Switch {
    fn encode_key(&self, out: &mut Vec<u8>) {
        (*self as u8).encode_key(out);
    }

    fn decode_key(bytes: &mut &[u8]) -> Option<Self> {
        let tag = u8::decode_key(bytes)?;
        crate::Switch::ALL
            .into_iter()
            .find(|switch| *switch as u8 == tag)
    }
}
