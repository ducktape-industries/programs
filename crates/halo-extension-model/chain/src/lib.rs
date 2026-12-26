//! Model's network pool: each account is sealed to a node. A call goes to the first unlimited account
//! in its provider's order, or the one whose limit ends soonest; an account another took over from
//! goes to the end of that order. Availability counts only unlimited accounts.
mod attempts;
mod hand;
mod lapses;
mod readings;
mod renewals;
mod status;
#[cfg(test)]
mod tests;
mod upgrade;
mod ways;

use ::program::kernel::{Range, error_from};
use ::program::requires::{Halo, Requires};
use ::program::schema::{Table, joined};
use ::program::tools::Tools;
use ::program::{
    Awaiting, Cause, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, already_exists,
    decoded, invalid, not_found, unauthorized, wrong_state,
};
use abi::role::halo::{Capability as Grant, MAX_PAGE};
pub use attempts::{ASSIGNMENTS, Assignment, AttemptState};
use attempts::{UNREACHED, UNSENT};
use awaits_contract::Several;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use contract::*;
pub use hand::WORKS;
use identity_contract::AsksAccount as _;
pub use lapses::{ACCESS, LAPSES, Lapse};
use model_wire::adapt::Provider;
use readings::EVIDENCE;
pub use readings::{CHECKS, Check};
pub use renewals::{RENEWALS, is_under_way};
use scheduler_contract::{Schedule, run_apart};
pub use status::{Generation, NUMBER, registered};
use status::{LABELS, LAST_NUMBER, number};
use std::collections::BTreeMap;
use store::glance::{Glance, GlanceMark};
use store::{Item, KeyCodec, Map, Set};

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Config {
    pub opener: Option<[u8; 32]>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SealedOpener {
    pub key: [u8; 32],
    pub sealed: Vec<u8>,
}

type Key = (String, String);

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Kept {
    node: Vec<u8>,
    base: String,
    kind: Kind,
    owner: u64,
    state: State,
}

impl Kept {
    pub fn owner(&self) -> u64 {
        self.owner
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn is_renewed(&self, lapse: Option<&Lapse>) -> bool {
        let is_current = match self.state {
            State::Ready => true,
            State::Lapsed(_) => lapse != Some(&Lapse::Account),
            State::Waiting | State::Failed(_) => false,
        };
        self.kind == Kind::Grant && is_current
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Before {
    node: Vec<u8>,
    base: String,
    kind: Kind,
    owner: Option<u64>,
    state: State,
}

pub const ACCOUNTS: Map<Key, Kept> = Map::new("held/");
pub const VERIFIED: Set<Key> = Set::new("verified/");
pub const ON_NODE: Set<(Vec<u8>, Key)> = Set::new("on/");
pub const SEALED: Map<Key, Vec<u8>> = Map::new("sealed/");
pub const WAITING: Set<(Vec<u8>, Key)> = Set::new("waiting/");
const CHECKED_FOR: Several = Several::new("added-by/", "added/");
const LIMITS: Map<Key, u64> = Map::new("limited/");
const REASONS: Map<Key, Limit> = Map::new("limit-reason/");
const WINDOWS: Map<Key, Window> = Map::new("window/");
const USED: Map<Key, u64> = Map::new("used/");
const UNHEARD: Set<Vec<u8>> = Set::new("unheard/");
const BEFORE: Map<Key, Before> = Map::new("account/");
const MEMBERS: Set<Vec<u8>> = Set::new("members/");
const USAGE: Map<Key, LastRead> = Map::new("usage/");
const COUNTS: Map<Key, Counts> = Map::new("counts/");
pub const USAGE_ASKED: Item<u64> = Item::new("usage-asked");
pub const OPENERS: Map<Vec<u8>, SealedOpener> = Map::new("opener/");
pub const OPENER: Item<[u8; 32]> = Item::new("opener-key");
const OWNERS: Item<ownership_contract::GroupId> = Item::new("owners");
const ORDER: Map<String, Vec<String>> = Map::new("order/");
pub const ARRIVED: Set<(String, u64)> = Set::new("arrived/");
pub const RETURNED: Set<(String, String, u64)> = Set::new("returned/");
pub const ARRIVED_FOR: Set<(String, u8, u64)> = Set::new("arrived_for/");
const RETURNED_FOR: Set<(String, u8, String, u64)> = Set::new("returned_for/");
const REQUIREMENTS: Map<u64, Capability> = Map::new("requirements/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct LastRead {
    reading: Reading,
    at: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Window {
    reported: u64,
    full_until: Option<u64>,
    pub answered_at: Option<u64>,
}

impl Window {
    fn of(ctx: &QueryCtx, key: &Key) -> Result<Self, Error> {
        if let Some(window) = WINDOWS.get(ctx, key)? {
            return Ok(window);
        }
        let mut window = Self::default();
        if let Some(last) = USAGE.get(ctx, key)? {
            window.read(&last, 0, ctx.env().time);
        }
        Ok(window)
    }

    fn read(&mut self, last: &LastRead, height: u64, now: u64) {
        self.reported = height;
        if self.answered_at.is_some_and(|at| at >= last.at) {
            return;
        }
        let Reading::Windows(windows) = &last.reading else {
            return;
        };
        if windows.iter().any(usage::account_wide) {
            self.full_until = usage::full_until(windows, now);
            self.answered_at = None;
        }
    }

    fn limit(&self, ctx: &QueryCtx, key: &Key) -> Result<Option<u64>, Error> {
        Ok(self.full_until.max(LIMITS.get(ctx, key)?))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct Counts {
    answered: u64,
    limited: u64,
}

pub struct Model;

const OWN: &[Table] = &[
    ACCOUNTS.table(),
    ON_NODE.table(),
    SEALED.table(),
    WAITING.table(),
    CHECKED_FOR.left.table(),
    CHECKED_FOR.waited.table(),
    LIMITS.table(),
    WINDOWS.table(),
    USED.table(),
    UNHEARD.table(),
    BEFORE.table(),
    MEMBERS.table(),
    USAGE.table(),
    COUNTS.table(),
    USAGE_ASKED.table(),
    OPENERS.table(),
    ORDER.table(),
    ARRIVED.table(),
    RETURNED.table(),
    LAST_NUMBER.table(),
    NUMBER.table(),
    VERIFIED.table(),
    LABELS.table(),
    ASSIGNMENTS.table(),
    EVIDENCE.table(),
    CHECKS.table(),
    REASONS.table(),
    ARRIVED_FOR.table(),
    RETURNED_FOR.table(),
    REQUIREMENTS.table(),
    OPENER.table(),
    OWNERS.table(),
    RENEWALS.table(),
    LAPSES.table(),
    ACCESS.table(),
    UNSENT.table(),
    UNREACHED.table(),
    WORKS.table(),
];

impl Program for Model {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[
            ::program::abi::role::OWNERSHIP,
            ::program::abi::role::SCHEDULER,
        ],
        halo: Some(Halo {
            grants: &[Grant::Http, Grant::Lane, Grant::Secrets, Grant::Submit],
            targets: &[],
            optional: &[Grant::Shell],
        }),
    };

    const TABLES: &'static [Table] = &joined::<
        { OWN.len() + halo_queue::TABLES.len() + moves::TABLES.len() },
    >(&[OWN, halo_queue::TABLES, moves::TABLES]);
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        open_lanes(ctx)
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        halo_queue::renamed(ctx, from, to)
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    ::program::answers!(Query);

    fn upgraded(ctx: &ExecCtx, from: ::program::BlobId) -> Result<(), Error> {
        moves::upgraded(ctx, crate::upgrade::MOVES, from);
        open_lanes(ctx)?;
        crate::upgrade::carry_on(ctx)
    }
}

::program::respond! {
    Model;
    Accounts(ctx, request) => accounts(ctx, &request.page),
    Status(ctx, request) => status::page(ctx, &request.page),
    Node(ctx, request) => on_node(ctx, &request.node, &request.page),
    Sealed(ctx, request) => sealed(ctx, &request.node, &request.page),
    Pending(ctx, request) => halo_queue::pending(ctx, &request.node, &request.page),
    Ready(ctx, request) => {
        let pool = destinations(ctx, &request.provider, Purpose::Route, None)?;
        Ok(pool.routable())
    },
    Availability(ctx, request) => {
        let pool = destinations(ctx, &request.provider, Purpose::Check(request.usage), None)?;
        Ok(pool.availability(ctx.env().height))
    },
    AvailabilityFor(ctx, request) => {
        let pool = destinations(
            ctx,
            &request.provider,
            Purpose::Check(request.usage),
            Some(request.capability),
        )?;
        Ok(pool.availability(ctx.env().height))
    },
    Delivering(ctx, request) => halo_queue::delivering(ctx, &request.requester, &request.delivery),
    DeliveringCalls(ctx, request) => {
        halo_queue::open_calls(ctx, &request.requester, &request.delivery, &request.page)
    },
    Call(ctx, request) => halo_queue::row(ctx, request.id),
    Usage(ctx, request) => usage_of(ctx, &request.page),
    Limits(ctx, request) => limits_of(ctx, &request.page),
    Unreached(ctx, request) => unreached_of(ctx, &request.page),
    Answerers(ctx, request) => answerers(ctx, &request.page),
    Opener(ctx, _) => opener_key(ctx),
    Order(ctx, request) => Ok(names(&ordered(ctx, &request.provider)?)),
    Owners(ctx, _) => ownership_contract::network_owners_or(ctx, &OWNERS),
    Calls(ctx, request) => halo_queue::pending_calls(ctx, &request.node, &request.page),
    Queued(ctx, request) => halo_queue::queued(ctx, &request.page),
    Ways(ctx, request) => ways::ways(ctx, &[], &request.page),
    WaysIn(ctx, request) => ways::ways(ctx, &request.languages, &request.page),
    LinkGlances(ctx, ask::LinkGlances(asked)) => {
        store::glance::answer(ctx, asked, |path| glance(ctx, path))
    },
    SignIn(_ctx, request) => Ok(ways::opening(
        &request.provider,
        &request.way,
        &request.challenge,
        &request.state,
    )),
    WaysHanded(ctx, request) => ways::ways_handed(ctx, &request.languages, &request.page),
}

impl Awaiting for Model {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        for id in calls_named(&op) {
            halo_queue::untimed(&ctx, id).await?;
        }
        match op {
            Op::Add {
                node,
                name,
                base,
                kind,
                sealed,
            } => {
                let one = Addition {
                    name,
                    base: base.clone(),
                    kind,
                    sealed,
                    allow_failure: false,
                };
                register(&ctx, node, [one], Existing::Replace)?;
                unroutable(&ctx, provider_of(&base)?).await
            }
            Op::Register {
                node,
                name,
                base,
                kind,
                sealed,
                label,
            } => {
                let addition = Addition {
                    name,
                    base,
                    kind,
                    sealed,
                    allow_failure: false,
                };
                register(&ctx, node, [addition], Existing::Reject(&label)).map(drop)
            }
            Op::Label { account, label } => status::rename(&ctx, account, &label),
            Op::OpenLanes => open_lanes(&ctx),
            Op::AddMany { node, accounts } => {
                let results = register(&ctx, node, accounts, Existing::Keep)?;
                ctx.set_return_data(abi::encode(&results));
                Ok(())
            }
            Op::Remove { provider, name } => {
                remove(&ctx, (provider.clone(), name))?;
                unroutable(&ctx, &provider).await
            }
            Op::Account {
                provider,
                name,
                state,
            } => {
                let key = (provider, name);
                became(
                    &ctx,
                    registered(&key, None),
                    state,
                    CredentialCheck::Unnumbered,
                )?;
                unroutable(&ctx, &key.0).await
            }
            Op::Checked(reports) => {
                let providers = (reports.iter())
                    .map(|(account, _)| account.provider.clone())
                    .collect();
                checked_accounts(&ctx, reports)?;
                unroutable_each(&ctx, providers).await
            }
            Op::Request {
                provider,
                prefer: _,
                head,
                body,
                delivery,
                wait: _,
            } => requested(&ctx, provider, None, head, body, delivery).await,
            Op::RequestFor {
                provider,
                capability,
                head,
                body,
                delivery,
            } => requested(&ctx, provider, Some(capability), head, body, delivery).await,
            Op::Report { attempt, report } => attempts::report(&ctx, attempt, report).await,
            Op::Measured(readings) => {
                let providers = (readings.iter())
                    .map(|read| read.account.provider.clone())
                    .collect();
                readings::measured(&ctx, readings)?;
                unroutable_each(&ctx, providers).await
            }
            Op::Answer { id, .. }
            | Op::End { id, .. }
            | Op::Limited { id, .. }
            | Op::Refused { id, .. }
                if attempts::numbered(&ctx, id)? || halo_queue::left(&ctx, id)? =>
            {
                Ok(())
            }
            Op::Answer {
                id,
                answer: Answer::Lost(_),
            }
            | Op::End {
                id,
                end: End::Lost(_),
                ..
            } if !halo_queue::delivered(&ctx, id)? => returned_undelivered(&ctx, id).await,
            Op::Answer { id, answer } => {
                halo_queue::answer(&ctx, id, answer).await?;
                REQUIREMENTS.remove(&ctx, &id);
                Ok(())
            }
            Op::Events(events) => match still_its(&ctx, events)? {
                Some(events) => halo_queue::events(&ctx, events, |id| Op::Expire { id }).await,
                None => Ok(()),
            },
            Op::End { id, events, end } => {
                halo_queue::end(&ctx, id, events, end).await?;
                if halo_queue::call_of(&ctx, id)?.is_none() {
                    REQUIREMENTS.remove(&ctx, &id);
                }
                Ok(())
            }
            Op::Limited { id, .. } => limited(&ctx, id, this_nodes_call(&ctx, id)?).await,
            Op::Expire { .. } => Ok(()),
            Op::Refused { id, why } => refused(&ctx, id, this_nodes_call(&ctx, id)?, why).await,
            Op::Serving => Err(invalid(
                "Serving is retired: model passes no node over, so no node serves again",
            )),
            Op::CarryOn => crate::upgrade::carry_on(&ctx),
            Op::Migrate { limit } => migrate(&ctx, limit),
            Op::AskUsage => readings::request_all(&ctx),
            Op::Usage(read) => usage_heard(&ctx, read).await,
            Op::Withdraw { delivery } => withdrawn(&ctx, delivery).await,
            Op::Rejoin { delivery } => halo_queue::rejoin(&ctx, &delivery).map(drop),
            Op::Lost { node, limit } => lost(&ctx, node, limit).await,
            Op::Hear => {
                let lost = Op::Lost {
                    node: Vec::new(),
                    limit: 0,
                };
                halo_queue::hear_lost(&ctx, &lost)
            }
            Op::Opener { node, key, sealed } => opener(&ctx, node, key, sealed),
            Op::Order { provider, name, at } => reorder(&ctx, (provider, name), at),
            Op::Ahead { provider, name, of } => ahead(&ctx, (provider, name), &of),
            Op::SetOwners { .. } => Err(Error::new(
                ::program::code::UNSUPPORTED,
                "model refuses SetOwners: the validators' vote names the group that owns the network with ownership's NameOwners",
            )),
            Op::Unroutable { provider } => unroutable(&ctx, &provider).await,
            Op::Renews { .. } => Ok(()),
            Op::Holds {
                account,
                ends,
                renews_at,
            } => renewals::said(&ctx, account, ends, renews_at).await,
            Op::Renew { account, at } => renewals::due(&ctx, account, at),
            Op::Lapsed { account, why } => renewals::refused(&ctx, account, why).await,
            Op::Hand {
                owner,
                work,
                delivery,
            } => hand::over(&ctx, owner, work, delivery).await,
        }
    }
}

pub fn config(ctx: &QueryCtx) -> Result<Config, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = programs_contract::Query::Program(ctx.env().program.clone());
    match ctx.query::<programs_contract::Query, programs_contract::Reply>(programs, &asked)? {
        programs_contract::Reply::Program {
            entry: Some(entry), ..
        } if !entry.params.is_empty() => decoded(PROGRAM, "Config", &entry.params),
        programs_contract::Reply::Program { .. } => Ok(Config::default()),
        _ => Err(wrong_state("programs answered Program with another reply")),
    }
}

pub fn opener_key(ctx: &QueryCtx) -> Result<Option<[u8; 32]>, Error> {
    match config(ctx)?.opener {
        Some(voted) => Ok(Some(voted)),
        None => OPENER.get(ctx),
    }
}

fn undrawn(ctx: &QueryCtx) -> Result<bool, Error> {
    if config(ctx)?.opener.is_some() {
        return Ok(false);
    }
    let Some(drawn) = OPENER.get(ctx)? else {
        return Ok(true);
    };
    for (node, row) in OPENERS.all(ctx)? {
        let held = row.key == drawn && halo_queue::placed_on(ctx, &node)?.is_some();
        if held {
            return Ok(false);
        }
    }
    Ok(true)
}

fn opener(ctx: &ExecCtx, node: Vec<u8>, key: [u8; 32], sealed: Vec<u8>) -> Result<(), Error> {
    let signer = ctx.env().signer()?;
    let draws = signer.as_slice() == node.as_slice() && undrawn(ctx)?;
    let named = match draws {
        true => key,
        false => opener_key(ctx)?.ok_or_else(|| {
            wrong_state("no opener key is drawn yet: the first node model runs on draws it")
        })?,
    };
    if key != named {
        return Err(wrong_state(format!(
            "the opener key is {} now, not {}",
            abi::hex(&named),
            abi::hex(&key)
        )));
    }
    if sealed.is_empty() {
        return Err(invalid("the opener's secret comes sealed to the node"));
    }
    if halo_queue::placed_on(ctx, &node)?.is_none() {
        return Err(wrong_state(format!(
            "model is not placed on node {}: only a node it runs on holds the opener",
            abi::hex(&node)
        )));
    }
    let from_a_model_node =
        signer.as_slice() != node.as_slice() && halo_queue::placed_on(ctx, &signer)?.is_some();
    let its_owner = ctx.sender_account().ok() == Some(halo_queue::owner_of(ctx, &node)?);
    let may_give = draws || from_a_model_node || its_owner;
    if !may_give {
        return Err(unauthorized(format!(
            "only another node model is placed on, or node {}'s owner, gives it the opener",
            abi::hex(&node)
        )));
    }
    if draws {
        OPENER.put(ctx, &key);
    }
    OPENERS.put(ctx, &node, &SealedOpener { key, sealed });
    Ok(())
}

fn calls_named(op: &Op) -> Vec<u64> {
    match op {
        Op::Answer { id, .. }
        | Op::End { id, .. }
        | Op::Limited { id, .. }
        | Op::Refused { id, .. }
        | Op::Expire { id } => vec![*id],
        Op::Events(events) => events.iter().map(|event| event.id).collect(),
        _ => Vec::new(),
    }
}

fn still_its(ctx: &ExecCtx, events: Vec<Event>) -> Result<Option<Vec<Event>>, Error> {
    let sent = events.len();
    let mut kept = Vec::with_capacity(sent);
    for event in events {
        if !attempts::numbered(ctx, event.id)? && !halo_queue::left(ctx, event.id)? {
            kept.push(event);
        }
    }
    Ok((sent == 0 || !kept.is_empty()).then_some(kept))
}

fn open_lanes(ctx: &ExecCtx) -> Result<(), Error> {
    let program = ctx.env().program.clone();
    for lane in contract::lanes(&program) {
        halo_contract::open_lane(ctx, &lane, halo_contract::Class::Client)?;
    }
    Ok(())
}

fn provider_of(base: &str) -> Result<&'static str, Error> {
    handed::provider_of(base).ok_or_else(|| {
        let hosts = [Provider::hosts(), vec![handed::BASE]].concat().join(", ");
        invalid(format!(
            "{base} is no provider's: an account calls one of {hosts}"
        ))
    })
}

#[derive(Clone, Copy)]
enum Existing<'a> {
    Replace,
    Keep,
    Reject(&'a str),
}

fn register(
    ctx: &ExecCtx,
    node: Vec<u8>,
    accounts: impl IntoIterator<Item = Addition>,
    existing: Existing<'_>,
) -> Result<Vec<Registration>, Error> {
    if halo_queue::placed_on(ctx, &node)?.is_none() {
        return Err(wrong_state(format!(
            "model is not placed on node {}: an account is added to a node that runs it",
            abi::hex(&node)
        )));
    }
    let sender = ctx.sender_account()?;
    let mut orders = BTreeMap::new();
    let mut results = Vec::new();
    let mut added = Vec::new();
    for account in accounts {
        let provider = match account_provider(&account) {
            Ok(provider) => provider,
            Err(error) => {
                results.push(rejection(account.allow_failure, error)?);
                continue;
            }
        };
        let key = (provider.to_owned(), account.name);
        match ACCOUNTS.get(ctx, &key)? {
            Some(kept) if kept.owner != sender => {
                let error = already_exists(format!(
                    "{} account {} is account {}'s: it adds it again or removes it",
                    key.0, key.1, kept.owner
                ));
                results.push(rejection(account.allow_failure, error)?);
                continue;
            }
            Some(_) if matches!(existing, Existing::Reject(_)) => {
                return Err(already_exists(format!(
                    "{} account {} already exists",
                    key.0, key.1
                )));
            }
            Some(_) if matches!(existing, Existing::Keep) => {
                results.push(Registration::Kept);
                continue;
            }
            Some(kept) => {
                let before = registered(&key, number(ctx, &key)?);
                unchecked(ctx, &before, "added again")?;
                CHECKS.remove(ctx, &(kept.node.clone(), key.clone()));
                ON_NODE.remove(ctx, &(kept.node.clone(), key.clone()));
                WAITING.remove(ctx, &(kept.node, key.clone()));
            }
            None => {
                let order = match orders.entry(provider) {
                    std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        entry.insert(names(&ordered(ctx, provider)?))
                    }
                };
                if order.len() >= MAX_PAGE as usize {
                    let error = wrong_state(format!(
                        "{provider} holds {MAX_PAGE} accounts, the one page a call's pick reads"
                    ));
                    results.push(rejection(account.allow_failure, error)?);
                    continue;
                }
                order.push(key.1.clone());
            }
        }
        let kept = Kept {
            node: node.clone(),
            base: account.base,
            kind: account.kind,
            owner: sender,
            state: State::Waiting,
        };
        ACCOUNTS.put(ctx, &key, &kept);
        ON_NODE.insert(ctx, &(node.clone(), key.clone()));
        SEALED.put(ctx, &key, &account.sealed);
        WAITING.insert(ctx, &(node.clone(), key.clone()));
        RENEWALS.remove(ctx, &key);
        LAPSES.remove(ctx, &key);
        ACCESS.remove(ctx, &key);
        LIMITS.remove(ctx, &key);
        REASONS.remove(ctx, &key);
        UNREACHED.remove(ctx, &key);
        WINDOWS.remove(ctx, &key);
        USAGE.remove(ctx, &key);
        VERIFIED.remove(ctx, &key);
        EVIDENCE.remove(ctx, &key);
        added.push(status::added(ctx, &key, existing)?);
        results.push(Registration::Added);
    }
    for (provider, order) in orders {
        put_order(ctx, provider, &order);
    }
    CHECKED_FOR.ending(ctx, &added, None)?;
    Ok(results)
}

fn unchecked(ctx: &ExecCtx, account: &Registered, how: &str) -> Result<(), Error> {
    let Registered { provider, name, .. } = account;
    let said = format!("{provider} account {name} was {how} before its node said it ready");
    let outcome = awaits_contract::WorkEnd::withdrawn(said);
    CHECKED_FOR.over(ctx, account, outcome)?;
    Ok(())
}

fn never_checked(ctx: &ExecCtx, node: &Vec<u8>) -> Result<bool, Error> {
    let mut waited_for = false;
    for (_, key) in WAITING.scan(ctx, WAITING.prefix_of(node))? {
        let account = registered(&key, number(ctx, &key)?);
        let said = format!(
            "{} account {} was not checked: its node holds model's placement no more",
            key.0, key.1
        );
        waited_for |= CHECKED_FOR.over(ctx, &account, awaits_contract::WorkEnd::failed(said))?;
    }
    Ok(waited_for)
}

fn rejection(allow_failure: bool, error: Error) -> Result<Registration, Error> {
    if allow_failure {
        return Ok(Registration::Rejected(error.message));
    }
    Err(error)
}

fn account_provider(account: &Addition) -> Result<&'static str, Error> {
    if account.name.is_empty() {
        return Err(invalid("an account names itself"));
    }
    if account.sealed.is_empty() {
        return Err(invalid("an account comes sealed to the node that holds it"));
    }
    provider_of(&account.base)
}

fn remove(ctx: &ExecCtx, key: Key) -> Result<(), Error> {
    let kept = ACCOUNTS
        .get(ctx, &key)?
        .ok_or_else(|| status::unknown(&key))?;
    if ctx.sender_account()? != kept.owner {
        return Err(unauthorized(format!(
            "{} account {} is removed by account {}, which added it. {}",
            key.0,
            key.1,
            kept.owner,
            ctx.ask_account_to_sign(kept.owner, "this op")?
        )));
    }
    let_go(ctx, key, kept)
}

/// Google lets no login it gave another program answer turns on a plan, so the accounts an earlier
/// build signed in that way go, and the node that kept each forgets it as it does a removed one. The
/// calls that waited for one go on to another account, or end where none is left.
pub(crate) fn google_logins_gone(ctx: &ExecCtx) -> Result<Option<Vec<u8>>, Error> {
    let provider = Provider::Google.word();
    let mut logins = ordered(ctx, provider)?;
    logins.retain(|(_, kept)| kept.kind == Kind::Grant);
    if logins.is_empty() {
        return Ok(None);
    }
    for (key, kept) in logins {
        let_go(ctx, key, kept)?;
    }
    let sweep = Op::Unroutable {
        provider: provider.to_owned(),
    };
    run_apart(ctx, ctx.env().program.clone(), abi::encode(&sweep));
    Ok(None)
}

fn let_go(ctx: &ExecCtx, key: Key, kept: Kept) -> Result<(), Error> {
    let before = registered(&key, number(ctx, &key)?);
    unchecked(ctx, &before, "removed")?;
    ACCOUNTS.remove(ctx, &key);
    RENEWALS.remove(ctx, &key);
    LAPSES.remove(ctx, &key);
    ACCESS.remove(ctx, &key);
    NUMBER.remove(ctx, &key);
    VERIFIED.remove(ctx, &key);
    LABELS.remove(ctx, &key);
    CHECKS.remove(ctx, &(kept.node.clone(), key.clone()));
    EVIDENCE.remove(ctx, &key);
    ON_NODE.remove(ctx, &(kept.node.clone(), key.clone()));
    SEALED.remove(ctx, &key);
    WAITING.remove(ctx, &(kept.node, key.clone()));
    LIMITS.remove(ctx, &key);
    REASONS.remove(ctx, &key);
    UNREACHED.remove(ctx, &key);
    WINDOWS.remove(ctx, &key);
    USED.remove(ctx, &key);
    USAGE.remove(ctx, &key);
    COUNTS.remove(ctx, &key);
    let order = names(&ordered(ctx, &key.0)?);
    put_order(ctx, &key.0, &order);
    Ok(())
}

fn may_order(ctx: &ExecCtx, key: &Key) -> Result<(), Error> {
    if ACCOUNTS.get(ctx, key)?.is_none() {
        return Err(status::unknown(key));
    }
    let Some(group) = ownership_contract::network_owners_or(ctx, &OWNERS)? else {
        return Err(wrong_state(
            "no owners group is named: ownership's NameOwners names the network's, whose members order model's accounts",
        ));
    };
    let sender = ctx.sender_account()?;
    if !ownership_contract::acts_for(ctx, &ownership_contract::Party::Group(group), sender)? {
        return Err(unauthorized(format!(
            "{} account {} is moved by a member of owners group {group} alone. {}",
            key.0,
            key.1,
            ownership_contract::signer::asked_of_a_member(ctx, group, "this op")?
        )));
    }
    Ok(())
}

fn ahead(ctx: &ExecCtx, key: Key, of: &str) -> Result<(), Error> {
    may_order(ctx, &key)?;
    let (provider, name) = key;
    let mut order = names(&ordered(ctx, &provider)?);
    let place = |of: &str| {
        let found = order.iter().position(|held| held == of);
        found.ok_or_else(|| status::unknown(&(provider.clone(), of.to_owned())))
    };
    let (from, before) = (place(&name)?, place(of)?);
    if from <= before {
        return Ok(());
    }
    let moved = order.remove(from);
    order.insert(before, moved);
    put_order(ctx, &provider, &order);
    Ok(())
}

fn reorder(ctx: &ExecCtx, key: Key, at: u64) -> Result<(), Error> {
    may_order(ctx, &key)?;
    let mut order = names(&ordered(ctx, &key.0)?);
    order.retain(|name| *name != key.1);
    let at = usize::try_from(at).map_or(order.len(), |at| at.min(order.len()));
    order.insert(at, key.1);
    put_order(ctx, &key.0, &order);
    Ok(())
}

fn one_page<T>(entries: &[T]) -> Result<(), Error> {
    if entries.len() > MAX_PAGE as usize {
        return Err(invalid(format!(
            "a node reports at most {MAX_PAGE} entries at once"
        )));
    }
    Ok(())
}

fn checked_accounts(ctx: &ExecCtx, reports: Vec<(Registered, State)>) -> Result<(), Error> {
    one_page(&reports)?;
    for (account, state) in reports {
        became(ctx, account, state, CredentialCheck::Matched)?;
    }
    Ok(())
}

enum CredentialCheck {
    Matched,
    Unnumbered,
}

fn became(
    ctx: &ExecCtx,
    account: Registered,
    state: State,
    check: CredentialCheck,
) -> Result<(), Error> {
    let key = account.key();
    if number(ctx, &key)? != account.number {
        return Ok(());
    }
    let Some(mut kept) = ACCOUNTS.get(ctx, &key)? else {
        return Ok(());
    };
    if ctx.env().signer()? != kept.node {
        return Err(unauthorized(format!(
            "{} account {} is said of by its node alone",
            key.0, key.1
        )));
    }
    let said_by_the_node = matches!(state, State::Ready | State::Failed(_));
    if !said_by_the_node {
        return Err(invalid(
            "a node says an account ready or failed; one its provider refuses lapses by Refused, which hands its call on",
        ));
    }
    let accepts = matches!(kept.state, State::Waiting | State::Ready);
    if !accepts {
        return Ok(());
    }
    match check {
        CredentialCheck::Unnumbered if VERIFIED.has(ctx, &key) => return Ok(()),
        CredentialCheck::Unnumbered => (),
        CredentialCheck::Matched if state == State::Ready => VERIFIED.insert(ctx, &key),
        CredentialCheck::Matched => VERIFIED.remove(ctx, &key),
    }
    SEALED.remove(ctx, &key);
    WAITING.remove(ctx, &(kept.node.clone(), key.clone()));
    let first_ready = !matches!(kept.state, State::Ready) || EVIDENCE.get(ctx, &key)?.is_none();
    let Registered { provider, name, .. } = &account;
    let outcome = match &state {
        State::Failed(why) => {
            awaits_contract::WorkEnd::failed(format!("{provider} account {name} failed: {why}"))
        }
        _ => awaits_contract::WorkEnd::done(format!("{provider} account {name} is ready")),
    };
    CHECKED_FOR.over(ctx, &account, outcome)?;
    kept.state = state;
    ACCOUNTS.put(ctx, &key, &kept);
    if kept.state != State::Ready {
        CHECKS.remove(ctx, &(kept.node, key));
    } else if first_ready {
        readings::request(ctx, &key, &kept)?;
    }
    Ok(())
}

pub(crate) fn accounts_moved(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let batch = BEFORE.batch(ctx, after.as_deref(), limit)?;
    for (old, kept) in batch.rows {
        match moved_into_the_pool(ctx, old, kept) {
            Err(error) if error.code == ::program::code::ALREADY_EXISTS => {}
            moved => moved?,
        }
    }
    Ok(batch.next)
}

fn migrate(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let page = PageRequest {
        after: None,
        limit: Some(limit.clamp(1, u64::from(MAX_PAGE))),
    };
    let before = BEFORE.range(ctx, &page)?.items;
    let moved = before.len() as u64;
    for (old, kept) in before {
        moved_into_the_pool(ctx, old, kept)?;
    }
    let room = u64::from(MAX_PAGE).saturating_sub(moved);
    let left = PageRequest {
        after: None,
        limit: Some(room),
    };
    let switches = match room {
        0 => Vec::new(),
        _ => MEMBERS.range(ctx, &left)?.items,
    };
    let cleared = switches.len() as u64;
    for node in switches {
        MEMBERS.remove(ctx, &node);
    }
    let room_for_last_picks = room.saturating_sub(cleared);
    let last_picks = match room_for_last_picks {
        0 => Vec::new(),
        _ => {
            let last_picks_page = PageRequest {
                after: None,
                limit: Some(room_for_last_picks),
            };
            USED.range(ctx, &last_picks_page)?.items
        }
    };
    let let_go = last_picks.len() as u64;
    for (key, _) in last_picks {
        USED.remove(ctx, &key);
    }
    let room_for_passed_over = room_for_last_picks.saturating_sub(let_go);
    let passed_over = match room_for_passed_over {
        0 => Vec::new(),
        _ => {
            let passed_over_page = PageRequest {
                after: None,
                limit: Some(room_for_passed_over),
            };
            UNHEARD.range(ctx, &passed_over_page)?.items
        }
    };
    let forgotten = passed_over.len() as u64;
    for node in passed_over {
        UNHEARD.remove(ctx, &node);
    }
    if moved + cleared + let_go + forgotten == 0 {
        return Err(not_found("no account is left to move into the pool"));
    }
    Ok(())
}

fn moved_into_the_pool(ctx: &ExecCtx, old: Key, before: Before) -> Result<(), Error> {
    let key = (provider_of(&before.base)?.to_owned(), old.1.clone());
    if ACCOUNTS.get(ctx, &key)?.is_some() {
        return Err(already_exists(format!(
            "{} account {} would move to {} account {}, which is another's: one of them is removed first",
            old.0, old.1, key.0, key.1
        )));
    }
    let named_for = (old.0.split_once('.')).and_then(|(_, whose)| whose.parse::<u64>().ok());
    let owner = match (before.owner, named_for) {
        (Some(adder), _) => adder,
        (None, Some(whose)) => whose,
        (None, None) => halo_queue::owner_of(ctx, &before.node)?,
    };
    let kept = Kept {
        node: before.node,
        base: before.base,
        kind: before.kind,
        owner,
        state: before.state,
    };
    BEFORE.remove(ctx, &old);
    ACCOUNTS.put(ctx, &key, &kept);
    let on = |key: &Key| (kept.node.clone(), key.clone());
    if ON_NODE.has(ctx, &on(&old)) {
        ON_NODE.remove(ctx, &on(&old));
        ON_NODE.insert(ctx, &on(&key));
    }
    if WAITING.has(ctx, &on(&old)) {
        WAITING.remove(ctx, &on(&old));
        WAITING.insert(ctx, &on(&key));
    }
    if let Some(sealed) = SEALED.get(ctx, &old)? {
        SEALED.remove(ctx, &old);
        SEALED.put(ctx, &key, &sealed);
    }
    if let Some(until) = LIMITS.get(ctx, &old)? {
        LIMITS.remove(ctx, &old);
        LIMITS.put(ctx, &key, &until);
    }
    if let Some(reason) = REASONS.get(ctx, &old)? {
        REASONS.remove(ctx, &old);
        REASONS.put(ctx, &key, &reason);
    }
    USED.remove(ctx, &old);
    Ok(())
}

fn ordered(ctx: &QueryCtx, provider: &str) -> Result<Vec<(Key, Kept)>, Error> {
    let provider = provider.to_owned();
    let range = ACCOUNTS.prefix_of(&provider);
    let mut held = ACCOUNTS.scan(ctx, range.limit(u64::from(MAX_PAGE)))?;
    let order = ORDER.get(ctx, &provider)?.unwrap_or_default();
    let place = |name: &String| order.iter().position(|listed| listed == name);
    held.sort_by_key(|(key, _)| place(&key.1).unwrap_or(order.len()));
    Ok(held)
}

fn names(held: &[(Key, Kept)]) -> Vec<String> {
    held.iter().map(|(key, _)| key.1.clone()).collect()
}

fn put_order(ctx: &ExecCtx, provider: &str, order: &[String]) {
    let provider = provider.to_owned();
    if order.is_empty() {
        ORDER.remove(ctx, &provider);
    } else {
        ORDER.put(ctx, &provider, &order.to_vec());
    }
}

type Destination = (Key, Vec<u8>);

enum Purpose<'a> {
    Route,
    HandOn(&'a str),
    Check(UsageCheck),
    Hand(u64),
}

impl Purpose<'_> {
    fn wants(&self, provider: &str, key: &Key, kept: &Kept) -> bool {
        let is_handed = provider == handed::PROVIDER;
        match self {
            Purpose::Hand(owner) => is_handed && kept.owner == *owner,
            Purpose::HandOn(passing) => !is_handed && *passing != key.1,
            Purpose::Route | Purpose::Check(_) => !is_handed,
        }
    }
}

#[derive(Default)]
struct Destinations {
    unlimited: Vec<Destination>,
    passed_over: Vec<String>,
    count: u64,
    soonest: Option<(u64, Destination)>,
    waiting: bool,
    checking: bool,
    needs_usage: bool,
    unavailable: Option<String>,
    registered: bool,
}

impl Destinations {
    fn routable(&self) -> u64 {
        self.count.max(u64::from(self.soonest.is_some()))
    }

    fn takes_calls(&self) -> bool {
        self.registered
    }

    fn availability(self, after: u64) -> Availability {
        if self.count != 0 {
            return Availability::Available(self.count);
        }
        if self.waiting {
            return Availability::Waiting { after };
        }
        if self.needs_usage {
            return Availability::NeedsUsage { after };
        }
        if let Some((reset, _)) = self.soonest {
            let until = (reset != u64::MAX).then_some(reset);
            return Availability::Limited { until };
        }
        match self.unavailable {
            Some(why) => Availability::Unavailable(why),
            None => Availability::Missing,
        }
    }

    fn login(
        &mut self,
        ctx: &QueryCtx,
        key: &Key,
        window: &Window,
        check: UsageCheck,
        limited: bool,
    ) -> Result<bool, Error> {
        let fresh = match check {
            UsageCheck::Known => true,
            UsageCheck::Refresh => false,
            UsageCheck::After(height) => window.reported > height,
        };
        if !fresh {
            self.needs_usage = true;
            return Ok(false);
        }
        if limited {
            return Ok(true);
        }
        let Some(last) = USAGE.get(ctx, key)? else {
            self.needs_usage = true;
            return Ok(false);
        };
        let why = match last.reading {
            Reading::Unread(why) => why,
            Reading::Windows(windows) if windows.is_empty() => {
                "No usage windows were returned.".into()
            }
            Reading::Windows(_) => return Ok(true),
        };
        self.unavailable.get_or_insert(why);
        Ok(false)
    }

    fn pass_over(&mut self, key: &Key) {
        if self.unlimited.is_empty() {
            self.passed_over.push(key.1.clone());
        }
    }

    fn include(&mut self, destination: Destination, limit: Option<u64>) {
        let Some(until) = limit else {
            self.unlimited.push(destination);
            self.count += 1;
            return;
        };
        self.pass_over(&destination.0);
        let earlier = self.soonest.as_ref().is_none_or(|(best, _)| until < *best);
        if earlier {
            self.soonest = Some((until, destination));
        }
    }

    fn taken(&self) -> Option<Destination> {
        let soonest = self.soonest.as_ref().map(|(_, seat)| seat);
        self.unlimited.first().or(soonest).cloned()
    }

    fn another(&self, passed: &[String]) -> Option<Destination> {
        let mut unlimited = self.unlimited.iter();
        unlimited.find(|(key, _)| !passed.contains(&key.1)).cloned()
    }
}

fn supports(provider: &str, need: Option<Capability>) -> bool {
    match need {
        None => true,
        Some(Capability::Image) => Provider::named(provider).is_some_and(Provider::draws_images),
    }
}

fn destinations(
    ctx: &QueryCtx,
    provider: &str,
    purpose: Purpose<'_>,
    need: Option<Capability>,
) -> Result<Destinations, Error> {
    let mut pool = Destinations::default();
    let mut runs_model: BTreeMap<Vec<u8>, bool> = BTreeMap::new();
    for (key, kept) in ordered(ctx, provider)? {
        if !purpose.wants(provider, &key, &kept) {
            continue;
        }
        if !supports(provider, need) {
            pool.unavailable
                .get_or_insert_with(|| none_ready_for(provider, need));
            continue;
        }
        pool.registered = true;
        let runs = match runs_model.get(&kept.node) {
            Some(runs) => *runs,
            None => {
                let runs = halo_queue::placed_on(ctx, &kept.node)?.is_some();
                runs_model.insert(kept.node.clone(), runs);
                runs
            }
        };
        if !runs {
            pool.unavailable
                .get_or_insert_with(|| format!("The node holding {} no longer runs model", key.1));
            pool.pass_over(&key);
            continue;
        }
        let awaits_its_renewal = lapses::awaits_its_renewal(ctx, &key)?;
        match kept.state {
            State::Lapsed(_) if awaits_its_renewal => {
                pool.waiting = true;
                pool.checking = true;
            }
            State::Failed(why) | State::Lapsed(why) => {
                pool.unavailable.get_or_insert(why);
                pool.pass_over(&key);
            }
            State::Waiting => pool.waiting = true,
            State::Ready if !VERIFIED.has(ctx, &key) => {
                pool.waiting = true;
                pool.checking = true;
            }
            State::Ready => {
                let window = Window::of(ctx, &key)?;
                let limit = window
                    .limit(ctx, &key)?
                    .filter(|until| *until > ctx.env().time);
                let usable = match (&purpose, kept.kind) {
                    (Purpose::Check(check), Kind::Grant) => {
                        pool.login(ctx, &key, &window, *check, limit.is_some())?
                    }
                    _ => true,
                };
                if !usable {
                    continue;
                }
                pool.include((key, kept.node), limit);
            }
        }
    }
    Ok(pool)
}

fn routed(ctx: &ExecCtx, provider: &str, need: Option<Capability>) -> Result<Destinations, Error> {
    let pool = destinations(ctx, provider, Purpose::Route, need)?;
    let another_takes_over = !pool.unlimited.is_empty() && !pool.passed_over.is_empty();
    if another_takes_over {
        let held = names(&ordered(ctx, provider)?);
        let is_passed_over = |name: &String| pool.passed_over.contains(name);
        let (last, mut order): (Vec<_>, Vec<_>) = held.into_iter().partition(is_passed_over);
        order.extend(last);
        put_order(ctx, provider, &order);
    }
    Ok(pool)
}

fn none_ready_for(provider: &str, need: Option<Capability>) -> String {
    match need {
        _ if provider == handed::PROVIDER => handed::NO_TURNS.to_owned(),
        None => format!("no ready {provider} account is held by a node model is placed on"),
        Some(Capability::Image) => format!(
            "no ready {provider} account supports image generation on a node model is placed on"
        ),
    }
}

fn none_other_for(provider: &str, need: Option<Capability>, limited: bool) -> String {
    match (need, limited) {
        (None, true) => format!("{LIMITED}: no other {provider} account is unlimited"),
        (None, false) => {
            format!("no other ready {provider} account is on a node model is placed on")
        }
        (Some(Capability::Image), true) => {
            format!("{LIMITED}: no other image-capable {provider} account is unlimited")
        }
        (Some(Capability::Image), false) => format!(
            "no other ready {provider} account supports image generation on a node model is placed on"
        ),
    }
}

fn another_may_take(
    ctx: &QueryCtx,
    provider: &str,
    passing: &str,
    need: Option<Capability>,
) -> Result<bool, Error> {
    let others = destinations(ctx, provider, Purpose::HandOn(passing), need)?;
    Ok(!others.unlimited.is_empty() || others.checking)
}

async fn requested(
    ctx: &Ctx,
    provider: String,
    need: Option<Capability>,
    head: Head,
    body: Vec<abi::BlobId>,
    delivery: Delivery,
) -> Result<(), Error> {
    let pool = routed(ctx, &provider, need)?;
    if !pool.takes_calls() {
        return Err(not_found(none_ready_for(&provider, need)));
    }
    let ask = Ask {
        account: String::new(),
        provider: provider.clone(),
        head,
        body,
    };
    let queued = halo_queue::Queue {
        ask: abi::encode(&ask),
        delivery,
        wait: None,
        unclaimed: None,
    };
    let id = halo_queue::queue(ctx, queued, |id| Op::Expire { id }).await?;
    if let Some(capability) = need {
        REQUIREMENTS.put(ctx, &id, &capability);
    }
    match pool.taken() {
        Some(destination) => assigned(ctx, id, ask, destination).await,
        None => {
            enqueue_arrived(ctx, provider, need, id);
            Ok(())
        }
    }
}

pub fn holds_calls(ctx: &QueryCtx, program: &str, provider: &str) -> Result<bool, Error> {
    let provider = provider.to_owned();
    let any = ARRIVED.prefix_of(&provider).limit(1);
    if !ARRIVED.rows_of(ctx, program, any)?.is_empty() {
        return Ok(true);
    }
    let needing = ARRIVED_FOR.prefix_of(&provider).limit(1);
    Ok(!ARRIVED_FOR.rows_of(ctx, program, needing)?.is_empty())
}

fn enqueue_arrived(ctx: &ExecCtx, provider: String, need: Option<Capability>, id: u64) {
    match need {
        None => ARRIVED.insert(ctx, &(provider, id)),
        Some(capability) => ARRIVED_FOR.insert(ctx, &(provider, capability as u8, id)),
    }
}

fn enqueue_returned(
    ctx: &ExecCtx,
    provider: String,
    need: Option<Capability>,
    account: String,
    id: u64,
) {
    match need {
        None => RETURNED.insert(ctx, &(provider, account, id)),
        Some(capability) => RETURNED_FOR.insert(ctx, &(provider, capability as u8, account, id)),
    }
}

async fn assigned(ctx: &Ctx, id: u64, ask: Ask, (key, node): Destination) -> Result<(), Error> {
    let taken = Ask {
        account: key.1,
        ..ask
    };
    halo_queue::assign_untimed_as(ctx, id, node, abi::encode(&taken)).await?;
    attempts::assign(ctx, id, &taken)
}

async fn waited(ctx: &Ctx, id: u64, destination: Destination) -> Result<(), Error> {
    let Some(waiting) = halo_queue::waiting(ctx, id)? else {
        return Ok(());
    };
    let ask = unlisted(ctx, &waiting.ask, id)?;
    assigned(ctx, id, ask, destination).await
}

async fn returned_undelivered(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let ask = this_nodes_call(ctx, id)?;
    if ask.provider == handed::PROVIDER {
        attempts::forgotten(ctx, id);
        return halo_queue::answer(ctx, id, Answer::Failed(hand::LOST.to_owned())).await;
    }
    let need = REQUIREMENTS.get(ctx, &id)?;
    attempts::returned(ctx, id)?;
    halo_queue::requeue_untold(ctx, id).await?;
    enqueue_arrived(ctx, ask.provider.clone(), need, id);
    unroutable(ctx, &ask.provider).await
}

fn unlisted(ctx: &ExecCtx, ask: &[u8], id: u64) -> Result<Ask, Error> {
    let ask: Ask = abi::decode(ask).map_err(error_from)?;
    let provider = ask.provider.clone();
    match REQUIREMENTS.get(ctx, &id)? {
        None => {
            ARRIVED.remove(ctx, &(provider.clone(), id));
            RETURNED.remove(ctx, &(provider, ask.account.clone(), id));
        }
        Some(capability) => {
            let tag = capability as u8;
            ARRIVED_FOR.remove(ctx, &(provider.clone(), tag, id));
            RETURNED_FOR.remove(ctx, &(provider, tag, ask.account.clone(), id));
        }
    }
    Ok(ask)
}

async fn unroutable(ctx: &Ctx, provider: &str) -> Result<(), Error> {
    swept(ctx, provider).await.map(drop)
}

async fn swept(ctx: &Ctx, provider: &str) -> Result<bool, Error> {
    let (mut changed, mut more) = swept_plain(ctx, provider).await?;
    for capability in Capability::ALL {
        let (cap_changed, cap_more) = swept_for(ctx, provider, *capability).await?;
        changed |= cap_changed;
        more |= cap_more;
    }
    if more {
        let again = Op::Unroutable {
            provider: provider.to_owned(),
        };
        let next = ctx.env().height + 1;
        ctx.schedule(next, ctx.env().program.clone(), &again)
            .await?;
    }
    Ok(changed)
}

async fn swept_plain(ctx: &Ctx, provider: &str) -> Result<(bool, bool), Error> {
    let page = u64::from(MAX_PAGE);
    let pool = routed(ctx, provider, None)?;
    let prefix = provider.to_owned();
    let mut arrived_moved = 0;
    if let Some(destination) = pool.taken() {
        let arrived = ARRIVED.scan(ctx, ARRIVED.prefix_of(&prefix).limit(page))?;
        for (_, id) in arrived {
            arrived_moved += 1;
            waited(ctx, id, destination.clone()).await?;
        }
    }
    let returned = RETURNED.scan(ctx, RETURNED.prefix_of(&prefix).limit(page))?;
    let mut returned_over = 0;
    for key in returned {
        let passed = attempts::passed(ctx, key.2, &key.1)?;
        match pool.another(&passed) {
            Some(destination) => waited(ctx, key.2, destination).await?,
            None if pool.checking => continue,
            None => {
                RETURNED.remove(ctx, &key);
                let why = none_other_for(provider, None, pool.soonest.is_some());
                unanswered(ctx, key.2, why).await?;
            }
        }
        returned_over += 1;
    }
    let arrived_failed = match pool.takes_calls() {
        false => {
            let all = ARRIVED.prefix_of(&prefix);
            let why = none_ready_for(provider, None);
            failed(ctx, ARRIVED, all, |key| key.1, why).await?
        }
        true => 0,
    };
    let over = [arrived_moved, returned_over, arrived_failed];
    Ok((over != [0; 3], over.contains(&page)))
}

async fn swept_for(
    ctx: &Ctx,
    provider: &str,
    capability: Capability,
) -> Result<(bool, bool), Error> {
    let page = u64::from(MAX_PAGE);
    let pool = routed(ctx, provider, Some(capability))?;
    let prefix = (provider.to_owned(), capability as u8);
    let mut arrived_moved = 0;
    if let Some(destination) = pool.taken() {
        let arrived = ARRIVED_FOR.scan(ctx, ARRIVED_FOR.prefix_of(&prefix).limit(page))?;
        for (_, _, id) in arrived {
            arrived_moved += 1;
            waited(ctx, id, destination.clone()).await?;
        }
    }
    let returned = RETURNED_FOR.scan(ctx, RETURNED_FOR.prefix_of(&prefix).limit(page))?;
    let mut returned_over = 0;
    for key in returned {
        let passed = attempts::passed(ctx, key.3, &key.2)?;
        match pool.another(&passed) {
            Some(destination) => waited(ctx, key.3, destination).await?,
            None if pool.checking => continue,
            None => {
                RETURNED_FOR.remove(ctx, &key);
                let why = none_other_for(provider, Some(capability), pool.soonest.is_some());
                unanswered(ctx, key.3, why).await?;
            }
        }
        returned_over += 1;
    }
    let arrived_failed = match pool.takes_calls() {
        false => {
            let all = ARRIVED_FOR.prefix_of(&prefix);
            let why = none_ready_for(provider, Some(capability));
            failed(ctx, ARRIVED_FOR, all, |key| key.2, why).await?
        }
        true => 0,
    };
    let over = [arrived_moved, returned_over, arrived_failed];
    Ok((over != [0; 3], over.contains(&page)))
}

async fn unanswered(ctx: &Ctx, call: u64, why: String) -> Result<(), Error> {
    attempts::forgotten(ctx, call);
    halo_queue::fail_queued(ctx, call, why).await
}

async fn failed<K: KeyCodec>(
    ctx: &Ctx,
    index: Set<K>,
    calls: Range,
    id: fn(&K) -> u64,
    why: String,
) -> Result<u64, Error> {
    let waiting = index.scan(ctx, calls.limit(u64::from(MAX_PAGE)))?;
    let count = waiting.len() as u64;
    for key in waiting {
        unanswered(ctx, id(&key), why.clone()).await?;
        index.remove(ctx, &key);
    }
    Ok(count)
}

async fn usage_heard(ctx: &Ctx, read: Vec<Used>) -> Result<(), Error> {
    let providers = read.iter().map(|used| used.provider.clone()).collect();
    heard_usage(ctx, read)?;
    unroutable_each(ctx, providers).await
}

async fn unroutable_each(ctx: &Ctx, mut providers: Vec<String>) -> Result<(), Error> {
    providers.sort();
    providers.dedup();
    for provider in providers {
        unroutable(ctx, &provider).await?;
    }
    Ok(())
}

fn ask_of(call: &Call) -> Result<Ask, Error> {
    abi::decode(&call.ask).map_err(error_from)
}

fn open_call(ctx: &QueryCtx, id: u64) -> Result<Call, Error> {
    halo_queue::call_of(ctx, id)?.ok_or_else(|| not_found(format!("no open call {id}")))
}

fn this_nodes_call(ctx: &Ctx, id: u64) -> Result<Ask, Error> {
    let call = open_call(ctx, id)?;
    if call.node != ctx.env().signer()? {
        return Err(unauthorized(format!("call {id} is another node's")));
    }
    ask_of(&call)
}

fn count(ctx: &ExecCtx, key: &Key, change: impl FnOnce(&mut Counts)) -> Result<(), Error> {
    let mut counts = COUNTS.get(ctx, key)?.unwrap_or_default();
    change(&mut counts);
    COUNTS.put(ctx, key, &counts);
    Ok(())
}

fn heard_usage(ctx: &ExecCtx, read: Vec<Used>) -> Result<(), Error> {
    let node = ctx.env().signer()?;
    if halo_queue::placed_on(ctx, &node)?.is_none() {
        return Err(unauthorized(
            "a node model is placed on gives the usage of the accounts it holds",
        ));
    }
    for used in read {
        let key = (used.provider, used.name);
        let on_this_node = ACCOUNTS
            .get(ctx, &key)?
            .is_some_and(|kept| kept.node == node);
        if on_this_node && number(ctx, &key)?.is_none() && !VERIFIED.has(ctx, &key) {
            let newer = USAGE.get(ctx, &key)?.is_some_and(|last| last.at > used.at);
            if newer {
                continue;
            }
            let last = LastRead {
                reading: used.reading,
                at: used.at,
            };
            let mut window = Window::of(ctx, &key)?;
            window.read(&last, ctx.env().height, ctx.env().time);
            WINDOWS.put(ctx, &key, &window);
            USAGE.put(ctx, &key, &last);
        }
    }
    Ok(())
}

async fn given_back(ctx: &Ctx, id: u64, ask: Ask, failing: String) -> Result<(), Error> {
    let need = REQUIREMENTS.get(ctx, &id)?;
    let others = destinations(ctx, &ask.provider, Purpose::HandOn(&ask.account), need)?;
    let passed = attempts::passed(ctx, id, &ask.account)?;
    let next = match (others.another(&passed), others.checking) {
        (None, false) => {
            attempts::forgotten(ctx, id);
            return halo_queue::answer(ctx, id, Answer::Failed(failing)).await;
        }
        (next, _) => next,
    };
    attempts::returned(ctx, id)?;
    halo_queue::requeue_untold(ctx, id).await?;
    match next {
        Some(destination) => assigned(ctx, id, ask, destination).await,
        None => {
            enqueue_returned(ctx, ask.provider, need, ask.account, id);
            Ok(())
        }
    }
}

async fn withdrawn(ctx: &Ctx, delivery: Delivery) -> Result<(), Error> {
    let sender = ctx.env().sending_program()?;
    let page = PageRequest::first(u64::from(MAX_PAGE));
    let ids = halo_queue::delivering_calls(ctx, &sender, &delivery, &page)?.items;
    if ids.is_empty() {
        return Err(not_found(format!(
            "{sender} has no open call delivered as it names"
        )));
    }
    for id in ids {
        let why = format!("{sender} withdrew call {id}");
        attempts::interrupted(ctx, id)?;
        match halo_queue::waiting(ctx, id)? {
            Some(waiting) => {
                unlisted(ctx, &waiting.ask, id)?;
                halo_queue::withdraw(ctx, id, why).await?;
            }
            None => halo_queue::cut(ctx, id, why).await?,
        }
        attempts::forgotten(ctx, id);
    }
    Ok(())
}

async fn lost(ctx: &Ctx, node: Vec<u8>, limit: u64) -> Result<(), Error> {
    let hex = abi::hex(&node);
    if halo_queue::placed_on(ctx, &node)?.is_some() {
        return Err(wrong_state(format!(
            "node {hex} still holds model's placement: its calls end by what it sends"
        )));
    }
    let unchecked = never_checked(ctx, &node)?;
    let page = PageRequest {
        after: None,
        limit: Some(limit.clamp(1, u64::from(MAX_PAGE))),
    };
    let calls = halo_queue::pending_calls(ctx, &node, &page)?;
    let left = calls.next.is_some();
    let mut ended = unchecked || !calls.items.is_empty();
    for call in calls.items {
        halo_queue::untimed(ctx, call.id).await?;
        attempts::interrupted(ctx, call.id)?;
        let ask = ask_of(&call)?;
        let need = REQUIREMENTS.get(ctx, &call.id)?;
        let returns = match halo_queue::delivered(ctx, call.id)? {
            true => false,
            false => another_may_take(ctx, &ask.provider, &ask.account, need)?,
        };
        if returns {
            attempts::returned(ctx, call.id)?;
            halo_queue::put_back_untold(ctx, call.id).await?;
            enqueue_returned(ctx, ask.provider, need, ask.account, call.id);
            continue;
        }
        let why = format!("node {hex} holds model's placement no more");
        attempts::forgotten(ctx, call.id);
        halo_queue::lose(ctx, call.id, why).await?;
    }
    for provider in Provider::ALL {
        ended |= swept(ctx, provider.word()).await?;
    }
    if !ended {
        return Err(not_found(format!(
            "no open call is named to node {hex}, and no queued call is left without an account"
        )));
    }
    halo_queue::lost_on(ctx, left, &Op::Lost { node, limit }).await
}

async fn limited(ctx: &Ctx, id: u64, ask: Ask) -> Result<(), Error> {
    let provider = ask.provider.clone();
    let none_ready = format!(
        "{LIMITED}: {} limited account {} and no other is ready",
        ask.provider, ask.account
    );
    given_back(ctx, id, ask, none_ready).await?;
    unroutable(ctx, &provider).await
}

async fn refused(ctx: &Ctx, id: u64, ask: Ask, why: String) -> Result<(), Error> {
    let provider = ask.provider.clone();
    let none_ready = format!(
        "{REFUSED}: {} refused account {} ({why}) and no other is ready",
        ask.provider, ask.account
    );
    given_back(ctx, id, ask, none_ready).await?;
    unroutable(ctx, &provider).await
}

async fn unsent(ctx: &Ctx, id: u64, ask: Ask, why: String) -> Result<(), Error> {
    let provider = ask.provider.clone();
    let mut unsent = UNSENT.get(ctx, &id)?.unwrap_or_default();
    unsent.push(ask.account.clone());
    UNSENT.put(ctx, &id, &unsent);
    let none_ready = format!(
        "nothing was sent to {} as account {} ({why}) and no other is ready",
        ask.provider, ask.account
    );
    given_back(ctx, id, ask, none_ready).await?;
    unroutable(ctx, &provider).await
}

fn held(ctx: &QueryCtx, key: Key, mut kept: Kept) -> Result<Held, Error> {
    let unchecked = kept.state == State::Ready && !VERIFIED.has(ctx, &key);
    let waits = unchecked || lapses::awaits_its_renewal(ctx, &key)?;
    if waits {
        kept.state = State::Waiting;
    }
    let limited = Window::of(ctx, &key)?.limit(ctx, &key)?;
    let (provider, name) = key;
    Ok(Held {
        account: Account {
            provider,
            name,
            node: kept.node,
            base: kept.base,
            kind: kept.kind,
            owner: kept.owner,
            state: kept.state,
        },
        limited,
    })
}

fn accounts(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Held>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    ACCOUNTS
        .range(ctx, &page)?
        .try_map(|(key, kept)| held(ctx, key, kept))
}

fn glance(ctx: &QueryCtx, path: &[String]) -> Result<Option<Glance>, Error> {
    if !path.is_empty() {
        return Ok(None);
    }
    let mut lapsed = 0;
    for (key, kept) in ACCOUNTS.all(ctx)? {
        let signed_out = matches!(kept.state, State::Lapsed(_));
        lapsed += u64::from(signed_out && !lapses::awaits_its_renewal(ctx, &key)?);
    }
    let words = match lapsed {
        0 => return Ok(None),
        1 => "1 account signed out".to_owned(),
        lapsed => format!("{lapsed} accounts signed out"),
    };
    Ok(Some(Glance {
        words,
        mark: GlanceMark::Due,
        who: Vec::new(),
    }))
}

fn usage_of(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<AccountUse>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    ACCOUNTS.range(ctx, &page)?.try_map(|(key, _)| {
        let last = USAGE.get(ctx, &key)?;
        let counts = COUNTS.get(ctx, &key)?.unwrap_or_default();
        let (provider, name) = key;
        Ok(AccountUse {
            provider,
            name,
            at: last.as_ref().map_or(0, |last| last.at),
            reading: last.map(|last| last.reading),
            answered: counts.answered,
            limited: counts.limited,
        })
    })
}

fn limits_of(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<LimitReason>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    let as_of = ctx.env().time;
    ACCOUNTS.range(ctx, &page)?.try_map(|(key, _)| {
        let until = LIMITS.get(ctx, &key)?.filter(|until| *until > as_of);
        let limit = REASONS.get(ctx, &key)?.filter(|_| until.is_some());
        let (provider, name) = key;
        Ok(LimitReason {
            provider,
            name,
            until,
            limit,
        })
    })
}

fn unreached_of(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Unreached>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    UNREACHED.range(ctx, &page)?.try_map(|(key, (at, why))| {
        let (provider, name) = key;
        Ok(Unreached {
            provider,
            name,
            at,
            why,
        })
    })
}

fn kept(ctx: &QueryCtx, key: &Key) -> Result<Kept, Error> {
    ACCOUNTS
        .get(ctx, key)?
        .ok_or_else(|| wrong_state(format!("{} account {} has no row", key.0, key.1)))
}

fn on_node(ctx: &QueryCtx, node: &[u8], page: &PageRequest) -> Result<PageResponse<Held>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    ON_NODE
        .range_of(ctx, &node.to_vec(), &page)?
        .try_map(|(_, key)| held(ctx, key.clone(), kept(ctx, &key)?))
}

fn answerers(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Vec<u8>>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    let found = ON_NODE.range(ctx, &page)?;
    let mut nodes: Vec<Vec<u8>> = Vec::new();
    let mut seen: Option<&Vec<u8>> = None;
    for (node, _) in &found.items {
        if seen == Some(node) {
            continue;
        }
        seen = Some(node);
        if halo_queue::placed_on(ctx, node)?.is_some() {
            nodes.push(node.clone());
        }
    }
    Ok(PageResponse {
        height: found.height,
        items: nodes,
        next: found.next,
    })
}

fn sealed(ctx: &QueryCtx, node: &[u8], page: &PageRequest) -> Result<PageResponse<Sealed>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    WAITING
        .range_of(ctx, &node.to_vec(), &page)?
        .try_map(|(_, key)| {
            let kept = kept(ctx, &key)?;
            let sealed = SEALED.get(ctx, &key)?.unwrap_or_default();
            Ok(Sealed {
                provider: key.0,
                name: key.1,
                owner: kept.owner,
                sealed,
            })
        })
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let call = |title: String, id: u64| (title, vec![field("call", Value::count(id))]);
    let (title, fields) = match op {
        Op::Register { name, label, .. } => (format!("Add account {name} as {label}"), Vec::new()),
        Op::Label { account, label } => (
            format!(
                "Name {} account {}: {label}",
                account.provider, account.name
            ),
            Vec::new(),
        ),
        Op::Add { name, .. } => (format!("Add account {name}"), Vec::new()),
        Op::OpenLanes => ("Open model's lanes".to_owned(), Vec::new()),
        Op::AddMany { accounts, .. } => {
            (format!("Add {} model accounts", accounts.len()), Vec::new())
        }
        Op::Remove { provider, name } => (format!("Remove {provider} account {name}"), Vec::new()),
        Op::Checked(reports) => (
            format!("Report {} credential checks", reports.len()),
            Vec::new(),
        ),
        Op::Account { provider, name, .. } => (
            format!("Say what became of {provider} account {name}"),
            Vec::new(),
        ),
        Op::Report { attempt, .. } => call(
            format!("Report attempt {} of call {}", attempt.turn, attempt.call),
            attempt.call,
        ),
        Op::Measured(readings) => (
            format!("Report {} account measurements", readings.len()),
            Vec::new(),
        ),
        Op::Request { provider, body, .. } | Op::RequestFor { provider, body, .. } => (
            format!("Ask {provider}"),
            vec![field("parts", Value::count(body.len() as u64))],
        ),
        Op::Answer { id, .. } => call(format!("Answer call {id}"), *id),
        Op::Events(events) => (
            format!("Send {} events of calls", events.len()),
            vec![field("events", Value::count(events.len() as u64))],
        ),
        Op::End { id, .. } => call(format!("End call {id}'s stream"), *id),
        Op::Limited { id, .. } => call(format!("Say call {id}'s account is limited"), *id),
        Op::Expire { id } => call(format!("Take call {id}'s expiry off"), *id),
        Op::Refused { id, .. } => call(format!("Say call {id}'s account was refused"), *id),
        Op::Serving => ("Retired: say this node serves again".to_owned(), Vec::new()),
        Op::CarryOn => (
            "Move model's older rows on by a page".to_owned(),
            Vec::new(),
        ),
        Op::Migrate { limit } => (
            format!("Move up to {limit} accounts into the one pool"),
            Vec::new(),
        ),
        Op::Withdraw { .. } => (
            "Withdraw the calls delivered as named".to_owned(),
            Vec::new(),
        ),
        Op::Hear => (
            "Hear from halo each node that stops running model".to_owned(),
            Vec::new(),
        ),
        Op::Lost { node, limit } => (
            format!("End up to {limit} calls of node {}", abi::hex(node)),
            Vec::new(),
        ),
        Op::AskUsage => (
            "Ask the nodes to read each account's usage".to_owned(),
            Vec::new(),
        ),
        Op::Usage(read) => (
            format!("Say what {} accounts have used", read.len()),
            vec![field("accounts", Value::count(read.len() as u64))],
        ),
        Op::Opener { node, .. } => (
            format!("Give node {} the opener key", abi::hex(node)),
            Vec::new(),
        ),
        Op::Order { provider, name, at } => (
            format!("Move {provider} account {name} to place {at}"),
            Vec::new(),
        ),
        Op::Ahead { provider, name, of } => (
            format!("Ask {provider} account {name} before {of}"),
            Vec::new(),
        ),
        Op::SetOwners { group } => (format!("Name group {group} the owners"), Vec::new()),
        Op::Rejoin { .. } => (
            "Wait again on the call delivered as named".to_owned(),
            Vec::new(),
        ),
        Op::Renews { .. } => ("Retired: say when a login renews".to_owned(), Vec::new()),
        Op::Holds { account, .. } => (
            format!("Say which access login {} holds", account.name),
            Vec::new(),
        ),
        Op::Renew { account, .. } => (format!("Have login {} renewed", account.name), Vec::new()),
        Op::Lapsed { account, .. } => (
            format!("Say login {} was refused its renewal", account.name),
            Vec::new(),
        ),
        Op::Hand { owner, work, .. } => (
            format!("Hand work to account {owner}'s Google Antigravity"),
            vec![field("model", Value::text(work.model.clone()))],
        ),
        Op::Unroutable { provider } => (
            format!("Move or fail the waiting {provider} calls"),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}
