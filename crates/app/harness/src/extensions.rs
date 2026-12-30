//! The programs harness tells as a conversation's frames settle (`SetExtensions`): as it compacts
//! and as it closes, each is sent `Settled` under its deliver prefix the block after, through the
//! scheduler, so nothing an extension does runs in, waits on or refuses a harness frame.
use ::program::{Error, ExecCtx, QueryCtx, Reply as Wanted};
use scheduler_role::When;

use crate::state::EXTENSIONS;
use crate::{Body, Extension, Frame, Settled, ThreadRow};

pub(crate) fn extensions(ctx: &QueryCtx) -> Result<Vec<Extension>, Error> {
    Ok(EXTENSIONS.get(ctx)?.unwrap_or_default())
}

fn may_name(ctx: &ExecCtx) -> Result<(), Error> {
    crate::network_context::by_the_vote_or_the_names_holder(
        ctx,
        "names the programs told as a conversation's frames settle",
    )
}

pub(crate) fn set(ctx: &ExecCtx, extensions: Vec<Extension>) -> Result<(), Error> {
    may_name(ctx)?;
    EXTENSIONS.put(ctx, &extensions);
    Ok(())
}

pub(crate) fn change(ctx: &ExecCtx, add: Vec<Extension>, remove: Vec<String>) -> Result<(), Error> {
    may_name(ctx)?;
    let mut told = extensions(ctx)?;
    told.retain(|extension| !remove.contains(&extension.program));
    for added in add {
        let there = told
            .iter_mut()
            .find(|extension| extension.program == added.program);
        match there {
            Some(there) => *there = added,
            None => told.push(added),
        }
    }
    EXTENSIONS.put(ctx, &told);
    Ok(())
}

pub(crate) fn recorded(ctx: &ExecCtx, thread: &ThreadRow, frame: &Frame) -> Result<(), Error> {
    let settles = thread.closed || matches!(frame.body, Body::Compaction { .. });
    match settles {
        true => settled(ctx, thread.id),
        false => Ok(()),
    }
}

pub(crate) fn settled(ctx: &ExecCtx, thread: u64) -> Result<(), Error> {
    let extensions = extensions(ctx)?;
    if extensions.is_empty() {
        return Ok(());
    }
    let scheduler = ctx.env().role(abi::role::SCHEDULER)?.clone();
    let settled = abi::encode(&Settled { thread });
    let height = ctx.env().height + 1;
    for extension in extensions {
        let schedule = scheduler_role::Op::Book {
            when: When::Height(height),
            target: extension.program,
            payload: [extension.deliver, settled.clone()].concat(),
            told: None,
        };
        ctx.emit(scheduler.clone(), &schedule, Wanted::None);
    }
    Ok(())
}
