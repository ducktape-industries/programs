//! How much is left to work out in a task, as whoever opens it or does it says: what was said first, and
//! the most it ever was, stay beside what stands now, so a finished one shows how the first word held. What is done by it, such as
//! which model an agent works with, is whoever asks LinkSizes to decide.
use ::program::{Error, ExecCtx, QueryCtx};
use abi::open::Open;

use crate::rules::{stamp, stored};
use crate::state::SIZES;
use crate::{PageRequest, PageResponse, Size, Sizing, Stamp, TaskId};

pub(crate) fn opened(ctx: &ExecCtx, id: TaskId, size: Size, at: Stamp) {
    let said = Sizing {
        first: size,
        most: size,
        now: size,
        at,
    };
    SIZES.put(ctx, &id, &said);
}

pub(crate) fn set_size(ctx: &ExecCtx, id: TaskId, size: Size) -> Result<(), Error> {
    let task = stored(ctx, id)?;
    let at = stamp(ctx)?;
    match SIZES.get(ctx, &id)? {
        Some(said) if said.now == size => return Ok(()),
        Some(said) => {
            let most = said.most.max(size);
            let now = size;
            SIZES.put(
                ctx,
                &id,
                &Sizing {
                    most,
                    now,
                    at,
                    ..said
                },
            );
        }
        None => opened(ctx, id, size, at),
    }
    crate::heard::announce_progress(ctx, &task)
}

pub(crate) fn size(ctx: &QueryCtx, id: TaskId) -> Result<Option<Size>, Error> {
    Ok(SIZES.get(ctx, &id)?.map(|said| said.now))
}

pub(crate) fn sizes(
    ctx: &QueryCtx,
    tasks: &[TaskId],
    page: &PageRequest,
) -> Result<PageResponse<(TaskId, Open<Sizing>)>, Error> {
    let asked = page
        .listing(ctx, PageRequest::scope_of(&("sizes", tasks)))?
        .slice(tasks)?;
    let mut told = Vec::new();
    for id in asked.items {
        told.extend(SIZES.get(ctx, &id)?.map(|said| (id, Open::from(said))));
    }
    Ok(PageResponse {
        height: asked.height,
        items: told,
        next: asked.next,
    })
}
