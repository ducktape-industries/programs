//! The checks an op passes before it writes. Each refuses with the reason a
//! view can act on (`program::refuse`); none writes.
use ::program::{Env, Error, Origin, QueryCtx, invalid, unauthorized, wrong_state};

use crate::state::MEMBERS;
use crate::{Block, ChannelRow, MsgRow, Notice, Principal, is_direct};

pub(crate) fn id(what: &str, id: &str) -> Result<(), Error> {
    if id.is_empty() {
        return Err(invalid(format!("{what} is empty")));
    }
    if id.contains('/') {
        return Err(invalid(format!("{what} holds a '/'")));
    }
    Ok(())
}

pub(crate) fn seats_by_anyone(channel: &ChannelRow, member: bool) -> bool {
    member && !channel.members_only()
}

pub(crate) fn namespace(id: &str, env: &Env) -> Result<(), Error> {
    let Some(prefix) = crate::namespace::program(id) else {
        return Ok(());
    };
    let allowed = match &env.origin {
        Origin::Program(program) => prefix == ::program::slug(program),
        Origin::Root => true,
        Origin::Signed(_) => false,
    };
    if !allowed {
        return Err(unauthorized(
            "colon ids belong to their program namespace: use your program namespace or an id without a colon",
        ));
    }
    Ok(())
}

pub(crate) fn channel_id(channel_id: &str, env: &Env) -> Result<(), Error> {
    id("channel_id", channel_id)?;
    namespace(channel_id, env)?;
    if is_direct(channel_id) {
        return Err(unauthorized(
            "dm ids open only through CreateDmChannel or CreateForeignDm",
        ));
    }
    Ok(())
}

pub(crate) fn name(name: &str) -> Result<(), Error> {
    if name.trim().is_empty() {
        return Err(invalid("a name is not blank"));
    }
    Ok(())
}

pub(crate) fn emoji(emoji: &str) -> Result<(), Error> {
    if emoji.is_empty() || emoji.contains('/') {
        return Err(invalid("not an emoji"));
    }
    Ok(())
}

pub(crate) fn emoji_name(name: &str) -> Result<(), Error> {
    if name.is_empty() {
        return Err(invalid("an emoji's name is not empty"));
    }
    let spelled = name
        .chars()
        .all(|c| matches!(c, 'a'..='z' | '0'..='9' | '_' | '-'));
    if !spelled {
        return Err(invalid("an emoji's name holds only a-z, 0-9, _ and -"));
    }
    Ok(())
}

pub(crate) fn writable(
    ctx: &QueryCtx,
    channel: &ChannelRow,
    principal: &Principal,
) -> Result<(), Error> {
    if channel.archived {
        return Err(wrong_state(format!("{} is archived", channel.id)));
    }
    let seated = MEMBERS.has(ctx, &(channel.id.clone(), principal.clone()));
    if !channel.admits(principal, seated) {
        return Err(unauthorized(format!(
            "{} is not a member of {}: ask the channel owner to add the account as a member",
            handle(ctx, principal),
            channel.id
        )));
    }
    Ok(())
}

pub(crate) fn not_dm(channel: &ChannelRow) -> Result<(), Error> {
    if is_direct(&channel.id) {
        return Err(unauthorized(format!(
            "{} is a dm; neither peer reshapes it: open a regular channel to change its shape",
            channel.id
        )));
    }
    Ok(())
}

pub(crate) fn standing(row: &MsgRow) -> Result<(), Error> {
    if row.deleted {
        return Err(wrong_state("the message is deleted"));
    }
    Ok(())
}

pub(crate) fn no_notice(blocks: &[Block]) -> Result<(), Error> {
    if crate::every_block(blocks).any(|block| matches!(block, Block::Notice(_))) {
        return Err(invalid(
            "a notice is posted whole with Notify, never as a block of another message",
        ));
    }
    Ok(())
}

pub(crate) fn not_a_notice(row: &MsgRow) -> Result<(), Error> {
    if row.notice().is_some() {
        return Err(wrong_state(
            "a notice is never edited: post its next state with Notify under the same group",
        ));
    }
    Ok(())
}

pub(crate) fn notice(ctx: &QueryCtx, notice: &Notice) -> Result<(), Error> {
    if notice.kind.trim().is_empty() || notice.subject.trim().is_empty() {
        return Err(invalid("a notice names its kind and its subject"));
    }
    for &account in &notice.concerns {
        ctx.require_account(account)?;
    }
    Ok(())
}

pub(crate) fn handle(ctx: &QueryCtx, principal: &Principal) -> String {
    match principal {
        Principal::Account(account) => match crate::linked::foreign_of(ctx, *account) {
            Ok(Some((link, theirs))) => {
                format!("acct:{account} (account {theirs} over link {link})")
            }
            Ok(None) | Err(_) => format!("acct:{account}"),
        },
        Principal::Root => "system".to_string(),
        Principal::Foreign(_) => "a user of another network".to_string(),
    }
}
