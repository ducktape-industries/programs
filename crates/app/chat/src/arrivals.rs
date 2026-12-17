//! The line a room's timeline shows where someone joined it: chat's own notice, written as the one
//! who joined with who added them when someone else did, placed without telling anyone.
use ::program::{Error, ExecCtx};
use conversations::message::Status;
use conversations::{Block, Carried, Mark, Notice};

use crate::{ChannelRow, Principal};

pub const JOINED: &str = "joined";

pub(crate) fn line(
    ctx: &ExecCtx,
    room: &ChannelRow,
    joiner: &Principal,
    by: &Principal,
) -> Result<(), Error> {
    let Principal::Account(account) = joiner else {
        return Ok(());
    };
    if room.archived {
        return Ok(());
    }
    let height = ctx.env().height;
    let id = crate::namespace::id(
        &crate::discussed::kept(ctx)?,
        &format!("{JOINED}:{}:{account}:{height}", room.id),
    );
    let notice = Notice {
        kind: JOINED.into(),
        group: room.id.clone(),
        subject: JOINED.into(),
        link: None,
        status: Status::Note,
        detail: String::new(),
        concerns: Vec::new(),
    };
    let text = match by {
        Principal::Account(adder) if by != joiner => Some(format!("added by <@{adder}>")),
        _ => None,
    };
    crate::discussed::send(
        ctx,
        &conversations::Op::Relay {
            resource: crate::discussed::resource(&room.id),
            author: joiner.clone(),
            write: Carried::Notify {
                thread: None,
                message_id: id,
                notice,
                text,
            },
        },
    );
    Ok(())
}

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
