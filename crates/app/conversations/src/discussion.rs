//! The discussion each message is said in and who takes part in it, one fact for every place:
//! a thread, or the top level of a place that uses no threads. Attribution, `involved` and the
//! readers of who follows a thread read it from here.
use ::program::{Error, ExecCtx, QueryCtx, invalid};
use store::PageRequest;

use crate::attributed::mentioned;
use crate::state::{MESSAGES, TAKING_PART};
use crate::{AccountNumber, Address, MsgRow, Principal, Resource, Switch};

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

    pub(crate) fn place(&self) -> Option<Address> {
        let mut at = Address::of_root_key(&self.root_key)?;
        at.anchor
            .extend(Address::in_thread(at.resource.clone(), self.thread).anchor);
        Some(at)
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

pub(crate) fn note(ctx: &ExecCtx, row: &MsgRow) -> Result<(), Error> {
    let discussion = of(ctx, row)?;
    take_parts(ctx, &discussion, row)?;
    let taking_part_by_now = participants_before(ctx, &discussion, row.seq.saturating_add(1))?;
    crate::involved::noted(ctx, &discussion, row, &taking_part_by_now)
}

fn take_parts(ctx: &ExecCtx, discussion: &Discussion, row: &MsgRow) -> Result<usize, Error> {
    let mentions = mentioned(&row.blocks).map(Principal::Account);
    let mut noted = 0;
    for who in std::iter::once(row.author.clone()).chain(mentions) {
        take_part(ctx, discussion, who, row.seq)?;
        noted += 1;
    }
    Ok(noted)
}

pub(crate) fn fill_until(
    ctx: &ExecCtx,
    mut after: Option<Vec<u8>>,
    rows: usize,
) -> Result<Option<Vec<u8>>, Error> {
    let mut noted = 0;
    loop {
        let one = PageRequest {
            after,
            limit: Some(1),
        };
        let walked = MESSAGES.range(ctx, &one)?;
        for (_, kept) in walked.items {
            let row = kept.row();
            noted += take_parts(ctx, &of(ctx, &row)?, &row)?;
        }
        if walked.next.is_none() || noted >= rows {
            return Ok(walked.next);
        }
        after = walked.next;
    }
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
