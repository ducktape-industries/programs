//! The links that wait on their other end, each looked at again as an epoch opens: a letter was
//! written over one, or could not be, and only the other end can say more. Looking moves the link's
//! row, which wakes the relays that follow it. A link leaves once an epoch opens over no reason its
//! letters are not written, or with no relay named to write to, so one at rest costs nothing, and one
//! whose other end is gone one look an epoch. The looks book themselves, a page a block, while a link
//! waits.
use ::program::{Error, ExecCtx, QueryCtx};

use super::given::book_at;
use super::link;
use crate::placed::{epoch_length, epoch_passed};
use crate::state::{AGAIN, GENESIS, HALOS, Look, NEXT_LOOK, RELAYS, UNWRITTEN};
use crate::{LinkId, MAX_PAGE, Op};

pub(super) fn wait(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    let height = ctx.env().height;
    let waits = match AGAIN.get(ctx, &id)? {
        Some(at) => !an_epoch_passed(ctx, id, at)?,
        None => false,
    };
    if !waits {
        AGAIN.put(ctx, &id, &height);
    }
    let booked = NEXT_LOOK.get(ctx)?.is_some_and(|look| look.at >= height);
    match booked {
        true => Ok(()),
        false => look_as_an_epoch_opens(ctx, id),
    }
}

pub(crate) fn look(ctx: &ExecCtx) -> Result<(), Error> {
    let height = ctx.env().height;
    let Some(look) = NEXT_LOOK.get(ctx)?.filter(|look| look.at <= height) else {
        return Ok(());
    };
    let mut scan = AGAIN.prefix_of(&());
    if let Some(after) = look.after {
        scan = scan.after(AGAIN.key(&after));
    }
    let page = u64::from(MAX_PAGE);
    let waiting = AGAIN.scan(ctx, scan.limit(page))?;
    for (id, at) in &waiting {
        if !an_epoch_passed(ctx, *id, *at)? {
            continue;
        }
        match is_unwritten(ctx, *id)? {
            true => AGAIN.put(ctx, id, &height),
            false => AGAIN.remove(ctx, id),
        }
    }
    let more = waiting.len() as u64 == page;
    if let Some((after, _)) = waiting.last().filter(|_| more) {
        let after = Some(*after);
        return book(
            ctx,
            Look {
                at: height + 1,
                after,
            },
        );
    }
    match AGAIN.scan(ctx, AGAIN.prefix_of(&()).limit(1))?.first() {
        Some((id, _)) => look_as_an_epoch_opens(ctx, *id),
        None => {
            NEXT_LOOK.remove(ctx);
            Ok(())
        }
    }
}

fn is_unwritten(ctx: &QueryCtx, id: LinkId) -> Result<bool, Error> {
    if RELAYS.get(ctx, &id)?.unwrap_or_default().is_empty() {
        return Ok(false);
    }
    let speaking = HALOS.get(ctx)?.unwrap_or_default();
    let mut keys = speaking.into_iter().map(|halo| (id, halo.key));
    Ok(keys.any(|key| UNWRITTEN.has(ctx, &key)))
}

fn an_epoch_passed(ctx: &QueryCtx, id: LinkId, at: u64) -> Result<bool, Error> {
    let theirs = link(ctx, id)?.epoch_length;
    Ok(epoch_passed(
        GENESIS.get(ctx)?,
        theirs,
        at,
        ctx.env().height,
    ))
}

fn look_as_an_epoch_opens(ctx: &ExecCtx, id: LinkId) -> Result<(), Error> {
    let length = epoch_length(GENESIS.get(ctx)?, link(ctx, id)?.epoch_length);
    let at = (ctx.env().height / length + 1) * length;
    book(ctx, Look { at, after: None })
}

fn book(ctx: &ExecCtx, look: Look) -> Result<(), Error> {
    NEXT_LOOK.put(ctx, &look);
    book_at(ctx, look.at, &Op::CarryOn)
}
