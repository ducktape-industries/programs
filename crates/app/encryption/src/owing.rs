//! What each opener's devices are to do for a thing, looked at again whenever that may have changed: as
//! its program says who opens it, as a device brings something, and as an account's own key moved.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Cause, Error, ExecCtx, QueryCtx};

use crate::currency::{Fit, fit, states};
use crate::state::{COPIES, GAPS, LOOKED, Looked, OPENS, OWED, THINGS, Thing, ThingRow, VERSIONS};
use crate::{CopyState, Op, PageRequest, Work, openers};

const THINGS_A_RUN: u64 = 25;
const GAPS_AT_ONCE: u64 = 50;

pub(crate) fn look(ctx: &ExecCtx, thing: &Thing) -> Result<(), Error> {
    let Some(row) = THINGS.get(ctx, thing)? else {
        return Ok(());
    };
    for (account, work) in owed(ctx, thing, &row)? {
        let slot = (account, thing.clone());
        let asked = OWED.get(ctx, &slot)?;
        match work {
            work if work == asked => {}
            Some(work) => OWED.put(ctx, &slot, &work),
            None => OWED.remove(ctx, &slot),
        }
    }
    Ok(())
}

fn owed(
    ctx: &QueryCtx,
    thing: &Thing,
    row: &ThingRow,
) -> Result<Vec<(AccountNumber, Option<Work>)>, Error> {
    let open = openers::of(ctx, thing)?;
    let next = Work::NewKey {
        takes_back: row.newest > row.over,
    };
    let fit = fit(ctx, thing, row)?;
    let Some(newest) = row.newest.filter(|_| fit != Fit::Behind) else {
        let all = open
            .into_iter()
            .map(|account| (account, Some(next.clone())));
        return Ok(all.collect());
    };
    let states = states(ctx, &(thing.clone(), newest), &open)?;
    let is_any = |state: CopyState| states.iter().any(|(_, is)| *is == state);
    let is_one_without = is_any(CopyState::NoCopy) | is_any(CopyState::UnderEarlierKey);
    let made = match is_any(CopyState::Failed) {
        true => made_as_theirs_failed(ctx, thing, newest)?,
        false => BTreeSet::new(),
    };
    let gaps: Vec<u32> = (GAPS
        .scan(ctx, GAPS.prefix_of(thing).limit(GAPS_AT_ONCE))?
        .into_iter())
    .map(|(_, version)| version)
    .collect();
    let work = |account: AccountNumber, state: CopyState| match state {
        CopyState::Failed => (!made.contains(&account)).then(|| next.clone()),
        _ if fit == Fit::Shut => Some(next.clone()),
        CopyState::NoKey | CopyState::NoCopy | CopyState::UnderEarlierKey => None,
        CopyState::Opens if is_one_without => Some(Work::Copies),
        CopyState::Opens => {
            let had = |version: &&u32| COPIES.has(ctx, &((thing.clone(), **version - 1), account));
            let versions: Vec<u32> = gaps.iter().filter(had).copied().collect();
            (!versions.is_empty()).then_some(Work::Backs { versions })
        }
    };
    Ok((states.into_iter())
        .map(|(account, state)| (account, work(account, state)))
        .collect())
}

fn made_as_theirs_failed(
    ctx: &QueryCtx,
    thing: &Thing,
    newest: u32,
) -> Result<BTreeSet<AccountNumber>, Error> {
    let mut makers = BTreeSet::new();
    for version in (2..=newest).rev() {
        let Some(made) = VERSIONS.get(ctx, &(thing.clone(), version))? else {
            break;
        };
        let before = COPIES.get(ctx, &((thing.clone(), version - 1), made.by))?;
        if before.is_none_or(|copy| !copy.is_failed) {
            break;
        }
        makers.insert(made.by);
    }
    Ok(makers)
}

pub(crate) fn look_at_all_of(ctx: &ExecCtx, account: AccountNumber) -> Result<(), Error> {
    LOOKED.put(ctx, &account, &Looked { after: None });
    scheduler_contract::again_next_block(ctx, &Op::CarryOn)
}

fn first_to_look_at(ctx: &QueryCtx) -> Result<Option<(AccountNumber, Looked)>, Error> {
    Ok(LOOKED.scan(ctx, LOOKED.prefix_of(&()).limit(1))?.pop())
}

pub(crate) fn go_on(ctx: &ExecCtx) -> Result<(), Error> {
    let Some((account, looked)) = first_to_look_at(ctx)? else {
        return Ok(());
    };
    let page = PageRequest::resume(looked.after, THINGS_A_RUN);
    let read = OPENS.range_of(ctx, &account, &page)?;
    for (_, thing) in &read.items {
        look(ctx, thing)?;
    }
    match read.next {
        Some(after) => LOOKED.put(ctx, &account, &Looked { after: Some(after) }),
        None => LOOKED.remove(ctx, &account),
    }
    let is_left = first_to_look_at(ctx)?.is_some();
    let is_booked = matches!(ctx.env().cause, Cause::Scheduled { .. });
    match is_left & is_booked {
        true => scheduler_contract::again_next_block(ctx, &Op::CarryOn),
        false => Ok(()),
    }
}
