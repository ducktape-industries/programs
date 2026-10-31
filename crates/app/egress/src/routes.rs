//! A routed service: a registered name egress places through a resources kind. A request naming no
//! run goes where resources Pick places it, one naming `<label>-<tag>-<seq>` at its route's path
//! segment goes to the offer of that tag, and a picked request that fails ends its placement.
use ::program::{Ctx, Error, ExecCtx, QueryCtx, Reply as Wanted, invalid, not_found};
use resources::{AssignState, Isolation, Needs, OnLoss, Outcome, Placement, Reach, Spec};

use crate::state::{PICKED, ROUTES, UNLABELLED, Unlabelled};
use crate::{Request, Route, http};

pub(crate) fn set(ctx: &ExecCtx, service: String, route: Option<Route>) -> Result<(), Error> {
    crate::rules::registered(ctx, &service)?;
    match route {
        Some(route) if route.kind.is_empty() => Err(invalid("a route names a resources kind")),
        Some(route) => {
            ROUTES.put(ctx, &service, &route);
            UNLABELLED.remove(ctx, &service);
            Ok(())
        }
        None => {
            ROUTES.remove(ctx, &service);
            UNLABELLED.remove(ctx, &service);
            Ok(())
        }
    }
}

pub(crate) fn of(ctx: &QueryCtx, service: &str) -> Result<Option<Route>, Error> {
    let service = service.to_owned();
    if let Some(route) = ROUTES.get(ctx, &service)? {
        return Ok(Some(route));
    }
    Ok(UNLABELLED.get(ctx, &service)?.map(Unlabelled::labelled))
}

fn named(target: &str, segment: u32) -> Option<&str> {
    let path = target.split(['?', '#']).next().unwrap_or_default();
    path.split('/')
        .filter(|piece| !piece.is_empty())
        .nth(segment as usize)
}

fn tag_in(name: &str) -> Option<&str> {
    name.rsplit('-').nth(1)
}

pub(crate) async fn resolve(
    ctx: &Ctx,
    request: Request,
) -> Result<(Request, Option<(u64, u32)>), Error> {
    let Request::Http {
        service,
        head,
        body,
    } = request
    else {
        return Ok((request, None));
    };
    let Some(route) = of(ctx, &service)? else {
        return Ok((
            Request::Http {
                service,
                head,
                body,
            },
            None,
        ));
    };
    crate::rules::registered(ctx, &service)?;
    let (reach, picked) = match named(&head.target, route.segment) {
        Some(name) => (tagged(ctx, name)?, None),
        None => {
            let placement = pick(ctx, &route).await?;
            (
                placement.reach,
                Some((placement.request, placement.attempt)),
            )
        }
    };
    let Reach::Egress {
        service: reached, ..
    } = reach
    else {
        return Err(invalid(format!(
            "{service} routes to an offer egress doesn't reach"
        )));
    };
    let request = Request::Http {
        service: reached,
        head,
        body,
    };
    Ok((request, picked))
}

fn tagged(ctx: &QueryCtx, name: &str) -> Result<Reach, Error> {
    let tag = tag_in(name).ok_or_else(|| invalid(format!("{name} is not <label>-<tag>-<seq>")))?;
    let asked = resources::Query::Tagged {
        tag: tag.to_owned(),
    };
    match ctx.query(resources::PROGRAM, &asked)? {
        resources::Reply::Tagged(Some(view)) => Ok(view.offer.offer.reach),
        _ => Err(not_found(format!(
            "no offer has tag {tag}, which {name} names"
        ))),
    }
}

async fn pick(ctx: &Ctx, route: &Route) -> Result<Placement, Error> {
    let spec = Spec {
        kind: route.kind.clone(),
        needs: Needs {
            units: 1,
            labels: route.labels.clone(),
            pin: None,
            isolation: Isolation::None,
            notarized: false,
        },
        class: route.class.clone(),
        on_loss: OnLoss::Park,
        notify: None,
    };
    let pick = resources::Op::Pick { spec };
    ctx.call_as(route.account, resources::PROGRAM, &pick).await
}

pub(crate) fn placed(ctx: &QueryCtx, id: u64) -> Result<Option<(u64, u32)>, Error> {
    PICKED.get(ctx, &id)
}

fn live(ctx: &QueryCtx, request: u64, attempt: u32) -> Result<bool, Error> {
    let asked = resources::Query::Assignment { request, attempt };
    let held = match ctx.query(resources::PROGRAM, &asked)? {
        resources::Reply::Assignment(held) => held,
        _ => None,
    };
    Ok(held.is_some_and(|held| {
        matches!(
            held.state,
            AssignState::Assigned | AssignState::Claimed | AssignState::Stopping
        )
    }))
}

pub(crate) fn picked(ctx: &ExecCtx, id: u64, placement: Option<(u64, u32)>) {
    if let Some(placement) = placement {
        PICKED.put(ctx, &id, &placement);
    }
}

pub(crate) fn settle(ctx: &ExecCtx, id: u64, answer: &Result<Vec<u8>, Error>) -> Result<(), Error> {
    let Some((request, attempt)) = PICKED.get(ctx, &id)? else {
        return Ok(());
    };
    PICKED.remove(ctx, &id);
    if !live(ctx, request, attempt)? {
        return Ok(());
    }
    let ended = |outcome| resources::Op::Count {
        request,
        attempt,
        outcome: Some(outcome),
        readings: Vec::new(),
    };
    let op = match answer {
        Ok(output) => match abi::decode::<http::Response>(output) {
            Ok(response) if (200..300).contains(&response.status) => return Ok(()),
            _ => ended(Outcome::Failed),
        },
        Err(error) if error.code == crate::EXPIRED => resources::Op::Missed { request, attempt },
        Err(_) => ended(Outcome::Errored),
    };
    ctx.emit(resources::PROGRAM, &op, Wanted::None);
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_route_reads_the_name_at_its_segment_and_the_tag_before_the_last_dash() {
        assert_eq!(super::named("/v1/pods", 2), None);
        assert_eq!(
            super::named("/v1/pods/lat1-k7q2-42/exec?x=1", 2),
            Some("lat1-k7q2-42")
        );
        assert_eq!(super::tag_in("eddy-mbp-x9fd-7"), Some("x9fd"));
        assert_eq!(super::tag_in("plain"), None);
    }
}
