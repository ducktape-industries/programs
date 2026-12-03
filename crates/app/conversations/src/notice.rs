//! Whether a message is meant for an account, and why: the one rule chat's notifier tells by, and
//! `Query::Unread` counts by, from the tables chat keeps of who is where.
use std::collections::BTreeSet;

use ::program::{Error, QueryCtx};

use crate::attributed::{mentioned, room_mentions};
use crate::hearing::Level;
use crate::listen::followed;
use crate::state::{HEADS, Stored, stored_between};
use crate::{AccountNumber, Followed, MsgRow, Notices, Principal, RoomMention, UnreadCount};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    Direct,
    Mention,
    RoomMention(RoomMention),
    Thread,
    Room,
    Notice,
}

pub fn why(
    row: &MsgRow,
    me: AccountNumber,
    followed: &Followed,
    listening: bool,
    cut: Option<Notices>,
    reader_in_app: bool,
) -> Option<Why> {
    let after = |since: u64| row.seq > since;
    let thread_since = |root| {
        let mut threads = followed.threads.iter();
        threads.find_map(|&(at, since)| (at == root).then_some(since))
    };
    let direct = followed.direct;
    let in_room = listening || followed.room.is_some_and(after);
    let calls_me = |mention: &RoomMention| in_room && mention.reaches_people(reader_in_app);
    let room_mention = room_mentions(&row.blocks).find(calls_me);
    if row.deleted || row.author == Principal::Account(me) || cut == Some(Notices::Off) {
        None
    } else if let Some(notice) = row.notice() {
        notice.concerns.contains(&me).then_some(Why::Notice)
    } else if direct {
        Some(Why::Direct)
    } else if mentioned(&row.blocks).any(|number| number == me) {
        Some(Why::Mention)
    } else if let Some(mention) = room_mention {
        Some(Why::RoomMention(mention))
    } else if row.thread.and_then(thread_since).is_some_and(after) {
        Some(Why::Thread)
    } else if listening {
        Some(Why::Room)
    } else {
        None
    }
}

pub(crate) fn unread(
    ctx: &QueryCtx,
    account: AccountNumber,
    rooms: &[(String, u64)],
) -> Result<Vec<UnreadCount>, Error> {
    let mut counted = Vec::new();
    for (root_key, since) in rooms {
        let head = HEADS
            .get(ctx, &crate::state::seq_key(root_key))?
            .unwrap_or(0)
            .max(*since);
        let rows: Vec<MsgRow> = match head > *since {
            true => stored_between(ctx, root_key, since + 1, head + 1)?
                .into_iter()
                .map(Stored::row)
                .collect(),
            false => Vec::new(),
        };
        let roots: BTreeSet<u64> = rows.iter().filter_map(|row| row.thread).collect();
        let roots: Vec<u64> = roots.into_iter().collect();
        let followed = followed(ctx, root_key.clone(), account, &roots)?;
        let level = crate::hearing::level(ctx, account, root_key)?;
        let listening = level == Level::All;
        let cut = (level == Level::Off).then_some(Notices::Off);
        let meant = rows
            .iter()
            .filter(|row| why(row, account, &followed, listening, cut, true).is_some())
            .count();
        counted.push(UnreadCount {
            root_key: root_key.clone(),
            to: head,
            meant: meant as u64,
        });
    }
    Ok(counted)
}
