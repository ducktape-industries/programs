//! The rooms of changes that ended before forge archived a change's room as it merged or closed,
//! archived now: a page of changes a block from where forge's own walk stopped, once, each merged
//! or closed change's room that chat still holds open archived as `discussion::archive` does.
use ::program::{Error, ExecCtx, invalid};

use crate::state::{CHANGES, ENDED_ROOMS, EndedRooms};
use crate::{ChangeState, Op};

pub(crate) fn archive_ended_rooms(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid("limit is how many changes a run reads: at least 1"));
    }
    let after = match ENDED_ROOMS.get(ctx)? {
        Some(EndedRooms::Done) => {
            ctx.set_return_data(abi::encode(&false));
            return Ok(());
        }
        Some(EndedRooms::After(key)) => Some(key),
        None => None,
    };
    let page = CHANGES.batch(ctx, after.as_deref(), limit)?;
    for ((repo, _), change) in &page.rows {
        let ended = matches!(change.state, ChangeState::Merged | ChangeState::Closed);
        if ended {
            crate::discussion::archive_if_open(ctx, repo, change)?;
        }
    }
    ctx.set_return_data(abi::encode(&page.next.is_some()));
    let Some(next) = page.next else {
        ENDED_ROOMS.put(ctx, &EndedRooms::Done);
        return Ok(());
    };
    ENDED_ROOMS.put(ctx, &EndedRooms::After(next));
    ownership::again_next_block(ctx, &Op::ArchiveEndedRooms { limit })
}
