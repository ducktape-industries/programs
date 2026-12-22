use crate::{Emoji, MsgRow, Notices, Resource};
use ::program::{AccountNumber, Principal};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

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
        group: mls_groups::Group,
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

impl Moved {
    pub fn resource(&self) -> Option<Resource> {
        match self {
            Moved::Message { row, .. } => Resource::of_key(&row.root_key),
            Moved::Reaction { resource, .. }
            | Moved::Listener { resource, .. }
            | Moved::Watcher { resource, .. }
            | Moved::Notices { resource, .. }
            | Moved::Saved { resource, .. }
            | Moved::Epoch { resource, .. }
            | Moved::Wrap { resource, .. }
            | Moved::SealedBody { resource, .. }
            | Moved::SealedReader { resource, .. }
            | Moved::MlsBody { resource, .. }
            | Moved::Group { resource, .. }
            | Moved::DeviceGroup { resource, .. }
            | Moved::Commit { resource, .. }
            | Moved::Welcome { resource, .. } => Some(resource.clone()),
            Moved::KeyPackage { .. } | Moved::Emoji { .. } => None,
        }
    }
}
