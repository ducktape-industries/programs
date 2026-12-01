//! A model call goes to program model naming the thread's provider and its preferred account, the
//! one that last answered it; model picks from the one pool and hands a failed call on itself, so a
//! thread keeps only the account that answered it and the answers each account gave.
use ::program::{Error, ExecCtx, QueryCtx, Range};
use abi::role::halo::http;
use store::{PageRequest, PageResponse};

use crate::budget::ORGANIZATION;
use crate::providers::Reach;
use crate::resume::header;
use crate::state::{ANSWERED, PICKS, PREFERRED, Pick, ROUTES, THREADS};
use crate::turns::serves;
use crate::{Answerer, Asking, PlacedTurn, Route, Routed, ThreadRow};

pub(crate) fn route(ctx: &QueryCtx, thread: u64) -> Result<Option<Route>, Error> {
    ROUTES.get(ctx, &thread)
}

pub(crate) fn routes(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Routed>, Error> {
    Ok(ROUTES
        .range(ctx, page)?
        .map(|(thread, route)| Routed { thread, route }))
}

pub(crate) fn answerers(
    ctx: &QueryCtx,
    thread: u64,
    page: &PageRequest,
) -> Result<PageResponse<Answerer>, Error> {
    let scope = ANSWERED.key(&thread);
    let whole = ANSWERED.prefix_of(&thread);
    let below = page.open(&scope)?.map(|cursor| cursor.after);
    let end = [below, whole.end].into_iter().flatten().min();
    let limit = page.limit();
    let newest = Range::new(whole.start, end).reverse();
    let mut rows = ANSWERED.scan(ctx, newest.limit(limit.saturating_add(1)))?;
    let more = rows.len() as u64 > limit;
    rows.truncate(limit as usize);
    let height = ctx.env().height;
    let next = rows.last().filter(|_| more).map(|(key, _)| {
        abi::encode(&store::Cursor {
            height,
            scope: scope.clone(),
            after: ANSWERED.key(key),
        })
    });
    Ok(PageResponse {
        height,
        items: rows.into_iter().map(|(_, answerer)| answerer).collect(),
        next,
    })
}

pub(crate) enum Picked {
    Chosen(Pick),
    Unserved(String),
}

pub(crate) fn placed(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<PlacedTurn>, Error> {
    let rows = PICKS.range(ctx, page)?;
    let mut turns = Vec::with_capacity(rows.items.len());
    for (thread, pick) in rows.items {
        let Some(row) = THREADS.get(ctx, &thread)? else {
            continue;
        };
        if matches!(row.asking, Asking::Idle) {
            continue;
        }
        turns.push(PlacedTurn {
            thread,
            agent: row.agent,
            place: row.place,
            service: Some(pick.service),
            account: pick.account,
        });
    }
    Ok(PageResponse {
        height: rows.height,
        items: turns,
        next: rows.next,
    })
}

pub(crate) fn pick(ctx: &ExecCtx, thread: &ThreadRow, reach: &Reach) -> Result<Picked, Error> {
    if !serves(ctx, &reach.provider)? {
        return Ok(Picked::Unserved(reach.provider.clone()));
    }
    let preferred = PREFERRED.get(ctx, &thread.id)?;
    let on_this = preferred.filter(|(provider, _)| *provider == reach.provider);
    let pick = Pick {
        service: reach.provider.clone(),
        account: on_this.map(|(_, account)| account),
        summary: thread.summary,
        label: None,
        organization: None,
    };
    PICKS.put(ctx, &thread.id, &pick);
    Ok(Picked::Chosen(pick))
}

pub(crate) fn heard(ctx: &ExecCtx, thread: u64, response: &http::Response) {
    let Some(mut pick) = PICKS.get(ctx, &thread).ok().flatten() else {
        return;
    };
    let named = |name: &str| {
        let value = header(response, name).filter(|value| !value.is_empty());
        value.map(str::to_owned)
    };
    pick.label = named(model_wire::budget::ACCOUNT);
    pick.organization = named(ORGANIZATION);
    PICKS.put(ctx, &thread, &pick);
}

pub(crate) fn answered(ctx: &ExecCtx, thread: u64, seq: u64) -> Result<(), Error> {
    let Some(pick) = PICKS.get(ctx, &thread)? else {
        return Ok(());
    };
    let account = pick.label.clone();
    let before = ROUTES.get(ctx, &thread)?;
    let moved = before
        .as_ref()
        .is_some_and(|route| route.service != pick.service || route.account != account);
    let answerer = Answerer {
        seq,
        service: pick.service.clone(),
        account: account.clone(),
        organization: pick.organization.clone(),
        moved,
    };
    ANSWERED.put(ctx, &(thread, seq), &answerer);
    match &account {
        Some(account) => PREFERRED.put(ctx, &thread, &(pick.service.clone(), account.clone())),
        None => PREFERRED.remove(ctx, &thread),
    }
    let route = Route {
        service: pick.service,
        account,
        summary: pick.summary,
        height: ctx.env().height,
    };
    ROUTES.put(ctx, &thread, &route);
    Ok(())
}

pub(crate) fn failed(ctx: &ExecCtx, thread: u64) -> Result<bool, Error> {
    PREFERRED.remove(ctx, &thread);
    let Some(pick) = PICKS.get(ctx, &thread)? else {
        return Ok(false);
    };
    Ok(crate::turns::ready(ctx, &pick.service)? > 1)
}

pub(crate) fn released(ctx: &ExecCtx, thread: u64) {
    PREFERRED.remove(ctx, &thread);
}
