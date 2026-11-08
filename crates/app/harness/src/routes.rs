//! A model call goes to the account resources places it on, preferring the offer that last answered
//! the thread, and the placement ends with the call. Unplaced, or past a service a failed call
//! passed over, it goes unpinned to the first served service of the route not passed over.
use ::program::{Ctx, Error, ExecCtx, QueryCtx, Range, Reply as Wanted};
use abi::role::egress::http;
use resources::{AssignState, Isolation, Needs, OfferId, OnLoss, Outcome, Pin, Placement, Spec};
use store::{PageRequest, PageResponse};

use crate::budget::ORGANIZATION;
use crate::providers::Reach;
use crate::resume::header;
use crate::state::{
    ANSWERED, ASKED, PASSED, PICKS, PLACED, PLACING, PREFERRED, PROVIDER_ROUTES, Pick, Placed,
    ROUTES, Seat, THREADS,
};
use crate::turns::serves;
use crate::{AccountNumber, Answerer, PlacedTurn, Route, Routed, ThreadRow, Wire};

const KIND: &str = "model.";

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
    Place(Spec),
    Placing,
    Unserved(Vec<String>),
    Kept(String),
}

fn kind_of(provider: &str) -> String {
    format!("{KIND}{provider}")
}

pub fn model_spec(provider: &str, preferred: Option<OfferId>) -> Spec {
    Spec {
        kind: kind_of(provider),
        needs: Needs {
            units: 1,
            labels: Vec::new(),
            pin: preferred.map(Pin::Prefer),
            isolation: Isolation::None,
            notarized: false,
        },
        class: String::new(),
        on_loss: OnLoss::Park,
        notify: None,
    }
}

fn spec(ctx: &QueryCtx, thread: u64, provider: &str) -> Result<Spec, Error> {
    Ok(model_spec(provider, PREFERRED.get(ctx, &thread)?))
}

pub(crate) fn placed(
    ctx: &QueryCtx,
    page: &PageRequest,
) -> Result<PageResponse<PlacedTurn>, Error> {
    let rows = PLACED.range(ctx, page)?;
    let mut turns = Vec::with_capacity(rows.items.len());
    for (thread, placed) in rows.items {
        let Some(row) = THREADS.get(ctx, &thread)? else {
            continue;
        };
        let (service, account) = match placed.seat {
            Seat::Offer { service, offer, .. } => (Some(service), Some(offer.name)),
            Seat::Unplaced => (PICKS.get(ctx, &thread)?.map(|pick| pick.service), None),
        };
        turns.push(PlacedTurn {
            thread,
            agent: row.agent,
            place: row.place,
            service,
            account,
        });
    }
    Ok(PageResponse {
        height: rows.height,
        items: turns,
        next: rows.next,
    })
}

pub(crate) fn pick(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    reach: &Reach,
    manager: AccountNumber,
) -> Result<Picked, Error> {
    let kind = kind_of(&reach.provider);
    let held = PLACED.get(ctx, &thread.id)?;
    let other_kind = held.as_ref().is_some_and(|held| held.kind != kind);
    if other_kind {
        settle(ctx, thread.id, Ended::Released)?;
    }
    let passed = PASSED.get(ctx, &thread.id)?.unwrap_or_default();
    let placed = match PLACED.get(ctx, &thread.id)? {
        Some(placed) => placed.seat,
        None if PLACING.has(ctx, &thread.id) => return Ok(Picked::Placing),
        None if !passed.is_empty() => Seat::Unplaced,
        None if preferred_serves(ctx, thread, reach, manager)? => Seat::Unplaced,
        None => {
            PLACING.insert(ctx, &thread.id);
            return Ok(Picked::Place(spec(ctx, thread.id, &reach.provider)?));
        }
    };
    let placed_on_an_offer = matches!(placed, Seat::Offer { .. });
    let (service, account) = match placed {
        Seat::Offer { offer, service, .. } => (service, Some(offer.name)),
        Seat::Unplaced => {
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
                    first = Some(entry.service.clone());
                    break;
                }
            }
            let every_service_kept = open.is_empty();
            match (first, kept) {
                (Some(service), _) => (service, None),
                (None, _) if !passed.is_empty() => {
                    PASSED.remove(ctx, &thread.id);
                    return pick(ctx, thread, reach, manager);
                }
                (None, Some(refused)) if every_service_kept => {
                    return Ok(Picked::Kept(refused));
                }
                (None, _) => return Ok(Picked::Unserved(open)),
            }
        }
    };
    if !serves(ctx, &service)? {
        return Ok(Picked::Unserved(vec![service]));
    }
    let listed = reach.services.iter().find(|entry| entry.service == service);
    let wire = match placed_on_an_offer {
        true => Wire::Harness,
        false => listed.map_or(Wire::Harness, |entry| entry.wire),
    };
    let pick = Pick {
        service,
        account,
        summary: thread.summary,
        label: None,
        organization: None,
    };
    PICKS.put(ctx, &thread.id, &pick);
    Ok(Picked::Chosen(pick, wire))
}

pub(crate) async fn place(ctx: &Ctx, thread: u64, agent: u64, spec: Spec) -> Result<(), Error> {
    let kind = spec.kind.clone();
    let asked = resources::Op::Pick { spec };
    let placed: Result<Placement, Error> = ctx.call_as(agent, resources::PROGRAM, &asked).await;
    let placed = match placed {
        Ok(Placement {
            request,
            attempt,
            offer,
            reach: resources::Reach::Egress { service, .. },
            ..
        }) => Seat::Offer {
            request,
            attempt,
            offer,
            service,
        },
        Ok(placement) => {
            let op = ended(placement.request, placement.attempt, Outcome::Errored);
            ctx.emit(resources::PROGRAM, &op, Wanted::None);
            Seat::Unplaced
        }
        Err(_) => Seat::Unplaced,
    };
    PLACED.put(ctx, &thread, &Placed { kind, seat: placed });
    PLACING.remove(ctx, &thread);
    Ok(())
}

fn ended(request: u64, attempt: u32, outcome: Outcome) -> resources::Op {
    resources::Op::Count {
        request,
        attempt,
        outcome: Some(outcome),
        readings: Vec::new(),
    }
}

fn live(ctx: &QueryCtx, request: u64, attempt: u32) -> Result<bool, Error> {
    let asked = resources::Query::Assignment { request, attempt };
    Ok(match ctx.query(resources::PROGRAM, &asked)? {
        resources::Reply::Assignment(Some(held)) => matches!(
            held.state,
            AssignState::Assigned | AssignState::Claimed | AssignState::Stopping
        ),
        _ => false,
    })
}

enum Ended {
    Passed,
    Limited,
    Failed,
    Released,
}

fn settle(ctx: &ExecCtx, thread: u64, end: Ended) -> Result<bool, Error> {
    let Some(placed) = PLACED.get(ctx, &thread)? else {
        return Ok(false);
    };
    PLACED.remove(ctx, &thread);
    let Seat::Offer {
        request,
        attempt,
        offer,
        ..
    } = placed.seat
    else {
        return Ok(false);
    };
    if matches!(end, Ended::Passed) {
        PREFERRED.put(ctx, &thread, &offer);
    }
    if live(ctx, request, attempt)? {
        let op = match end {
            Ended::Passed => ended(request, attempt, Outcome::Passed),
            Ended::Limited => resources::Op::Missed { request, attempt },
            Ended::Failed => ended(request, attempt, Outcome::Failed),
            Ended::Released => ended(request, attempt, Outcome::Cancelled),
        };
        ctx.emit(resources::PROGRAM, &op, Wanted::None);
    }
    Ok(true)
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
    settle(ctx, thread, Ended::Passed)?;
    let route = Route {
        service: pick.service,
        account,
        summary: pick.summary,
        height: ctx.env().height,
    };
    ROUTES.put(ctx, &thread, &route);
    Ok(())
}

pub(crate) fn failed(ctx: &ExecCtx, thread: u64, limited: bool) -> Result<bool, Error> {
    let end = match limited {
        true => Ended::Limited,
        false => Ended::Failed,
    };
    settle(ctx, thread, end)
}

pub(crate) fn released(ctx: &ExecCtx, thread: u64) -> Result<(), Error> {
    PREFERRED.remove(ctx, &thread);
    PASSED.remove(ctx, &thread);
    settle(ctx, thread, Ended::Released).map(|_| ())
}

fn preferred_serves(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    reach: &Reach,
    manager: AccountNumber,
) -> Result<bool, Error> {
    for entry in crate::providers::preferred(ctx, manager, &reach.provider)? {
        let listed = [entry.service.as_str()];
        let refused = crate::providers::refused_to(ctx, listed, thread.agent, manager)?;
        let open = refused.is_none();
        if open && serves(ctx, &entry.service)? {
            return Ok(true);
        }
    }
    Ok(false)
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
    let agent = THREADS.get(ctx, &thread)?.map(|row| row.agent);
    let running = match agent {
        Some(agent) => crate::agents::running(ctx, agent)?,
        None => None,
    };
    let services = match running {
        Some(agent) => {
            crate::providers::reached_by(ctx, agent.manager, &lane.provider, route.services)?
        }
        None => route.services,
    };
    let mut passed = PASSED.get(ctx, &thread)?.unwrap_or_default();
    if !passed.contains(&pick.service) {
        passed.push(pick.service.clone());
    }
    for entry in &services {
        let open = !passed.contains(&entry.service) && serves(ctx, &entry.service)?;
        if open {
            PASSED.put(ctx, &thread, &passed);
            return Ok(Some(pick.service));
        }
    }
    PASSED.remove(ctx, &thread);
    Ok(None)
}
