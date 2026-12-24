//! What became of a secret reaches its asks and offers: the first page in the run it happens in,
//! each next one as secrets' own run a block later, however many there are.
use ::program::{Error, ExecCtx, QueryCtx, Reply};

use crate::Op;
use crate::asks::{Told, forget_page, told_page};
use crate::state::{BEHIND, Behind, Name};

pub(crate) const PAGE: u64 = 50;

pub(crate) fn value_moved(ctx: &ExecCtx, name: &Name, lost: bool) -> Result<(), Error> {
    let unfinished = matches!(
        BEHIND.get(ctx, name)?,
        Some(Behind::Value { lost: true, .. })
    );
    let lost = lost | unfinished;
    let through = None;
    next_page(ctx, name, Behind::Value { lost, through })
}

pub(crate) fn removed(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    next_page(ctx, name, Behind::Removed)
}

pub(crate) fn follow(ctx: &ExecCtx, name: &Name) -> Result<(), Error> {
    match BEHIND.get(ctx, name)? {
        Some(behind) => next_page(ctx, name, behind),
        None => Ok(()),
    }
}

pub(crate) fn is_removed(ctx: &QueryCtx, name: &Name) -> Result<bool, Error> {
    Ok(BEHIND.get(ctx, name)? == Some(Behind::Removed))
}

pub(crate) fn outlived(ctx: &QueryCtx, name: &Name, ask: u64) -> Result<bool, Error> {
    Ok(match BEHIND.get(ctx, name)? {
        Some(Behind::Value { lost, through }) => lost & through.is_none_or(|told| ask > told),
        Some(Behind::Removed) => true,
        None => false,
    })
}

fn next_page(ctx: &ExecCtx, name: &Name, behind: Behind) -> Result<(), Error> {
    let left = match behind {
        Behind::Removed => forget_page(ctx, name)?.then_some(Behind::Removed),
        Behind::Value { lost, through } => match told_page(ctx, name, lost, through)? {
            Told::Through(ask) => Some(Behind::Value {
                lost,
                through: Some(ask),
            }),
            Told::All => None,
        },
    };
    match left {
        Some(left) => {
            BEHIND.put(ctx, name, &left);
            book(ctx, name);
        }
        None => BEHIND.remove(ctx, name),
    }
    Ok(())
}

fn book(ctx: &ExecCtx, name: &Name) {
    let env = ctx.env();
    let Some(scheduler) = env.roles.get(abi::role::SCHEDULER).cloned() else {
        return;
    };
    let (owner, name) = name.clone();
    let next = scheduler_contract::Op::Schedule {
        height: env.height + 1,
        target: env.program.clone(),
        payload: abi::encode(&Op::Follow { owner, name }),
    };
    ctx.emit(scheduler, &next, Reply::None);
}
