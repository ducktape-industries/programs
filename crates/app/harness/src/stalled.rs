//! A conversation stalls when its turn ends on an open place its agent owns, nothing will wake it
//! again and nothing it posted since it last heard a message handed the turn on: harness reports
//! that ending to the agent's manager, once for the input it last answered.
use ::conversations::{Posting, Resource};
use ::program::{Ctx, Error, ExecCtx, QueryCtx, unexpected_reply};
use identity_contract::AccountNumber;
use store::{Map, Set};

use crate::agents::thread;
use crate::conversations::binding;
use crate::{Place, ThreadRow};

pub(crate) const HANDED_ON: Set<u64> = Set::new("handed-on/");
pub(crate) const STALL_TOLD: Map<u64, u64> = Map::new("stall-told/");

pub(crate) fn posted(ctx: &ExecCtx, thread: u64, names_an_account: bool) {
    match names_an_account {
        true => HANDED_ON.insert(ctx, &thread),
        false => HANDED_ON.remove(ctx, &thread),
    }
}

pub(crate) fn heard(ctx: &ExecCtx, thread: u64) {
    HANDED_ON.remove(ctx, &thread);
}

pub(crate) fn let_go(ctx: &ExecCtx, thread: u64) {
    HANDED_ON.remove(ctx, &thread);
    STALL_TOLD.remove(ctx, &thread);
}

pub(crate) async fn judge(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let row = thread(ctx, id)?;
    if !stalled(ctx, &row)? {
        return Ok(());
    }
    STALL_TOLD.put(ctx, &id, &row.last_input);
    let line = format!(
        "thread {} ({}, agent {}): its turn ended on a place its agent owns that is still open, with nothing to wake it again (no call, wait, stream, booking or retry) and nothing posted since its last input that hands the turn on",
        row.id, row.title, row.agent
    );
    let queued = crate::resume::queue_report(ctx, row.manager, row.id, line)?;
    if queued {
        crate::resume::book_report(ctx, row.manager).await;
    }
    Ok(())
}

fn stalled(ctx: &QueryCtx, row: &ThreadRow) -> Result<bool, Error> {
    let told_for_this_input = STALL_TOLD.get(ctx, &row.id)? == Some(row.last_input);
    let run_elsewhere = crate::external::is_external(ctx, row.id);
    let not_judged_here = row.closed || told_for_this_input || run_elsewhere;
    if not_judged_here {
        return Ok(false);
    }
    let Some(place) = binding(ctx, row)? else {
        return Ok(false);
    };
    let failed = crate::failures::unresolved(ctx, row)?;
    let will_wake = !crate::wakes::wakes(ctx, row.id)?.is_empty();
    let handed_on = HANDED_ON.has(ctx, &row.id);
    let asked_again = row.due();
    let something_moves_it = failed || will_wake || handed_on || asked_again;
    if something_moves_it {
        return Ok(false);
    }
    owns_open(ctx, row.agent, &resource_of(&place))
}

fn resource_of(place: &Place) -> Resource {
    match place {
        Place::Channel { channel } | Place::Thread { channel, .. } => chat::room(channel),
        Place::Resource { resource, .. } => resource.clone(),
        Place::Part { at, .. } => at.resource.clone(),
    }
}

fn owns_open(ctx: &QueryCtx, agent: AccountNumber, resource: &Resource) -> Result<bool, Error> {
    let asked = ::conversations::Query::Hearing {
        resource: resource.clone(),
    };
    let hearing = match ctx.query(::conversations::PROGRAM, &asked)? {
        ::conversations::Reply::Hearing(hearing) => hearing,
        other => {
            return Err(unexpected_reply(
                ::conversations::PROGRAM,
                "Hearing",
                &other,
            ));
        }
    };
    let owned = hearing.is_some_and(|hearing| hearing.owner == Some(agent));
    if !owned {
        return Ok(false);
    }
    let asked = ::conversations::Query::Access {
        resource: resource.clone(),
    };
    let access = match ctx.query(::conversations::PROGRAM, &asked)? {
        ::conversations::Reply::Access(access) => access,
        other => {
            return Err(unexpected_reply(::conversations::PROGRAM, "Access", &other));
        }
    };
    Ok(access.is_some_and(|access| !matches!(access.posting, Posting::Closed)))
}
