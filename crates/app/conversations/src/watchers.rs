//! The programs that asked conversations to tell them its events, one table per feed (holds that
//! end, every post), each kept under the program's stored name and told at its current one.
use store::Map;

use ::program::{Error, ExecCtx, ProgramId, Reply};

type Watchers = Map<ProgramId, Vec<u8>>;

pub(crate) fn watch(ctx: &ExecCtx, watchers: &Watchers, deliver: Vec<u8>) -> Result<(), Error> {
    let program = crate::names::stored(ctx, &ctx.env().sending_program()?)?;
    match deliver.is_empty() {
        true => watchers.remove(ctx, &program),
        false => watchers.put(ctx, &program, &deliver),
    }
    Ok(())
}

pub(crate) fn tell(
    ctx: &ExecCtx,
    watchers: &Watchers,
    event: impl FnOnce() -> Result<Vec<u8>, Error>,
) -> Result<(), Error> {
    let watching: Vec<(ProgramId, Vec<u8>)> = watchers.all(ctx)?.into_iter().collect();
    if watching.is_empty() {
        return Ok(());
    }
    let encoded = event()?;
    for (program, deliver) in watching {
        let mut payload = deliver;
        payload.extend_from_slice(&encoded);
        ctx.emit_raw(
            crate::names::current(ctx, &program)?,
            payload,
            Reply::Wanted,
        );
    }
    Ok(())
}
