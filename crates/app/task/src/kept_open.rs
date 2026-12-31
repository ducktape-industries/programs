//! What keeps a task open: at most one link, until its own program says it is over. That program is
//! asked as somebody finishes the task, never remembered, so one that is gone, refuses the question or
//! says nothing of its links keeps no task, and neither does what an account kept open once it is
//! revoked. Whoever set it, and whoever asked for the task, lift it with no question asked of anyone.
use ::program::{Error, ExecCtx, QueryCtx, unauthorized, wrong_state};
use abi::open::Open;
use store::ends::{Said, WaitEnd};

use crate::outside::{address, is_looked_at};
use crate::rules::{stamp, stored, will_end};
use crate::state::KEPT_OPEN;
use crate::{KeptOpen, PageRequest, PageResponse, TaskId};

fn is_revoked(ctx: &QueryCtx, account: u64) -> Result<bool, Error> {
    Ok(identity_role::known(ctx, account)?.is_some_and(|known| known.revoked()))
}

/// Whether the link's own program says its end is still to come: one that refuses to answer does not.
fn is_to_come(ctx: &QueryCtx, link: &str) -> bool {
    let ends = crate::heard::ends(ctx, link).unwrap_or_default();
    let comes = |(_, said): &(String, Said)| *said == Said::Ends(WaitEnd::Comes);
    ends.iter().any(comes)
}

/// What keeps a task open now.
fn standing(ctx: &QueryCtx, id: TaskId) -> Result<Option<KeptOpen>, Error> {
    let Some(kept) = KEPT_OPEN.get(ctx, &id)? else {
        return Ok(None);
    };
    let still_does = is_to_come(ctx, &kept.until) && !is_revoked(ctx, kept.at.by)?;
    Ok(still_does.then_some(kept))
}

pub(crate) fn keep_open(ctx: &ExecCtx, id: TaskId, until: Option<String>) -> Result<(), Error> {
    let task = stored(ctx, id)?;
    if task.status.is_finished() {
        return Err(wrong_state(format!(
            "task {id} is finished, so there is nothing to keep open: set it Active first (SetStatus) if its work goes on"
        )));
    }
    let until = until.map(|until| address(ctx, id, &until)).transpose()?;
    let at = stamp(ctx)?;
    let kept = KEPT_OPEN.get(ctx, &id)?;
    let says = |kept: &KeptOpen| Some(&kept.until) == until.as_ref();
    let is_unchanged = kept
        .as_ref()
        .is_some_and(|kept| kept.at.by == at.by && says(kept));
    if is_unchanged {
        return Ok(());
    }
    let set_by = kept.map(|kept| kept.at.by);
    let is_theirs = [set_by, task.requester].contains(&Some(at.by));
    let stands = match is_theirs {
        true => None,
        false => standing(ctx, id)?,
    };
    match stands {
        Some(kept) if says(&kept) => return Ok(()),
        Some(kept) => return Err(unauthorized(held(id, &kept))),
        None => {}
    }
    match until {
        Some(until) => {
            is_looked_at(ctx, &until)?;
            will_end(ctx, &until, None)?;
            KEPT_OPEN.put(ctx, &id, &KeptOpen { until, at });
        }
        None => KEPT_OPEN.remove(ctx, &id),
    }
    Ok(())
}

fn held(id: TaskId, kept: &KeptOpen) -> String {
    format!(
        "task {id} stays open until {} is over. Account {} said so, and lifts it with KeepOpen and no until, as whoever asked for the task may",
        kept.until, kept.at.by
    )
}

/// Refuses to finish a task before what keeps it open is over.
pub(crate) fn may_finish(ctx: &ExecCtx, id: TaskId) -> Result<(), Error> {
    if let Some(kept) = standing(ctx, id)? {
        return Err(wrong_state(held(id, &kept)));
    }
    KEPT_OPEN.remove(ctx, &id);
    Ok(())
}

pub(crate) fn kept_open(
    ctx: &QueryCtx,
    tasks: &[TaskId],
    page: &PageRequest,
) -> Result<PageResponse<(TaskId, Open<KeptOpen>)>, Error> {
    let asked = page
        .listing(ctx, PageRequest::scope_of(&("kept-open", tasks)))?
        .slice(tasks)?;
    let mut told = Vec::new();
    for id in asked.items {
        let kept = standing(ctx, id)?;
        told.extend(kept.map(|kept| (id, Open::from(kept))));
    }
    Ok(PageResponse {
        height: asked.height,
        items: told,
        next: asked.next,
    })
}
