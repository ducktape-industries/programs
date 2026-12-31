//! What a message links outside the network: an address of the web that stands as itself in it, or the link of
//! the thing one is here. The message keeps it as it was typed, and whoever keeps those things is told as the
//! message is written, edited and deleted, in a conversation that everyone reads.
use ::program::{Error, ExecCtx, QueryCtx};

use crate::message::bare_links;
use crate::names::Names;
use crate::state::seq_key;
use crate::{Address, Block, MsgRow, Readers, opened};

pub(crate) fn rewrite(ctx: &ExecCtx, before: Option<&[Block]>, row: &MsgRow) -> Result<(), Error> {
    if before == Some(row.blocks.as_slice()) {
        return Ok(());
    }
    let now = links(ctx, &row.blocks)?;
    let links_the_same = now == links(ctx, before.unwrap_or_default())?;
    if links_the_same {
        return Ok(());
    }
    if !is_told(ctx, &row.root_key)? {
        return Ok(());
    }
    let (Some(by), Some(mut at)) = (row.author.account(), Address::of_root_key(&row.root_key))
    else {
        return Ok(());
    };
    Names::current(ctx).address(&mut at)?;
    outside_trait::tell(ctx, at.threaded(Some(row.seq)), by, now);
    Ok(())
}

/// Those of the first paragraphs down, none behind other words and none in code.
fn links(ctx: &QueryCtx, blocks: &[Block]) -> Result<Vec<String>, Error> {
    let said = bare_links(blocks, &|said, link| said == link);
    outside_trait::outside(ctx, said.into_iter().map(str::to_owned).collect())
}

/// Whether somebody is told what the messages of a conversation link.
pub(crate) fn is_told(ctx: &QueryCtx, root_key: &str) -> Result<bool, Error> {
    if !outside_trait::is_kept(ctx) {
        return Ok(false);
    }
    let access = opened::access(ctx, &seq_key(root_key))?;
    Ok(access.is_some_and(|access| access.readers == Readers::Anyone))
}
