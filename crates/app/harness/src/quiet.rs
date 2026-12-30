//! An agent's quiet conversations closed for the account that asks (`CloseQuiet`): each one opened
//! bound to a place, idle and unmoved since a block, closed as `Close` would: a block reads a page
//! and closes at most one, so it carries one conversation's teardown. One kept for a talk with the
//! agent alone stays: that talk goes on however long it rested, and closing it would leave an agent
//! that knows nothing of what its person still reads there.
use ::program::{Cause, Ctx, EntryId, Error, ExecCtx, QueryCtx, invalid, wrong_state};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::AccountNumber;
use scheduler_role::Schedule as _;
use store::Map;

use crate::state::OPEN_BY_AGENT;
use crate::{Place, ThreadRow};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Quieting {
    pub by: AccountNumber,
    pub after: Option<Vec<u8>>,
    pub booked_at: u64,
    pub entry: Option<EntryId>,
}

pub(crate) const QUIETING: Map<AccountNumber, Quieting> = Map::new("quieting/");

pub(crate) async fn close_quiet(
    ctx: &Ctx,
    agent: AccountNumber,
    before: u64,
    limit: u64,
) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid(
            "closing quiet conversations needs a nonzero page limit",
        ));
    }
    let booked = QUIETING.get(ctx, &agent)?;
    let quieting = match booked.filter(|quieting| its_booked_run(ctx, quieting)) {
        Some(going_on) => going_on,
        None => started(ctx, agent)?,
    };
    let Some(after) = close_page(ctx, agent, before, limit, &quieting).await? else {
        QUIETING.remove(ctx, &agent);
        return Ok(());
    };
    let env = ctx.env();
    let again = crate::Op::CloseQuiet {
        agent,
        before,
        limit,
    };
    let entry = ctx.schedule(env.height + 1, &env.program, &again).await?;
    let going_on = Quieting {
        by: quieting.by,
        after: Some(after),
        booked_at: env.height + 1,
        entry: Some(entry),
    };
    QUIETING.put(ctx, &agent, &going_on);
    Ok(())
}

fn its_booked_run(ctx: &QueryCtx, quieting: &Quieting) -> bool {
    matches!(ctx.env().cause, Cause::Scheduled { entry } if Some(entry) == quieting.entry)
}

fn started(ctx: &ExecCtx, agent: AccountNumber) -> Result<Quieting, Error> {
    let by = ctx.sender_account()?;
    let height = ctx.env().height;
    let booked_run_still_to_come = QUIETING
        .get(ctx, &agent)?
        .is_some_and(|running| height <= running.booked_at);
    if booked_run_still_to_come {
        return Err(wrong_state(format!(
            "a close of agent {agent}'s quiet conversations is under way: it ends once it has read them all"
        )));
    }
    Ok(Quieting {
        by,
        after: None,
        booked_at: height,
        entry: None,
    })
}

async fn close_page(
    ctx: &Ctx,
    agent: AccountNumber,
    before: u64,
    limit: u64,
    quieting: &Quieting,
) -> Result<Option<Vec<u8>>, Error> {
    let range = OPEN_BY_AGENT.pairs().prefix_of(&agent);
    let range = match &quieting.after {
        Some(after) => range.after(after),
        None => range,
    };
    let keys = OPEN_BY_AGENT.pairs().scan(ctx, range.limit(limit))?;
    let read_them_all = (keys.len() as u64) < limit;
    let mut last = None;
    for key in keys {
        let read_up_to = OPEN_BY_AGENT.pairs().key(&key);
        let row = crate::agents::thread(ctx, u64::MAX - key.1)?;
        let closes_here = quiet(ctx, &row, before)?
            && !kept_for_a_talk(ctx, &row)?
            && crate::gate::may_close(ctx, quieting.by, &row)?;
        if closes_here {
            crate::agents::shut(ctx, row.id).await?;
            return Ok(Some(read_up_to));
        }
        last = Some(read_up_to);
    }
    Ok(match read_them_all {
        true => None,
        false => last,
    })
}

fn kept_for_a_talk(ctx: &QueryCtx, row: &ThreadRow) -> Result<bool, Error> {
    match crate::conversations::binding(ctx, row)? {
        Some(Place::Resource {
            resource,
            root: None,
        }) => crate::conversations::is_a_talk_with(ctx, row.agent, &resource),
        _ => Ok(false),
    }
}

fn quiet(ctx: &QueryCtx, row: &ThreadRow, before: u64) -> Result<bool, Error> {
    let opened_bound = crate::channels::opened_bound(&row.place, &row.title).is_some();
    let kept_by_harness = !crate::external::is_external(ctx, row.id);
    let idle = row.open_calls == 0 && crate::resting::rests(ctx, row)?;
    let unmoved_since_before = row.last_height.max(row.opened) < before;
    Ok(!row.closed && opened_bound && kept_by_harness && idle && unmoved_since_before)
}
