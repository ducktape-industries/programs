//! What a resource's program tells conversations about a resource (whether it exists, who reads
//! and posts in its conversation, the group it is sealed to), the hooks it registered (each a variant
//! tag of its own Op or Query read raw as `[tag] ++ borsh(fields)`), its switches, and what it is told.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

use ::program::{AccountNumber, Principal};

use crate::{Block, Notice};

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
pub enum Readers {
    Anyone,
    Peers(Vec<AccountNumber>),
}

impl Readers {
    pub fn admit(&self, account: AccountNumber) -> bool {
        match self {
            Readers::Anyone => true,
            Readers::Peers(peers) => peers.contains(&account),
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
pub enum Posting {
    Anyone,
    Asked,
    Closed,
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
pub struct Access {
    pub readers: Readers,
    pub group: Option<Vec<u8>>,
    pub posting: Posting,
    pub hears_posts: bool,
    pub moving: bool,
}

impl Access {
    pub const OPEN: Access = Access {
        readers: Readers::Anyone,
        group: None,
        posting: Posting::Anyone,
        hears_posts: false,
        moving: false,
    };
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
    PartialEq,
    Eq,
)]
pub struct Linked {
    pub kind: String,
    pub id: String,
    pub seq: Option<u64>,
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
pub struct Label {
    pub title: String,
    pub path: Vec<String>,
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

/// A post at any resource as a program watching every post is told it: where, which message, who
/// wrote it, the seq of its thread's first message, whom it mentions, and whether it is a notice.
/// Its blocks stay in conversations.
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
pub struct Posted {
    pub resource: crate::Resource,
    pub seq: u64,
    pub message_id: String,
    pub author: Principal,
    pub thread: Option<u64>,
    pub mentions: Vec<AccountNumber>,
    pub notice: bool,
}

/// Who may post at `resource` may have changed: whether `account` still may, or, with none,
/// whether anyone there still may.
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
pub struct AccessChanged {
    pub resource: crate::Resource,
    pub account: Option<AccountNumber>,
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
