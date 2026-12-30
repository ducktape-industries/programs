//! A link closed: what waited on the network at its other end fails here with that reason, and the
//! packs that network asked go, a page of each a block.
use ::program::{Error, ExecCtx, wrong_state};
use crosspond_trait::LinkId;
use forge_sync_protocol::PAGE;
use scheduler_role::again_next_block;

use super::{link_is_open, mirror, pack};
use crate::Op;
use crate::state::{LIVE, WAITING};

pub(crate) fn closed(ctx: &ExecCtx, link: LinkId) -> Result<(), Error> {
    if link_is_open(ctx, link)? {
        return Err(wrong_state(format!(
            "link {link} is open: only what waits on a closed link is ended"
        )));
    }
    let page = u64::from(PAGE);
    let waiting = WAITING.scan(ctx, WAITING.prefix_of(&link).limit(page))?;
    let live = LIVE.scan(ctx, LIVE.prefix_of(&link).limit(page))?;
    let more = waiting.len().max(live.len()) as u64 == page;
    for (key, local) in waiting {
        WAITING.remove(ctx, &key);
        mirror::unanswered(ctx, &local, link)?;
    }
    for (_, n) in live {
        pack::unasked(ctx, n)?;
    }
    match more {
        true => again_next_block(ctx, &Op::Closed { link }),
        false => Ok(()),
    }
}
