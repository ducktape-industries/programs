//! The programs that asked conversations to tell them its events, one table per feed (holds that
//! end, every post), each told as its deliver followed by the event, and kept over program renames.
use programs_contract::renames::ReadRenames as _;
use programs_contract::renames::Renames;
use store::Map;

use ::program::{Error, ExecCtx, ProgramId, Reply};

use crate::state::{PLACE_WATCHERS, POST_WATCHERS};

type Watchers = Map<ProgramId, Vec<u8>>;

const EVERY_FEED: [&Watchers; 2] = [&PLACE_WATCHERS, &POST_WATCHERS];

pub(crate) fn watch(ctx: &ExecCtx, watchers: &Watchers, deliver: Vec<u8>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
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
        ctx.emit_raw(program, payload, Reply::Wanted);
    }
    Ok(())
}

pub(crate) fn migrate(
    ctx: &ExecCtx,
    height: u64,
    first: Option<ProgramId>,
    last: Option<ProgramId>,
) -> Result<(), Error> {
    let renamed = ctx.renames(height)?;
    for watchers in EVERY_FEED {
        follow(ctx, watchers, &renamed, first.clone(), last.clone())?;
    }
    Ok(())
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let only = Some(from.to_owned());
    let renamed = Renames::of(from, to);
    for watchers in EVERY_FEED {
        follow(ctx, watchers, &renamed, only.clone(), only.clone())?;
    }
    Ok(())
}

fn follow(
    ctx: &ExecCtx,
    watchers: &Watchers,
    renamed: &Renames,
    first: Option<ProgramId>,
    last: Option<ProgramId>,
) -> Result<(), Error> {
    let mut range = watchers.prefix_of(&());
    if let Some(first) = first {
        range.start = watchers.key(&first);
    }
    if let Some(last) = last {
        range.end = Some([watchers.key(&last), vec![0]].concat());
    }
    for (program, deliver) in watchers.scan(ctx, range)? {
        let Some(to) = renamed.moved(&program) else {
            continue;
        };
        watchers.remove(ctx, &program);
        if !watchers.has(ctx, to) {
            watchers.put(ctx, to, &deliver);
        }
    }
    Ok(())
}
