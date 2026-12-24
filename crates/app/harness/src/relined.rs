//! `HoldSealed`: each part an open thread sealed before harness held sealed parts on lines is put
//! again on its thread's `sealed/<n>` line, and a closed idle thread lets go of its sealed rows; one
//! thread a block from harness's own scheduled run, resuming at `relined/next` until none is left.
use ::program::{Cause, Ctx, Error, ExecCtx, Range, wrong_state};
use scheduler_contract::Schedule as _;

use crate::state::{RELINED, SEALED, THREADS};
use crate::turns::{held_on, let_go, sealed_parts};
use crate::{Asking, Op, ThreadRow};

pub(crate) async fn hold_sealed(ctx: &Ctx) -> Result<(), Error> {
    let env = ctx.env();
    let height = env.height;
    let own = matches!(env.cause, Cause::Scheduled { .. })
        && env
            .sending_program()
            .is_ok_and(|program| program == env.program);
    let from = match (own, RELINED.get(ctx)?) {
        (false, Some(_)) => {
            return Err(wrong_state(
                "a pass holding sealed parts on lines is running: it ends by itself",
            ));
        }
        (true, None) => return Ok(()),
        (_, from) => from.unwrap_or(0),
    };
    let Some(next) = hold_page(ctx, from)? else {
        ctx.delete(RELINED.key());
        return Ok(());
    };
    RELINED.put(ctx, &next);
    ctx.schedule(height.saturating_add(1), &env.program, &Op::HoldSealed)
        .await?;
    Ok(())
}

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
        let line = [b"sealed/".as_slice(), &n.to_be_bytes()].concat();
        ctx.blob_hold_on(sealed.part, held_on(thread.id, &line))?;
    }
    Ok(())
}
