//! The line a room's timeline shows where someone joined it: chat's own notice, written as the one
//! who joined with who added them when someone else did, placed without telling anyone.
use ::program::{Error, ExecCtx};
pub(crate) use chat_contract::JOINED;

use messaging_trait::message::Status;
use messaging_trait::{Address, Notice, Post, Said};

use crate::{ChannelRow, Principal};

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
    let line = Post {
        at: Address::of(crate::discussed::resource(&room.id)),
        message_id: id,
        said: Said::Notice {
            notice,
            text,
            by: None,
        },
        author: Some(joiner.clone()),
    };
    messaging_trait::try_post(ctx, line);
    Ok(())
}
