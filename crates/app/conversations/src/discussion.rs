//! The discussion each message is said in and who takes part in it, one fact for every place:
//! a thread, or the top level of a place that uses no threads. The turn, attribution and the
//! readers of who follows a thread all read it from here.
use std::collections::BTreeMap;

use ::program::{Error, ExecCtx, QueryCtx};

use crate::attributed::mentioned;
use crate::state::{
    HEARING_TOP_LEVEL, LAST_RESPONDERS, MENTIONED, MESSAGES, PARTICIPANTS, TAKING_PART, message,
    seq_key,
};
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
    if let Some(root) = row.thread {
        carry(ctx, &row.root_key, root, &discussion)?;
        take_parts(ctx, &discussion, &message(ctx, &row.root_key, root)?)?;
    }
    take_parts(ctx, &discussion, row)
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

pub(crate) fn fill(ctx: &ExecCtx, from: Option<(String, u64)>, limit: u32) -> Result<(), Error> {
    let mut range = MESSAGES.prefix_of(&());
    match &from {
        Some(from) => range.start = MESSAGES.key(from),
        None => forget_top_levels(ctx)?,
    }
    let read = MESSAGES.scan(ctx, range.limit(u64::from(limit) + 1))?;
    let mut rows = read.into_iter();
    let mut kinds = BTreeMap::new();
    for (_, kept) in rows.by_ref().take(limit as usize) {
        refill(ctx, &kept.row(), &mut kinds)?;
    }
    let next = rows.next().map(|(key, _)| key);
    ctx.set_return_data(abi::encode(&next));
    Ok(())
}

fn take_parts(ctx: &ExecCtx, discussion: &Discussion, row: &MsgRow) -> Result<(), Error> {
    let mentions = mentioned(&row.blocks).map(Principal::Account);
    for who in std::iter::once(row.author.clone()).chain(mentions) {
        take_part(ctx, discussion, who, row.seq)?;
    }
    Ok(())
}

fn carry(ctx: &ExecCtx, root_key: &str, root: u64, into: &Discussion) -> Result<(), Error> {
    let thread = (seq_key(root_key), root);
    for (key, first) in PARTICIPANTS.scan(ctx, PARTICIPANTS.prefix_of(&thread))? {
        PARTICIPANTS.remove(ctx, &key);
        take_part(ctx, into, key.2, first)?;
    }
    for (key, first) in MENTIONED.scan(ctx, MENTIONED.prefix_of(&thread))? {
        MENTIONED.remove(ctx, &key);
        take_part(ctx, into, key.2, first)?;
    }
    Ok(())
}

fn refill(
    ctx: &ExecCtx,
    row: &MsgRow,
    kinds: &mut BTreeMap<AccountNumber, Option<crate::Kind>>,
) -> Result<(), Error> {
    let place_uses_threads = uses_threads(ctx, &row.root_key)?;
    let discussion = Discussion::of_row(row, place_uses_threads);
    let opens_a_thread = row.thread.is_none();
    if opens_a_thread {
        carry(ctx, &row.root_key, row.seq, &discussion)?;
    }
    let opens_no_thread_of_its_own = opens_a_thread && !place_uses_threads;
    if opens_no_thread_of_its_own {
        LAST_RESPONDERS.remove(ctx, &(row.root_key.clone(), Some(row.seq)));
    }
    take_parts(ctx, &discussion, row)?;
    let Principal::Account(author) = row.author else {
        return Ok(());
    };
    let known = kinds.get(&author).cloned();
    let author_kind = match known {
        Some(kind) => kind,
        None => {
            let read = crate::listen::kind(ctx, author)?;
            kinds.insert(author, read.clone());
            read
        }
    };
    crate::listen::responded(ctx, row, author_kind.as_ref())
}

fn forget_top_levels(ctx: &ExecCtx) -> Result<(), Error> {
    for (program, _) in HEARING_TOP_LEVEL.all(ctx)? {
        HEARING_TOP_LEVEL.remove(ctx, &program);
    }
    Ok(())
}
