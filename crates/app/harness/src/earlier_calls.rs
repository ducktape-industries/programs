//! The calls earlier builds showed before their input was whole, which no call is any more.
use ::program::{Error, ExecCtx};

use crate::state::LIVE;

/// Every one in the one block, since each is placed again as its input ends, which may be the next.
pub(crate) fn let_go(ctx: &ExecCtx) -> Result<(), Error> {
    for id in crate::sessions::may_have_a_call_open(ctx)? {
        for (index, live) in LIVE.of(ctx, id)? {
            if crate::calls::let_go_shown(ctx, id, &live.call)? {
                LIVE.remove(ctx, &(id, index));
            }
        }
    }
    Ok(())
}
