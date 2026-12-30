//! What the deprecated query `Held` answered, the comments pages once kept itself, in the shape other
//! networks know. It answers no rows any more, so nothing here changes with the conversations of today.
use ::program::{AccountNumber, BlobId, Principal};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use messaging_trait::message::Block;
use resource_trait::Resource;

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub rows: Vec<Moved>,
    pub through: Vec<u8>,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum Moved {
    Message {
        row: MsgRow,
        in_timeline: bool,
        client: Option<String>,
    },
    Reaction {
        resource: Resource,
        seq: u64,
        emoji: String,
        by: Principal,
    },
    Listener {
        resource: Resource,
        account: AccountNumber,
        since: u64,
    },
    Watcher {
        resource: Resource,
        account: AccountNumber,
        since: u64,
    },
    Notices {
        resource: Resource,
        account: AccountNumber,
        notices: Notices,
    },
    Saved {
        resource: Resource,
        account: AccountNumber,
        at: u64,
        seq: u64,
    },
    Epoch {
        resource: Resource,
        epoch: u64,
    },
    Wrap {
        resource: Resource,
        device: [u8; 32],
        epoch: u64,
        wrapped: Vec<u8>,
        unopenable: bool,
    },
    SealedBody {
        resource: Resource,
        seq: u64,
        epoch: u64,
        nonce: [u8; 24],
        ct: Vec<u8>,
    },
    SealedReader {
        resource: Resource,
        account: AccountNumber,
    },
    MlsBody {
        resource: Resource,
        seq: u64,
        message: Vec<u8>,
    },
    Group {
        resource: Resource,
        group: Group,
    },
    DeviceGroup {
        device: Vec<u8>,
        resource: Resource,
    },
    KeyPackage {
        device: Vec<u8>,
        bytes: Vec<u8>,
        last_resort: bool,
    },
    Commit {
        resource: Resource,
        epoch: u64,
        commit: Vec<u8>,
    },
    Welcome {
        resource: Resource,
        epoch: u64,
        welcome: Vec<u8>,
    },
    Emoji {
        emoji: Emoji,
    },
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct MsgRow {
    pub root_key: String,
    pub seq: u64,
    pub message_id: String,
    pub author: Principal,
    pub height: u64,
    pub time: u64,
    pub blocks: Vec<Block>,
    pub text: String,
    pub deleted: bool,
    pub edited: bool,
    pub rev: u32,
    pub edited_at: Option<u64>,
    pub base_rev: Option<u32>,
    pub thread: Option<u64>,
    pub reply_count: u64,
    pub last_reply_seq: Option<u64>,
    pub reactions: Vec<Reaction>,
    pub tags: Vec<String>,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Reaction {
    pub emoji: String,
    pub count: u64,
    pub reacted_by_me: bool,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub enum Notices {
    Mentions,
    Off,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Emoji {
    pub name: String,
    pub image: BlobId,
    pub added_by: Principal,
    pub added_at: u64,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub leaves: Vec<Option<Leaf>>,
    pub behind: bool,
    pub seated: Vec<AccountNumber>,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Leaf {
    pub device: Vec<u8>,
    pub account: AccountNumber,
    pub mls_signature_key: [u8; 32],
    pub added: u64,
    pub rejoining: bool,
}
