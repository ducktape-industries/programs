//! Rows read only to let them go: RetireRoutes removes a bounded page of the routes, pool switches,
//! preferred and passed-over services kept before the one network pool, and RetirePromptRevisions
//! the counters that once sent a revised prompt whole.
use ::program::{Error, ExecCtx, not_found};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use store::{Item, Kind, Map, Owned, PageRequest, Set};

use model_wire::adapt::Provider;

use crate::Wire;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RouteService {
    pub service: String,
    pub wire: Wire,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeptRoute {
    pub provider: String,
    pub owner: AccountNumber,
    pub services: Vec<RouteService>,
}

impl Kind for KeptRoute {
    const KIND: &'static str = "harness.route";
}

pub const PROVIDER_ROUTES: Map<String, Owned<KeptRoute>> = Map::new("provider-route/");
pub const MANAGED_SERVICES: Set<String> = Set::new("managed-service/");
pub const SHARED_SERVICES: Set<(String, AccountNumber)> = Set::new("shared-service/");
pub const PREFERRED_SERVICES: Map<(AccountNumber, String), Vec<RouteService>> =
    Map::new("preferred-services/");
pub const PASSED: Map<u64, Vec<String>> = Map::new("passed-services/");

pub(crate) const REVISED: Map<String, u64> = Map::new("prompts-revised/");
pub(crate) const REVISIONS: Item<u64> = Item::new("prompts-revisions");
pub(crate) const SYSTEM_SEEN: Map<u64, u64> = Map::new("prompts-system-seen/");
pub(crate) const CONTEXT_SEEN: Map<u64, u64> = Map::new("prompts-context-seen/");

fn first(left: u64) -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(left),
    }
}

pub(crate) fn retire(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let mut left = limit.max(1);
    let mut gone = 0;
    for (key, route) in PROVIDER_ROUTES.range(ctx, &first(left))?.items {
        let pooled = |service: &str| Provider::named(service).is_some();
        for entry in route
            .services
            .iter()
            .filter(|entry| !pooled(&entry.service))
        {
            crate::budget::forget(ctx, &entry.service)?;
        }
        PROVIDER_ROUTES.remove(ctx, &key);
        gone += 1;
    }
    left = left.saturating_sub(gone);
    if left > 0 {
        for (key, _) in PREFERRED_SERVICES.range(ctx, &first(left))?.items {
            PREFERRED_SERVICES.remove(ctx, &key);
            gone += 1;
        }
    }
    left = limit.max(1).saturating_sub(gone);
    if left > 0 {
        for (key, _) in PASSED.range(ctx, &first(left))?.items {
            PASSED.remove(ctx, &key);
            gone += 1;
        }
    }
    left = limit.max(1).saturating_sub(gone);
    if left > 0 {
        for service in MANAGED_SERVICES.range(ctx, &first(left))?.items {
            MANAGED_SERVICES.remove(ctx, &service);
            gone += 1;
        }
    }
    left = limit.max(1).saturating_sub(gone);
    if left > 0 {
        for shared in SHARED_SERVICES.range(ctx, &first(left))?.items {
            SHARED_SERVICES.remove(ctx, &shared);
            gone += 1;
        }
    }
    match gone {
        0 => Err(not_found(
            "no provider route, pool switch, preferred or passed service is left",
        )),
        _ => Ok(()),
    }
}

pub(crate) fn retire_prompt_revisions(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let mut gone = 0;
    if REVISIONS.get(ctx)?.is_some() {
        ctx.delete(REVISIONS.key());
        gone += 1;
    }
    let left = limit.max(1).saturating_sub(gone);
    if left > 0 {
        for (key, _) in REVISED.range(ctx, &first(left))?.items {
            REVISED.remove(ctx, &key);
            gone += 1;
        }
    }
    let left = limit.max(1).saturating_sub(gone);
    if left > 0 {
        for (key, _) in SYSTEM_SEEN.range(ctx, &first(left))?.items {
            SYSTEM_SEEN.remove(ctx, &key);
            gone += 1;
        }
    }
    let left = limit.max(1).saturating_sub(gone);
    if left > 0 {
        for (key, _) in CONTEXT_SEEN.range(ctx, &first(left))?.items {
            CONTEXT_SEEN.remove(ctx, &key);
            gone += 1;
        }
    }
    match gone {
        0 => Err(not_found("no prompt revision counter is left")),
        _ => Ok(()),
    }
}
