//! A page of messages read again by a reader who still has some of them: the reader names each by
//! its seq and the digest of the row it was answered with, and the answer carries only the rows
//! that are new or are answered differently now.
use std::collections::BTreeMap;

use ::program::Error;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use sha2::{Digest, Sha256};

use crate::{Address, MsgRow, PageRequest, PageResponse, Principal, Query, Reply, Resource};

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Rows {
    Roots {
        at: Address,
        viewer: Vec<Principal>,
        page: PageRequest,
    } = 0,
    Thread {
        resource: Resource,
        root_seq: u64,
        viewer: Vec<Principal>,
        page: PageRequest,
    } = 1,
    Around {
        at: Address,
        seq: u64,
        viewer: Vec<Principal>,
        page: PageRequest,
    } = 2,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowHeld {
    pub seq: u64,
    pub digest: [u8; 16],
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum RowNow {
    Held(u64) = 0,
    Row(Box<MsgRow>) = 1,
}

pub type Answered = (Option<RowNow>, PageResponse<RowNow>);

impl From<Rows> for Query {
    fn from(rows: Rows) -> Query {
        match rows {
            Rows::Roots { at, viewer, page } => Query::Roots { at, viewer, page },
            Rows::Thread {
                resource,
                root_seq,
                viewer,
                page,
            } => Query::Thread {
                resource,
                root_seq,
                viewer,
                page,
            },
            Rows::Around {
                at,
                seq,
                viewer,
                page,
            } => Query::MessagesAroundAt {
                at,
                seq,
                viewer,
                page,
            },
        }
    }
}

fn digest(row: &MsgRow) -> [u8; 16] {
    let whole: [u8; 32] = Sha256::digest(abi::encode(row)).into();
    let (first, _) = whole.split_at(16);
    let mut digest = [0; 16];
    digest.copy_from_slice(first);
    digest
}

pub fn against(reply: Reply, held: &[RowHeld]) -> Reply {
    let held: BTreeMap<u64, [u8; 16]> = held.iter().map(|row| (row.seq, row.digest)).collect();
    let now = |row: MsgRow| {
        let unchanged = (held.get(&row.seq)).is_some_and(|held| *held == digest(&row));
        match unchanged {
            true => RowNow::Held(row.seq),
            false => RowNow::Row(Box::new(row)),
        }
    };
    match reply {
        Reply::Roots(page) => Reply::Reread {
            root: None,
            rows: page.map(now),
        },
        Reply::Thread { root, replies } => Reply::Reread {
            root: root.map(now),
            rows: replies.map(now),
        },
        Reply::Messages(rows) => Reply::Reread {
            root: None,
            rows: PageResponse {
                height: 0,
                items: rows.into_iter().map(now).collect(),
                next: None,
            },
        },
        other => other,
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowsHeld(BTreeMap<u64, MsgRow>);

impl RowsHeld {
    pub fn named(&self) -> Vec<RowHeld> {
        (self.0.values())
            .map(|row| RowHeld {
                seq: row.seq,
                digest: digest(row),
            })
            .collect()
    }

    pub fn row(&self, now: RowNow) -> Result<MsgRow, Error> {
        match now {
            RowNow::Row(row) => Ok(*row),
            RowNow::Held(seq) => self.0.get(&seq).cloned().ok_or_else(|| {
                Error::new(
                    "row_not_held",
                    format!("message {seq} was answered as held, and it is not"),
                )
            }),
        }
    }

    pub fn rows(&self, now: Vec<RowNow>) -> Result<Vec<MsgRow>, Error> {
        now.into_iter().map(|now| self.row(now)).collect()
    }
}

impl<'a> FromIterator<&'a MsgRow> for RowsHeld {
    fn from_iter<I: IntoIterator<Item = &'a MsgRow>>(rows: I) -> Self {
        let served = rows.into_iter().filter(|row| row.seq != 0);
        Self(served.map(|row| (row.seq, row.clone())).collect())
    }
}
