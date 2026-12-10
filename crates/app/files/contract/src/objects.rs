//! What a snapshot is made of, each a kernel blob: chunks of bytes, files that list their chunks,
//! trees of named nodes with each node's creator and write list, and snapshots naming a root tree.
use std::collections::BTreeMap;

use ::program::{AccountNumber, BlobId, Ownership, Principal};
use borsh::{BorshDeserialize, BorshSerialize};

use crate::{CHUNK_SIZE, Node};

pub const CHUNK: &str = "chunk";
pub const FILE: &str = "file";
pub const TREE: &str = "tree";
pub const SNAPSHOT: &str = "snapshot";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct FileObj {
    pub size: u64,
    pub chunks: Vec<BlobId>,
    pub meta: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    pub chunk: BlobId,
    pub within: u64,
    pub take: u64,
}

impl FileObj {
    pub fn pieces(&self, offset: u64, len: u64) -> Result<Vec<Piece>, u64> {
        let end = offset.saturating_add(len).min(self.size);
        let mut pieces = Vec::new();
        let mut at = offset.min(end);
        while at < end {
            let index = at / CHUNK_SIZE;
            let within = at % CHUNK_SIZE;
            let take = (end - at).min(CHUNK_SIZE - within);
            let chunk = *self.chunks.get(index as usize).ok_or(index)?;
            pieces.push(Piece {
                chunk,
                within,
                take,
            });
            at += take;
        }
        Ok(pieces)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Tree {
    pub entries: BTreeMap<String, Node>,
    pub access: BTreeMap<String, Access>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Access {
    pub creator: Option<AccountNumber>,
    pub write: Option<Ownership>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct SnapshotObj {
    pub root: BlobId,
    pub parent: Option<BlobId>,
    pub author: Principal,
    pub height: u64,
    pub time: u64,
    pub message: String,
}
