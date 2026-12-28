//! The network's custom emoji: each `:name:` names a picture blob, held on a line of the emoji's own
//! while it stands. Anyone adds one, and the row is its adder's so only they remove it. A reaction
//! names one as `:name:`.
use ::program::{
    BlobId, Error, ExecCtx, QueryCtx, already_exists, code, invalid, not_found, wrong_state,
};

use crate::rules;
use crate::state::{EMOJIS, HANDING, REACTIONS};
use crate::{Emoji, PageRequest, PageResponse, Principal};

pub(crate) fn add(
    ctx: &ExecCtx,
    sender: &Principal,
    name: String,
    image: BlobId,
) -> Result<(), Error> {
    rules::emoji_name(&name)?;
    if let Some(program) = HANDING.all(ctx)?.into_iter().next() {
        return Err(wrong_state(format!(
            "{program} is still handing its history over, its custom emoji with it: add :{name}: once it has"
        )));
    }
    if EMOJIS.has(ctx, &name) {
        return Err(already_exists(format!(
            ":{name}: is already an emoji: choose another name, or whoever added it removes it first (Emojis says who)"
        )));
    }
    ctx.blob_hold_on(image, line(&name))?;
    let emoji = Emoji {
        name: name.clone(),
        image,
        added_by: sender.clone(),
        added_at: ctx.env().time,
    };
    EMOJIS.put(ctx, &name, &emoji);
    Ok(())
}

pub(crate) fn remove(ctx: &ExecCtx, name: String) -> Result<(), Error> {
    let Some(emoji) = EMOJIS.get(ctx, &name)? else {
        return Err(not_found(format!("no emoji is :{name}:")));
    };
    EMOJIS.put(ctx, &name, &emoji);
    EMOJIS.remove(ctx, &name);
    ctx.blob_release_lines(line(&name));
    Ok(())
}

fn line(name: &str) -> Vec<u8> {
    format!("e{name}/").into_bytes()
}

pub(crate) fn hold_unless_gone(ctx: &ExecCtx, name: &str, image: BlobId) -> Result<(), Error> {
    match ctx.blob_hold_on(image, line(name)) {
        Err(refusal) if refusal.code == code::NOT_FOUND => Ok(()),
        held => held,
    }
}

pub(crate) fn hold_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let batch = EMOJIS.batch(ctx, after.as_deref(), limit)?;
    for (name, emoji) in batch.rows {
        hold_unless_gone(ctx, &name, emoji.image)?;
    }
    Ok(batch.next)
}

pub(crate) fn page(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Emoji>, Error> {
    Ok(EMOJIS.range(ctx, page)?.map(|(_, emoji)| emoji))
}

pub(crate) fn reaction(ctx: &QueryCtx, emoji: &str) -> Result<String, Error> {
    if crate::emoji::fully_qualified(emoji) {
        return Ok(emoji.to_owned());
    }
    let name = emoji
        .strip_prefix(':')
        .and_then(|inner| inner.strip_suffix(':'))
        .unwrap_or(emoji);
    if EMOJIS.has(ctx, &name.to_owned()) {
        return Ok(format!(":{name}:"));
    }
    Err(invalid(format!(
        "{emoji:?} is no emoji: a reaction is one fully-qualified Unicode emoji, like 👍, or a custom emoji the network holds (Emojis lists them), written :name:. One you have just added stands once AddEmoji has answered: react again then"
    )))
}

pub(crate) fn taken(
    ctx: &QueryCtx,
    sender: &Principal,
    root_key: &str,
    seq: u64,
    emoji: String,
) -> Result<String, Error> {
    let held = (crate::state::seq_key(root_key), seq, emoji, sender.clone());
    if REACTIONS.has(ctx, &held) {
        return Ok(held.2);
    }
    reaction(ctx, &held.2)
}
