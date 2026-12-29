//! What people do with a promise: anyone proposes one, a member of the network's owners group agrees
//! for everybody or ends it, and one agreed to in place of another ends that one and goes on with the
//! work it had open.
use ::program::{Error, ExecCtx, Range, unauthorized, wrong_state};
use ownership_contract::Party;

use crate::state::{
    CASES, ENDED, JOINED, PROMISES, Path, STANDING, WAITING, promise, proposed as next_number,
};
use crate::{
    Case, Ended, Measure, Op, Over, Pattern, Promise, PromiseId, Stamp, Stands, Tally, TaskId,
    Terms, Which, counting, hearing, telling, work,
};

const SWEPT_AT_ONCE: u64 = 20;

fn stamp(ctx: &ExecCtx) -> Result<Stamp, Error> {
    let env = ctx.env();
    Ok(Stamp {
        by: ctx.sender_account()?,
        height: env.height,
        time: env.time,
    })
}

fn for_the_network(ctx: &ExecCtx, what: &str) -> Result<(), Error> {
    let Some(group) = ownership_contract::network_owners(ctx)? else {
        return Err(wrong_state(
            "no owners group is named: ownership's NameOwners names the network's, whose members agree to what it keeps",
        ));
    };
    let sender = ctx.sender_account()?;
    match ownership_contract::acts_for(ctx, &Party::Group(group), sender)? {
        true => Ok(()),
        false => Err(unauthorized(format!(
            "{what} is for a member of owners group {group}. {}",
            ownership_contract::signer::asked_of_a_member(ctx, group, "this op")?
        ))),
    }
}

pub(crate) fn propose(ctx: &ExecCtx, terms: Terms, over: Option<PromiseId>) -> Result<(), Error> {
    let proposed = stamp(ctx)?;
    let terms = terms.checked()?;
    work::may_act(ctx, &terms.takers)?;
    if let Measure::Reported { by, .. } = terms.measure {
        work::may_act(ctx, &[by])?;
    }
    if let Some(over) = over {
        let is_over = promise(ctx, over)?.stands() == Stands::Ended;
        if is_over {
            return Err(wrong_state(format!(
                "promise {over} is kept no more: propose this one on its own"
            )));
        }
    }
    let id = next_number(ctx)?;
    let promise = Promise {
        id,
        terms,
        over,
        proposed,
        agreed: None,
        ended: None,
        tally: Tally {
            from: 1,
            ..Tally::default()
        },
        passed_over: None,
        breaks: 0,
        broken: None,
        task: None,
    };
    PROMISES.put(ctx, &id, &promise);
    STANDING.insert(ctx, &id);
    listens(ctx, &promise)?;
    telling::proposed(ctx, &promise);
    ctx.set_return_data(abi::encode(&id));
    Ok(())
}

/// Listens where it is measured, among the promises agreed to or the proposals. A beat whose place is
/// known has its first clock from now, so one that is silent from the start is late too.
fn listens(ctx: &ExecCtx, promise: &Promise) -> Result<(), Error> {
    let beat = match promise.terms.measure.at() {
        None => Some(counting::own_place(ctx, promise.id)?),
        Some(at) => {
            let pattern = Pattern::read(at)?;
            hearing::runs(ctx, &pattern.above)?;
            let above = hearing::kept(ctx, &pattern.above)?;
            hearing::hear(ctx, promise.counted_among(), &above, promise.id, None)?;
            pattern.is_one().then_some(above)
        }
    };
    let beat = beat.filter(|_| promise.terms.measure.beats());
    if let Some(place) = beat {
        counting::begin(ctx, promise, &place, "", promise.counts_since())?;
    }
    Ok(())
}

fn listens_no_more(ctx: &ExecCtx, promise: &Promise, which: Which) -> Result<(), Error> {
    let Some(at) = promise.terms.measure.at() else {
        return Ok(());
    };
    let above = hearing::kept(ctx, &Pattern::read(at)?.above)?;
    hearing::leave(ctx, which, &above, promise.id, None)
}

/// From here on it waits for no proposal: it is counted in the line of those agreed to, from the next
/// thing announced, and every clock starts anew, since the end of what began before may still wait
/// behind the proposals.
fn joins_the_agreed(ctx: &ExecCtx, promise: &Promise) -> Result<(), Error> {
    let line = WAITING.get(ctx, &Which::Agreed)?.unwrap_or_default();
    JOINED.put(ctx, &promise.id, &line.next);
    listens(ctx, promise)?;
    listens_no_more(ctx, promise, Which::Proposed)?;
    sweep_in_turn(ctx, promise.id, None)
}

pub(crate) fn agree(ctx: &ExecCtx, id: PromiseId) -> Result<(), Error> {
    let mut promise = promise(ctx, id)?;
    for_the_network(ctx, "agreeing to a promise")?;
    match promise.stands() {
        Stands::Proposed => {}
        Stands::Kept | Stands::Broken => return Ok(()),
        Stands::Ended => {
            return Err(wrong_state(format!(
                "proposal {id} was taken back: propose it again"
            )));
        }
    }
    let at = stamp(ctx)?;
    promise.agreed = Some(at);
    joins_the_agreed(ctx, &promise)?;
    telling::agreed(ctx, &promise, at);
    if promise.too_many_broke() {
        counting::breaks(ctx, &mut promise, at.time);
    }
    if let Some(before) = promise.over {
        promise.task = in_place_of(ctx, before, &promise, at)?;
    }
    PROMISES.put(ctx, &id, &promise);
    Ok(())
}

/// Ends the promise this one replaces, and answers the open task that goes on under this one where
/// this one is broken as well.
fn in_place_of(
    ctx: &ExecCtx,
    before: PromiseId,
    promise: &Promise,
    at: Stamp,
) -> Result<Option<TaskId>, Error> {
    let mut before = crate::state::promise(ctx, before)?;
    if before.stands() == Stands::Ended {
        return Ok(None);
    }
    let goes_on = promise.broken.and(before.task);
    if goes_on.is_some() {
        work::task_goes_on_under(ctx, before.id, promise.id)?;
        before.task = None;
    }
    ends(ctx, before, at, Some(promise.id))?;
    Ok(goes_on)
}

pub(crate) fn end(ctx: &ExecCtx, id: PromiseId) -> Result<(), Error> {
    let promise = promise(ctx, id)?;
    let at = stamp(ctx)?;
    let is_their_proposal = promise.stands() == Stands::Proposed && promise.proposed.by == at.by;
    if !is_their_proposal {
        for_the_network(ctx, "ending a promise")?;
    }
    match promise.stands() {
        Stands::Ended => Ok(()),
        Stands::Proposed | Stands::Kept | Stands::Broken => ends(ctx, promise, at, None),
    }
}

fn ends(
    ctx: &ExecCtx,
    mut promise: Promise,
    at: Stamp,
    replaced_by: Option<PromiseId>,
) -> Result<(), Error> {
    let id = promise.id;
    promise.ended = Some(Ended { at, replaced_by });
    counting::over_with(ctx, &mut promise, Over::Ended { time: at.time })?;
    listens_no_more(ctx, &promise, promise.counted_among())?;
    JOINED.remove(ctx, &id);
    telling::ended(ctx, &promise, at);
    PROMISES.put(ctx, &id, &promise);
    STANDING.remove(ctx, &id);
    ENDED.insert(ctx, &id);
    sweep_in_turn(ctx, id, None)
}

fn sweep_in_turn(ctx: &ExecCtx, id: PromiseId, after: Option<Path>) -> Result<(), Error> {
    let is_any_left = !CASES.scan(ctx, begun(id, &after).limit(1))?.is_empty();
    if is_any_left {
        scheduler_contract::again_in_turn(ctx, &Op::Sweep { promise: id, after });
    }
    Ok(())
}

fn begun(id: PromiseId, after: &Option<Path>) -> Range {
    let all = CASES.prefix_of(&id);
    match after {
        Some(after) => all.after(CASES.key(&(id, after.clone()))),
        None => all,
    }
}

/// Takes away what had begun and counts no more: all of it where the promise ended, and what began
/// before it was agreed to.
pub(crate) fn sweep(ctx: &ExecCtx, id: PromiseId, after: Option<Path>) -> Result<(), Error> {
    let promise = promise(ctx, id)?;
    let counts =
        |case: &Case| promise.stands() != Stands::Ended && case.since >= promise.counts_since();
    let some = CASES.scan(ctx, begun(id, &after).limit(SWEPT_AT_ONCE))?;
    let Some(last) = some.last().map(|((_, address), _)| address.clone()) else {
        return Ok(());
    };
    for (place, case) in some.into_iter().filter(|(_, case)| !counts(case)) {
        CASES.remove(ctx, &place);
        if case.task.is_some() {
            work::leave(ctx, id, &Some(place.1))?;
        }
    }
    sweep_in_turn(ctx, id, Some(last))
}
