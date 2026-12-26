//! Each part an open thread sealed before harness held sealed parts on lines is put again on its
//! thread's `sealed/<n>` line, and a closed idle thread's sealed parts are set leaving: an upgrade
//! walks one thread a run until none is left.
use ::program::{Error, ExecCtx, Range};

use crate::state::{SEALED, THREADS};
use crate::turns::{held_on, let_go, sealed_line, sealed_parts};
use crate::{Asking, ThreadRow};

pub(crate) fn hold_page(ctx: &ExecCtx, from: u64) -> Result<Option<u64>, Error> {
    let mut first = Range::prefix(SEALED.prefix());
    first.start = SEALED.key(&(from, 0u64));
    let Some(((thread, _), _)) = SEALED.scan(ctx, first.limit(1))?.into_iter().next() else {
        return Ok(None);
    };
    match THREADS.get(ctx, &thread)? {
        Some(mut row) if row.closed => {
            if row.asking == Asking::Idle {
                let_go(ctx, &mut row)?;
                THREADS.put(ctx, &thread, &row);
            }
        }
        Some(row) => hold(ctx, &row)?,
        None => {}
    }
    Ok(thread.checked_add(1))
}

fn hold(ctx: &ExecCtx, thread: &ThreadRow) -> Result<(), Error> {
    for (n, sealed) in sealed_parts(ctx, thread)? {
        if ctx.blob_stat(sealed.part).is_none() {
            continue;
        }
        ctx.blob_hold_on(sealed.part, held_on(thread.id, &sealed_line(n)))?;
    }
    Ok(())
}
