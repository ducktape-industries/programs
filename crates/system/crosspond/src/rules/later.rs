//! A packet its program answers after its run has ended: the program says so while the packet runs
//! (`Later`), and the packet settles, so the other network hears, with the result it sends then.
use ::program::{Error, ExecCtx, QueryCtx, not_found, wrong_state};
use abi::Refusal;

use super::{link, peer_of, settle_after};
use crate::state::{LATER, Parked, REPLIES, Step};

fn run_by_sender(ctx: &QueryCtx, message: u64) -> Result<Parked, Error> {
    let env = ctx.env();
    let parked = REPLIES.get(ctx, &(env.program.clone(), message))?;
    let running = parked.as_ref().and_then(|parked| match &parked.step {
        Step::RunningFor { port } | Step::RunningAt { port } => env.roles.get(port),
        Step::Issuing { .. } | Step::IssuingFor { .. } => None,
        Step::Running | Step::Called => None,
    });
    let (Some(parked), Some(program)) = (&parked, running) else {
        return Err(not_found(format!(
            "no packet runs as message {message} of crosspond"
        )));
    };
    ctx.sent_by(program)?;
    Ok(parked.clone())
}

pub(crate) fn later(ctx: &ExecCtx, message: u64) -> Result<(), Error> {
    run_by_sender(ctx, message)?;
    LATER.insert(ctx, &message);
    Ok(())
}

pub(crate) fn answer(
    ctx: &ExecCtx,
    message: u64,
    result: Result<Vec<u8>, Refusal>,
) -> Result<(), Error> {
    let Parked { key, packet, .. } = run_by_sender(ctx, message)?;
    if !LATER.has(ctx, &message) {
        return Err(wrong_state(format!(
            "the packet of message {message} settles as its run ends: send Later in that run first"
        )));
    }
    LATER.remove(ctx, &message);
    REPLIES.remove(ctx, &(ctx.env().program.clone(), message));
    let row = link(ctx, key.0)?;
    if row.closed {
        return Ok(());
    }
    settle_after(ctx, &key, peer_of(key.0, &row)?, packet, result)
}
