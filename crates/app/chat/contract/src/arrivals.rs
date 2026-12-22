use crate::Principal;
use conversations_contract::{Block, Mark};

pub const JOINED: &str = "joined";

pub fn joined_by<'a>(
    chat: &str,
    message_id: &str,
    blocks: &'a [Block],
) -> Option<Option<&'a Principal>> {
    if !crate::namespace::is_of(message_id, chat) {
        return None;
    }
    let [Block::Notice(notice), added @ ..] = blocks else {
        return None;
    };
    if notice.kind != JOINED {
        return None;
    }
    let mut marks = added
        .iter()
        .flat_map(Block::spans)
        .flat_map(|span| &span.marks);
    let by = marks.find_map(|mark| match mark {
        Mark::Mention(by) => Some(by),
        _ => None,
    });
    Some(by)
}
