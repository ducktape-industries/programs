//! The line a room's timeline shows where someone joined it: chat's own notice by the one who
//! joined, with who added them when someone else did, placed without telling anyone.
use ::program::{Error, ExecCtx};

use crate::message::Status;
use crate::state::HEADS;
use crate::{Block, ChannelRow, Mark, Notice, Principal, Span};

pub const JOINED: &str = "joined";

pub(crate) fn line(
    ctx: &ExecCtx,
    room: &ChannelRow,
    joiner: &Principal,
    by: &Principal,
) -> Result<(), Error> {
    if room.archived || *joiner == Principal::Root {
        return Ok(());
    }
    let seq = HEADS.get(ctx, &room.id)?.unwrap_or(0) + 1;
    let id = crate::namespace::id(crate::PROGRAM, &format!("{JOINED}:{}:{seq}", room.id));
    let notice = Notice {
        kind: JOINED.into(),
        group: room.id.clone(),
        subject: JOINED.into(),
        link: None,
        status: Status::Note,
        detail: String::new(),
        concerns: Vec::new(),
    };
    let adder = match by {
        Principal::Account(account) if by != joiner => Some(*account),
        _ => None,
    };
    let added = adder.map(|account| {
        Block::Paragraph(vec![
            Span::plain("added by "),
            Span {
                text: format!("<@{account}>"),
                marks: vec![Mark::Mention(Principal::Account(account))],
            },
        ])
    });
    let blocks = std::iter::once(Block::Notice(notice))
        .chain(added)
        .collect();
    crate::ops::place(ctx, joiner, room.id.clone(), id, blocks, None, false)?;
    Ok(())
}

pub fn joined_by<'a>(message_id: &str, blocks: &'a [Block]) -> Option<Option<&'a Principal>> {
    if !crate::namespace::is_of(message_id, crate::PROGRAM) {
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
