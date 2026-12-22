//! A page of messages read again by a reader who still has some of them: the reader names each by
//! its seq and the digest of the row it was answered with, and the answer carries only the rows
//! that are new or are answered differently now.
use crate::{MsgRow, PageResponse, Reply};
pub use conversations_contract::reread::*;
use std::collections::BTreeMap;

pub type Answered = (Option<RowNow>, PageResponse<RowNow>);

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
