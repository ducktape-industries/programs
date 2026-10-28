//! The network's custom emoji: each `:name:` names a picture blob. Anyone adds one, the row is its
//! adder's so only they remove it, and chat holds the picture on the row's line while it stands.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, already_exists, not_found};

use crate::rules;
use crate::state::EMOJIS;
use crate::{Emoji, PageRequest, PageResponse, Principal};

pub(crate) fn add(
    ctx: &ExecCtx,
    sender: &Principal,
    name: String,
    image: BlobId,
) -> Result<(), Error> {
    rules::emoji_name(&name)?;
    if EMOJIS.has(ctx, &name) {
        return Err(already_exists(format!(":{name}: is already an emoji")));
    }
    ctx.blob_hold_on(image, EMOJIS.key(&name))?;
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
    ctx.blob_release_lines(EMOJIS.key(&name));
    Ok(())
}

pub(crate) fn page(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Emoji>, Error> {
    Ok(EMOJIS.range(ctx, page)?.map(|(_, emoji)| emoji))
}
