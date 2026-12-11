//! The discussion each message is said in and who takes part in it, one fact for every place:
//! a thread, or the top level of a place that uses no threads. The turn, attribution and the
//! readers of who follows a thread all read it from here.
use ::program::{Error, ExecCtx, QueryCtx, invalid};

use crate::attributed::mentioned;
use crate::state::TAKING_PART;
use crate::{AccountNumber, MsgRow, Principal, Resource, Switch};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Discussion {
    pub(crate) root_key: String,
    pub(crate) thread: Option<u64>,
}

impl Discussion {
    pub(crate) fn of_row(row: &MsgRow, place_uses_threads: bool) -> Discussion {
        let thread = match place_uses_threads {
            true => Some(row.thread.unwrap_or(row.seq)),
            false => None,
        };
        Discussion {
            root_key: row.root_key.clone(),
            thread,
        }
    }
}

pub(crate) fn uses_threads(ctx: &QueryCtx, root_key: &str) -> Result<bool, Error> {
    let Some(resource) = Resource::of_key(root_key) else {
        return Ok(true);
    };
    crate::opened::is_on(ctx, &resource.program, Switch::Threads)
}

pub(crate) fn of(ctx: &QueryCtx, row: &MsgRow) -> Result<Discussion, Error> {
    Ok(Discussion::of_row(row, uses_threads(ctx, &row.root_key)?))
}

pub(crate) fn in_room(ctx: &QueryCtx, row: &MsgRow) -> Result<bool, Error> {
    let said_at_the_top_level = row.thread.is_none();
    Ok(said_at_the_top_level && uses_threads(ctx, &row.root_key)?)
}

pub(crate) fn note(ctx: &ExecCtx, row: &MsgRow) -> Result<(), Error> {
    let discussion = of(ctx, row)?;
    let mentions = mentioned(&row.blocks).map(Principal::Account);
    for who in std::iter::once(row.author.clone()).chain(mentions) {
        take_part(ctx, &discussion, who, row.seq)?;
    }
    Ok(())
}

pub(crate) fn take_part(
    ctx: &ExecCtx,
    discussion: &Discussion,
    who: Principal,
    seq: u64,
) -> Result<(), Error> {
    let key = (discussion.root_key.clone(), discussion.thread, who);
    let first = TAKING_PART.get(ctx, &key)?;
    if first.is_none_or(|first| seq < first) {
        TAKING_PART.put(ctx, &key, &seq);
    }
    Ok(())
}

pub(crate) fn participants_before(
    ctx: &QueryCtx,
    discussion: &Discussion,
    seq: u64,
) -> Result<Vec<AccountNumber>, Error> {
    let at = (discussion.root_key.clone(), discussion.thread);
    let taking_part = TAKING_PART.scan(ctx, TAKING_PART.prefix_of(&at))?;
    Ok(taking_part
        .into_iter()
        .filter(|(_, first)| *first < seq)
        .filter_map(|((_, _, who), _)| who.account())
        .collect())
}

pub(crate) fn walked() -> Result<(), Error> {
    Err(invalid(
        "conversations notes each discussion as its messages land: there is nothing to fill",
    ))
}
