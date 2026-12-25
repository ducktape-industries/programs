use crate::{Address, MsgRow, PageRequest, Principal, Query, Resource};
use ::program::Error;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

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
    Between {
        at: Address,
        viewer: Vec<Principal>,
        from: u64,
        before: Option<u64>,
        limit: u64,
    } = 3,
    Replies {
        resource: Resource,
        root_seq: u64,
        viewer: Vec<Principal>,
        from: u64,
        before: Option<u64>,
        page: PageRequest,
    } = 4,
    RepliesFrom {
        resource: Resource,
        root_seq: u64,
        viewer: Vec<Principal>,
        from: u64,
        page: PageRequest,
    } = 5,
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
            Rows::Between {
                at,
                viewer,
                from,
                before,
                limit,
            } => Query::RootsBetween {
                at,
                viewer,
                from,
                before,
                limit,
            },
            Rows::Replies {
                resource,
                root_seq,
                viewer,
                from,
                before,
                page,
            } => Query::RepliesBetween {
                resource,
                root_seq,
                viewer,
                from,
                before,
                page,
            },
            Rows::RepliesFrom {
                resource,
                root_seq,
                viewer,
                from,
                page,
            } => Query::RepliesFrom {
                resource,
                root_seq,
                viewer,
                from,
                page,
            },
        }
    }
}

pub fn digest(row: &MsgRow) -> [u8; 16] {
    let whole: [u8; 32] = Sha256::digest(abi::encode(row)).into();
    let (first, _) = whole.split_at(16);
    let mut digest = [0; 16];
    digest.copy_from_slice(first);
    digest
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowsHeld(pub BTreeMap<u64, MsgRow>);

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
