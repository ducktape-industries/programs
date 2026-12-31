//! An agent's conversations of one status, a page at a time, the open ones apart (`OPEN_BY_AGENT`)
//! so no page reads closed ones; and each fact of all of them, answered from what is kept as one
//! moves, never from their rows.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{Error, ExecCtx, QueryCtx, Range, corrupt};
use abi::open::Open;

use identity_role::AccountNumber;
use store::glance::{Glance, GlanceMark};
use store::{PageRequest, PageResponse, PageRows, Set};

use crate::sight::Sight;
use crate::state::{
    ASKED_IN, BY_AGENT, FINAL_ERRORS, HEARING, LOOKING, MODEL_KEPT, OPEN_BY_AGENT, OPENED, RETRIES,
    Retry, TALLIES, THREADS, newest_first,
};
use crate::threads::{ASKING, Lasting, MOVED, asking_kept, lasting};

use crate::tools::LISTED;
use crate::{
    Asking, Conversing, Session, SessionRow, SessionStatus, SessionsOf, ThreadRow, Window, WorkNow,
    moved_at,
};

pub(crate) fn opened(ctx: &ExecCtx, agent: AccountNumber, id: u64) -> Result<(), Error> {
    let before = opened_by(ctx, agent)?;
    OPENED.put(ctx, &agent, &(before + 1));
    crate::at_work::work_began(ctx, agent);
    BY_AGENT.insert(ctx, &(agent, newest_first(id)));
    OPEN_BY_AGENT.keep(ctx, &(agent, newest_first(id)), true)
}

pub(crate) fn closed(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    OPEN_BY_AGENT.keep(ctx, &(row.agent, newest_first(row.id)), false)?;
    crate::channels::closed(ctx, row.id)
}

pub(crate) fn listed(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    let key = (row.agent, newest_first(row.id));
    let open_and_unlisted = !row.closed && !OPEN_BY_AGENT.pairs().has(ctx, &key);
    if open_and_unlisted {
        OPEN_BY_AGENT.keep(ctx, &key, true)?;
        crate::channels::reopened(ctx, row)?;
    }
    Ok(())
}

pub(crate) fn sessions(
    ctx: &QueryCtx,
    sight: &Sight,
    agent: AccountNumber,
    status: SessionStatus,
    page: &PageRequest,
) -> Result<PageResponse<Session>, Error> {
    numbers(ctx, agent, status, page)?.try_map(|id| session(ctx, sight, named(ctx, id)?))
}

pub(crate) fn numbers(
    ctx: &QueryCtx,
    agent: AccountNumber,
    status: SessionStatus,
    page: &PageRequest,
) -> Result<PageResponse<u64>, Error> {
    let page = PageRequest::resume(page.after.clone(), page.limit.unwrap_or(LISTED));
    let listing = page.listing(ctx, PageRequest::scope_of(&(agent, status)))?;
    let index: &Set<(AccountNumber, u64)> = match status.open_only() {
        true => OPEN_BY_AGENT.pairs(),
        false => &BY_AGENT,
    };
    let prefix = index.key(&agent);
    let chunk = listing.limit().saturating_add(1);
    let mut scan = listing.scan(&prefix).limit(chunk);
    let mut admitted = Vec::new();
    loop {
        let keys = index.scan(ctx, scan)?;
        let exhausted = (keys.len() as u64) < chunk;
        let mut last = None;
        for key in keys {
            let raw = index.key(&key);
            if admits(ctx, status, &key)? {
                admitted.push((raw.clone(), u64::MAX - key.1));
            }
            last = Some(raw);
        }
        let short = (admitted.len() as u64) < chunk;
        match (last, short && !exhausted) {
            (Some(last), true) => scan = Range::prefix(&prefix).after(&last).limit(chunk),
            _ => break,
        }
    }
    Ok(listing.reply(admitted))
}

fn admits(
    ctx: &QueryCtx,
    status: SessionStatus,
    key: &(AccountNumber, u64),
) -> Result<bool, Error> {
    Ok(match status {
        SessionStatus::Live | SessionStatus::All => true,
        SessionStatus::Closed => !OPEN_BY_AGENT.pairs().has(ctx, key),
        SessionStatus::Running | SessionStatus::Stuck | SessionStatus::Idle => {
            status.admits(&named(ctx, u64::MAX - key.1)?)
        }
    })
}

pub(crate) fn conversing(ctx: &QueryCtx, agent: AccountNumber) -> Result<Conversing, Error> {
    let newest = newest(ctx, agent)?;
    Ok(Conversing {
        open: open(ctx, agent)?,
        asking: asking(ctx, agent)?.iter().map(|row| row.id).collect(),
        last_time: moved(ctx, agent)?,
        newest: newest.map(|row| row.id),
    })
}

pub(crate) fn open(ctx: &QueryCtx, agent: AccountNumber) -> Result<u64, Error> {
    OPEN_BY_AGENT.count(ctx, &agent)
}

pub(crate) fn asking(ctx: &QueryCtx, agent: AccountNumber) -> Result<Vec<ThreadRow>, Error> {
    let among = match asking_kept(ctx)? {
        true => &ASKING,
        false => OPEN_BY_AGENT.pairs(),
    };
    let mut asking = Vec::new();
    for (_, key) in among.scan(ctx, among.prefix_of(&agent))? {
        let row = named(ctx, u64::MAX - key)?;
        let open_and_asking = !row.closed && row.asking != Asking::Idle;
        if open_and_asking {
            asking.push(row);
        }
    }
    Ok(asking)
}

pub(crate) fn at_work(
    ctx: &QueryCtx,
    sight: &Sight,
    page: &PageRequest,
) -> Result<PageRows<Open<WorkNow>>, Error> {
    let at_work = numbers_at_work(ctx, page)?;
    works(ctx, sight, at_work)
}

pub(crate) fn numbers_at_work(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<u64>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&"at-work"))?;
    let at_work = under_way(ctx, |retry| retry.until.is_none())?;
    let rows: BTreeMap<Vec<u8>, u64> = (at_work.iter())
        .map(|one| (ASKING.key(&(one.agent, newest_first(one.id))), one.id))
        .collect();
    Ok(listing.reply(rows))
}

pub(crate) fn work_of(
    ctx: &QueryCtx,
    sight: &Sight,
    conversations: Vec<u64>,
    page: &PageRequest,
) -> Result<PageRows<Open<WorkNow>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&conversations))?;
    let selected = listing.slice(&conversations)?;
    let mut items = Vec::new();
    for conversation in selected.items {
        let open = lasting(ctx, conversation)?.filter(|one| !one.closed);
        if let Some(one) = open {
            items.push(Open::of(&works_on(ctx, sight, &one)?));
        }
    }
    Ok(PageRows {
        items,
        next: selected.next,
    })
}

fn works(
    ctx: &QueryCtx,
    sight: &Sight,
    conversations: PageResponse<u64>,
) -> Result<PageRows<Open<WorkNow>>, Error> {
    let works = conversations.try_map(|id| {
        let one = lasting(ctx, id)?.ok_or_else(|| gone(id))?;
        Ok::<_, Error>(Open::of(&works_on(ctx, sight, &one)?))
    });
    Ok(works?.into())
}

fn works_on(ctx: &QueryCtx, sight: &Sight, one: &Lasting) -> Result<WorkNow, Error> {
    Ok(WorkNow {
        conversation: one.id,
        agent: one.agent,
        place: crate::conversations::binding_of(ctx, one)?,
        topic: sight.topic(one.id)?,
        asked: ASKED_IN.get(ctx, &one.id)?,
    })
}

/// How many agents are at work, as `AtWork` names them, in the few words beside harness's own name.
pub(crate) fn glance(ctx: &QueryCtx, path: &[String]) -> Result<Option<Glance>, Error> {
    if !path.is_empty() {
        return Ok(None);
    }
    let at_work = under_way(ctx, |retry| retry.until.is_none())?;
    let agents: BTreeSet<AccountNumber> = at_work.iter().map(|one| one.agent).collect();
    Ok((!agents.is_empty()).then(|| Glance {
        words: format!("{} at work", agents.len()),
        mark: GlanceMark::Works,
        who: agents.into_iter().collect(),
    }))
}

pub(crate) fn with_work_in_hand(ctx: &QueryCtx, agent: AccountNumber) -> Result<u64, Error> {
    let every = under_way(ctx, |_| true)?;
    let of_the_agent = every.iter().filter(|one| one.agent == agent);
    Ok(of_the_agent.count() as u64)
}

/// Every conversation that asks its model or has a call open is among these.
pub(crate) fn may_have_a_call_open(ctx: &QueryCtx) -> Result<BTreeSet<u64>, Error> {
    let among = match asking_kept(ctx)? {
        true => &ASKING,
        false => OPEN_BY_AGENT.pairs(),
    };
    let asked = among.all(ctx)?.into_iter().map(|(_, key)| u64::MAX - key);
    let mut maybe: BTreeSet<u64> = asked.collect();
    maybe.extend(crate::apart::at_work(ctx)?);
    Ok(maybe)
}

fn under_way(ctx: &QueryCtx, retried: fn(&Retry) -> bool) -> Result<Vec<Lasting>, Error> {
    let at_work: BTreeSet<u64> = match asking_kept(ctx)? {
        true => (ASKING.all(ctx)?.into_iter())
            .map(|(_, key)| u64::MAX - key)
            .collect(),
        false => BTreeSet::new(),
    };
    let mut maybe = may_have_a_call_open(ctx)?;
    maybe.extend(LOOKING.all(ctx)?.into_iter().map(|(id, _)| id));
    maybe.extend(HEARING.all(ctx)?.into_iter().map(|((id, _), _)| id));
    maybe.extend(RETRIES.all(ctx)?.into_iter().map(|(id, _)| id));
    let mut going = Vec::new();
    for id in maybe {
        let one = lasting(ctx, id)?.ok_or_else(|| gone(id))?;
        let goes_on = match at_work.contains(&id) {
            true => !one.closed,
            false => goes_on(ctx, &named(ctx, id)?, retried)?,
        };
        if goes_on {
            going.push(one);
        }
    }
    Ok(going)
}

pub(crate) fn is_at_work(ctx: &QueryCtx, row: &ThreadRow) -> Result<bool, Error> {
    goes_on(ctx, row, |retry| retry.until.is_none())
}

fn goes_on(ctx: &QueryCtx, row: &ThreadRow, retried: fn(&Retry) -> bool) -> Result<bool, Error> {
    if row.closed {
        return Ok(false);
    }
    let asks_or_calls = row.asking != Asking::Idle || row.open_calls > 0;
    if asks_or_calls {
        return Ok(true);
    }
    let hears_a_stream = !crate::threads::streams(ctx, row.id)?.is_empty();
    if hears_a_stream {
        return Ok(true);
    }
    if crate::resting::rests(ctx, row)? {
        return Ok(false);
    }
    let hears = HEARING.scan(ctx, HEARING.prefix_of(&row.id).limit(1))?;
    let takes_in = LOOKING.has(ctx, &row.id) || !hears.is_empty();
    let asked_again = RETRIES.get(ctx, &row.id)?;
    Ok(takes_in || asked_again.is_some_and(|retry| retried(&retry)))
}

pub(crate) fn moved(ctx: &QueryCtx, agent: AccountNumber) -> Result<Option<u64>, Error> {
    let last = match MOVED.get(ctx, &agent)? {
        Some(moved) => Some(moved),
        None => newest(ctx, agent)?.map(|row| row.last_time),
    };
    Ok(last.and_then(moved_at))
}

pub(crate) fn moved_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let batch = BY_AGENT.batch(ctx, after.as_deref(), limit)?;
    for ((agent, key), ()) in batch.rows {
        let last = named(ctx, u64::MAX - key)?.last_time;
        if MOVED.get(ctx, &agent)?.is_none_or(|moved| moved < last) {
            MOVED.put(ctx, &agent, &last);
        }
    }
    Ok(batch.next)
}

pub(crate) fn newest(ctx: &QueryCtx, agent: AccountNumber) -> Result<Option<ThreadRow>, Error> {
    let newest = BY_AGENT.scan(ctx, BY_AGENT.prefix_of(&agent).limit(1))?;
    let newest = newest.first().map(|(_, key)| named(ctx, u64::MAX - key));
    newest.transpose()
}

pub(crate) fn opened_by(ctx: &QueryCtx, agent: AccountNumber) -> Result<u64, Error> {
    match OPENED.get(ctx, &agent)? {
        Some(opened) => Ok(opened),
        None => Ok(BY_AGENT.scan(ctx, BY_AGENT.prefix_of(&agent))?.len() as u64),
    }
}

pub(crate) fn rows(
    ctx: &QueryCtx,
    sight: &Sight,
    of: SessionsOf,
    page: &PageRequest,
) -> Result<PageResponse<SessionRow>, Error> {
    let conversations = match of {
        SessionsOf::Listed { agent, status } => {
            return sessions(ctx, sight, agent, status, page)?
                .try_map(|session| standing(ctx, session));
        }
        SessionsOf::Named { conversations } => conversations,
    };
    let listing = page.listing(ctx, PageRequest::scope_of(&conversations))?;
    let selected = listing.slice(&conversations)?;
    let mut items = Vec::new();
    for id in selected.items {
        if let Some(row) = THREADS.get(ctx, &id)? {
            items.push(standing(ctx, session(ctx, sight, row)?)?);
        }
    }
    Ok(PageResponse {
        height: selected.height,
        items,
        next: selected.next,
    })
}

fn standing(ctx: &QueryCtx, session: Session) -> Result<SessionRow, Error> {
    let row = &session.row;
    Ok(SessionRow {
        bound: crate::conversations::is_bound(ctx, row)?,
        error: (FINAL_ERRORS.get(ctx, &(row.agent, row.id))?).map(crate::failures::told),
        session,
    })
}

fn named(ctx: &QueryCtx, id: u64) -> Result<ThreadRow, Error> {
    THREADS.get(ctx, &id)?.ok_or_else(|| gone(id))
}

fn gone(id: u64) -> Error {
    corrupt(
        "thread",
        &id.to_be_bytes(),
        "an agent names a thread that is gone",
    )
}

fn session(ctx: &QueryCtx, sight: &Sight, row: ThreadRow) -> Result<Session, Error> {
    let id = row.id;
    let kept = MODEL_KEPT.get(ctx, &id)?;
    let window = match &kept {
        Some(kept) => crate::kept::window(ctx, id, &kept.provider, &kept.model)?,
        None => Window::Unasked,
    };
    Ok(Session {
        topic: sight.topic(id)?,
        tally: TALLIES.get(ctx, &id)?,
        kept,
        window,
        row,
    })
}
