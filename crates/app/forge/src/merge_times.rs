//! How long merges take in each repository: each change from its ask until it is in, and each commit forge built for one
//! from then until the required checks that run on it judged it. Both only grow, so what came of any time is the
//! difference of two reads.
use ::program::{Error, ExecCtx, QueryCtx};
use abi::open::Open;
use abi::spread::bucket_of;
use awaits_role::WorkWent;
use store::PageRequest;

use crate::state::{MERGE_CLOCKS, MERGES_TOOK};
use crate::{MergeClock, MergeTimes, MergesTook, PageRows, Took};

const MICROSECONDS: u64 = 1_000;

pub(crate) fn asked(ctx: &ExecCtx, repo: &str, n: u64) {
    let clock = MergeClock {
        asked: ctx.env().time,
        built: None,
    };
    MERGE_CLOCKS.put(ctx, &(repo.to_owned(), n), &clock);
}

pub(crate) fn built(ctx: &ExecCtx, repo: &str, n: u64) -> Result<(), Error> {
    let change = (repo.to_owned(), n);
    if let Some(clock) = MERGE_CLOCKS.get(ctx, &change)? {
        let built = Some(ctx.env().time);
        MERGE_CLOCKS.put(ctx, &change, &MergeClock { built, ..clock });
    }
    Ok(())
}

pub(crate) fn judged(ctx: &ExecCtx, repo: &str, n: u64) -> Result<(), Error> {
    let change = (repo.to_owned(), n);
    let clock = MERGE_CLOCKS.get(ctx, &change)?;
    let Some((asked, built)) = clock.and_then(|clock| Some((clock.asked, clock.built?))) else {
        return Ok(());
    };
    MERGE_CLOCKS.put(ctx, &change, &MergeClock { asked, built: None });
    count(ctx, repo, built, |took| &mut took.tested)
}

pub(crate) fn ended(ctx: &ExecCtx, repo: &str, n: u64, went: WorkWent) -> Result<(), Error> {
    let change = (repo.to_owned(), n);
    let Some(clock) = MERGE_CLOCKS.get(ctx, &change)? else {
        return Ok(());
    };
    MERGE_CLOCKS.remove(ctx, &change);
    match went {
        WorkWent::Done => count(ctx, repo, clock.asked, |took| &mut took.waited),
        _ => Ok(()),
    }
}

fn count(
    ctx: &ExecCtx,
    repo: &str,
    since: u64,
    of: fn(&mut MergesTook) -> &mut Took,
) -> Result<(), Error> {
    let repo = repo.to_owned();
    let us = ctx.env().time.saturating_sub(since) * MICROSECONDS;
    let mut all = MERGES_TOOK.get(ctx, &repo)?.unwrap_or_default();
    let took = of(&mut all);
    took.us += us;
    *took.spread.entry(bucket_of(us)).or_default() += 1;
    MERGES_TOOK.put(ctx, &repo, &all);
    Ok(())
}

pub(crate) fn listed(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageRows<Open<MergeTimes>>, Error> {
    let times = MERGES_TOOK.range(ctx, page)?;
    let times = times.map(|(repo, took)| Open::of(&MergeTimes { repo, took }));
    Ok(times.into())
}
