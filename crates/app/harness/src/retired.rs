//! Rows read only to let them go: RetireRoutes removes a bounded page of the routes, pool switches,
//! preferred and passed-over services kept before the one network pool and the retired budget's
//! paces and login facts.
use ::program::{Error, ExecCtx, not_found};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use store::{Kind, Map, Owned, PageRequest, Set};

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

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct BudgetFacts {
    pub provider: Option<String>,
    pub identity: Option<String>,
    pub previous: Option<String>,
    pub changed: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Pace {
    pub minute: u64,
    pub calls: u64,
    pub before: u64,
}

pub const BUDGET_FACTS: Map<(String, String), BudgetFacts> = Map::new("budget-facts/");
pub const PACES: Map<String, Pace> = Map::new("pace/");

fn first(left: u64) -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(left),
    }
}

pub(crate) fn retire(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let mut left = limit.max(1);
    let mut gone = 0;
    for (key, _) in PROVIDER_ROUTES.range(ctx, &first(left))?.items {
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
    left = limit.max(1).saturating_sub(gone);
    if left > 0 {
        for (key, _) in BUDGET_FACTS.range(ctx, &first(left))?.items {
            BUDGET_FACTS.remove(ctx, &key);
            gone += 1;
        }
    }
    left = limit.max(1).saturating_sub(gone);
    if left > 0 {
        for (service, _) in PACES.range(ctx, &first(left))?.items {
            PACES.remove(ctx, &service);
            gone += 1;
        }
    }
    match gone {
        0 => Err(not_found(
            "no provider route, pool switch, preferred or passed service, budget fact or pace \
             is left",
        )),
        _ => Ok(()),
    }
}
