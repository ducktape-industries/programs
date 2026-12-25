//! Rows kept only until they go, a bounded page a call: an upgrade lets go of all but the routes,
//! which are their owners', and RetireRoutes, sent by the owner, of those too. RetireUnanswered lets
//! the old notice queue go; a watch its opening code kept a body for sends it, once.
use ::program::{Error, ExecCtx, HashKind, not_found};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use egress_contract as egress;
use identity_contract::AccountNumber;
use store::{Item, Kind, Map, Owned, Set};

use crate::state::{Streamed, Watching};
use crate::{PART, Wire, tools};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RouteService {
    pub service: String,
    pub wire: Wire,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Heartbeat {
    pub height: u64,
    pub time: u64,
    pub body: Option<String>,
}

pub const HEARTBEATS: Map<u64, Heartbeat> = Map::new("watch-heartbeat/");

pub(crate) fn with_kept_body(
    ctx: &ExecCtx,
    watch: u64,
    mut row: Watching,
) -> Result<Watching, Error> {
    let kept = HEARTBEATS.get(ctx, &watch)?;
    HEARTBEATS.remove(ctx, &watch);
    let text = kept.and_then(|kept| kept.body);
    let held = tools::held_for(row.thread, &row.call);
    if let (Some(text), Streamed::Egress(egress::Request::Http { body, .. })) =
        (text, &mut row.request)
    {
        *body = vec![ctx.blob_put_on(HashKind::Sha256, PART, text.into_bytes(), held)?];
    }
    Ok(row)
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Stage {
    Answers,
    LastAnswered,
    MessageWaits,
    Owed,
    Stalls,
    HandedOn,
    Floors,
    HeldTags,
    Bridged,
    Done,
}

pub const TAKEN_OVER: Item<(Stage, Option<Vec<u8>>)> = Item::new("taken-over");

pub(crate) const OF_ROUTES: &[&str] = &[
    PREFERRED_SERVICES.prefix(),
    PASSED.prefix(),
    MANAGED_SERVICES.prefix(),
    SHARED_SERVICES.prefix(),
    BUDGET_FACTS.prefix(),
    PACES.prefix(),
];

pub(crate) const OF_THE_NOTICE_QUEUE: &[&str] = &[
    QUEUED.prefix(),
    UNANSWERED.prefix(),
    UNANSWERED_CLOSED.prefix(),
    UNANSWERED_HELD.prefix(),
    UNANSWERED_UNHEARD.prefix(),
];

pub(crate) fn retire(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let limit = limit.max(1);
    let routes = PROVIDER_ROUTES.batch(ctx, None, limit)?.rows;
    for (key, _) in &routes {
        PROVIDER_ROUTES.remove(ctx, key);
    }
    let left = limit - routes.len() as u64;
    let rest = moves::take(ctx, OF_ROUTES, None, left).rows;
    match routes.is_empty() && rest.is_empty() {
        true => Err(not_found(
            "no provider route, pool switch, preferred or passed service, budget fact or pace \
             is left",
        )),
        false => Ok(()),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Unanswered {
    pub channel: String,
    pub thread: Option<u64>,
    pub text: String,
    pub held_by: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Closing {
    pub thread: u64,
    pub by: String,
    pub height: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Queued {
    pub channel: String,
    pub thread: Option<u64>,
    pub envelope: crate::Envelope,
    pub held_by: Option<u64>,
}

pub const UNANSWERED: Map<(AccountNumber, u64), Unanswered> = Map::new("unanswered/");
pub const UNANSWERED_HELD: Set<(u64, AccountNumber, u64)> = Set::new("unanswered-held/");
pub const UNANSWERED_UNHEARD: Set<(AccountNumber, u64)> = Set::new("unanswered-unheard/");
pub const UNANSWERED_CLOSED: Map<(AccountNumber, u64), Closing> = Map::new("unanswered-closed/");
pub const QUEUED: Map<(AccountNumber, u64), Queued> = Map::new("queued/");

pub(crate) fn retire_unanswered(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let gone = moves::take(ctx, OF_THE_NOTICE_QUEUE, None, limit.max(1)).rows;
    match gone.is_empty() {
        true => Err(not_found("no row of the retired notice queue is left")),
        false => Ok(()),
    }
}
