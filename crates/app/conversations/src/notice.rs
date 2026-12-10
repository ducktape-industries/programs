//! Whether a message is meant for an account, and why: the one rule chat's notifier tells by,
//! from the tables chat keeps of who is where.
use crate::attributed::{mentioned, room_mentions};
use crate::{AccountNumber, Followed, MsgRow, Notices, Principal, RoomMention};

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
