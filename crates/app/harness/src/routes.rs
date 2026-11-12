//! A model call goes to program model naming the thread's preferred account, the one that last
//! answered it. Past a service a failed call passed over, it goes to the first service of the
//! route not passed over that a ready account of model's answers.
use ::program::{Error, ExecCtx, QueryCtx, Range};
use abi::role::egress::http;
use store::{PageRequest, PageResponse};

use crate::budget::ORGANIZATION;
use crate::providers::Reach;
use crate::resume::header;
use crate::state::{
    ANSWERED, ASKED, PASSED, PICKS, PREFERRED, PROVIDER_ROUTES, Pick, ROUTES, THREADS,
};
use crate::turns::serves;
use crate::{
    AccountNumber, Answerer, Asking, PlacedTurn, Route, RouteService, Routed, ThreadRow, Wire,
};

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

pub(crate) fn reaches(ctx: &QueryCtx, provider: &str, service: &str) -> bool {
    let row = PROVIDER_ROUTES
        .get(ctx, &provider.to_owned())
        .ok()
        .flatten();
    row.is_some_and(|row| row.services.iter().any(|entry| entry.service == service))
}

pub(crate) enum Picked {
    Chosen(Pick, Wire),
    Unserved(Vec<String>),
    Kept(String),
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

pub(crate) fn ready_over(ctx: &QueryCtx, route: &[RouteService]) -> Result<u64, Error> {
    let mut ready = 0;
    for entry in route {
        ready += crate::turns::ready(ctx, &entry.service)?;
    }
    Ok(ready)
}

pub(crate) fn pick(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    reach: &Reach,
    manager: AccountNumber,
) -> Result<Picked, Error> {
    let passed = PASSED.get(ctx, &thread.id)?.unwrap_or_default();
    let mut first = None;
    let mut kept = None;
    let mut open = Vec::new();
    let left = reach
        .services
        .iter()
        .filter(|entry| !passed.contains(&entry.service));
    for entry in left {
        let listed = [entry.service.as_str()];
        let refused = crate::providers::refused_to(ctx, listed, thread.agent, manager)?;
        if let Some(refused) = refused {
            kept.get_or_insert(refused);
            continue;
        }
        open.push(entry.service.clone());
        if serves(ctx, &entry.service)? {
            first = Some(entry);
            break;
        }
    }
    let every_service_kept = open.is_empty();
    let entry = match (first, kept) {
        (Some(entry), _) => entry,
        (None, _) if !passed.is_empty() => {
            PASSED.remove(ctx, &thread.id);
            return pick(ctx, thread, reach, manager);
        }
        (None, Some(refused)) if every_service_kept => return Ok(Picked::Kept(refused)),
        (None, _) => return Ok(Picked::Unserved(open)),
    };
    let preferred = PREFERRED.get(ctx, &thread.id)?;
    let named = entry.wire != Wire::AnthropicMessages;
    let on_this = preferred.filter(|(service, _)| named && *service == entry.service);
    let pick = Pick {
        service: entry.service.clone(),
        account: on_this.map(|(_, account)| account),
        summary: thread.summary,
        label: None,
        organization: None,
    };
    PICKS.put(ctx, &thread.id, &pick);
    Ok(Picked::Chosen(pick, entry.wire))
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
    PASSED.remove(ctx, &thread);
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
    PASSED.remove(ctx, &thread);
}

pub(crate) fn pass_over(ctx: &ExecCtx, thread: u64) -> Result<Option<String>, Error> {
    let Some(pick) = PICKS.get(ctx, &thread)? else {
        return Ok(None);
    };
    let Some(lane) = ASKED.get(ctx, &thread)? else {
        return Ok(None);
    };
    let Some(route) = PROVIDER_ROUTES.get(ctx, &lane.provider)? else {
        return Ok(None);
    };
    let mut passed = PASSED.get(ctx, &thread)?.unwrap_or_default();
    if !passed.contains(&pick.service) {
        passed.push(pick.service.clone());
    }
    for entry in &route.services {
        let open = !passed.contains(&entry.service) && serves(ctx, &entry.service)?;
        if open {
            PASSED.put(ctx, &thread, &passed);
            return Ok(Some(pick.service));
        }
    }
    PASSED.remove(ctx, &thread);
    Ok(None)
}
