//! The network's custom emoji: each `:name:` names a picture blob the network holds. Anyone adds
//! one, and the row is its adder's so only they remove it. A reaction names one as `:name:`.
use ::program::{BlobId, Error, ExecCtx, QueryCtx, already_exists, invalid, not_found};

use crate::rules;
use crate::state::{EMOJIS, REACTIONS};
use crate::{Emoji, Op, PageRequest, PageResponse, Principal};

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
    Ok(())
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
        "{emoji:?} is no emoji: a reaction is one fully-qualified Unicode emoji, like 👍, or a custom emoji the network holds (Emojis lists them), written :name:"
    )))
}

pub(crate) fn taken(
    ctx: &QueryCtx,
    sender: &Principal,
    channel_id: &str,
    seq: u64,
    emoji: String,
) -> Result<String, Error> {
    let held = (channel_id.to_owned(), seq, emoji, sender.clone());
    if REACTIONS.has(ctx, &held) {
        return Ok(held.2);
    }
    reaction(ctx, &held.2)
}

pub(crate) fn fold_reactions(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid(
            "limit is how many reactions a run reads: at least 1",
        ));
    }
    let page = REACTIONS.batch(ctx, after.as_deref(), limit)?;
    let mut told = Vec::new();
    for ((channel_id, seq, emoji, reactor), ()) in page.rows {
        let linked = crate::linked::peer(ctx, &channel_id)?.is_some();
        let bare_held_name = EMOJIS.has(ctx, &emoji);
        let folds = bare_held_name && !linked;
        if folds {
            let named = format!(":{emoji}:");
            told.extend(crate::ops::refold(
                ctx,
                &reactor,
                &channel_id,
                seq,
                &emoji,
                &named,
            )?);
        }
    }
    crate::attributed::reacted(ctx, told);
    ctx.set_return_data(abi::encode(&page.next));
    let Some(next) = page.next else {
        return Ok(());
    };
    let again = Op::FoldReactions {
        after: Some(next),
        limit,
    };
    ownership::again_next_block(ctx, &again)
}
