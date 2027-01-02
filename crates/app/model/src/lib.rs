//! Model's network pool: each account is sealed to a node. A call goes to the account that holds its
//! conversation, else the first in its provider's order that is unlimited and not in its last percent, else
//! any unlimited, else the one back soonest. An account another took over from goes to the end of that order.
#[macro_use(say)]
extern crate design as _;

mod adapters;
mod attempts;
mod by_trait;
mod feeds;
mod figures;
mod in_short;
mod lapses;
mod letting_in;
mod own;
mod panels;
mod readings;
mod renewals;
mod standstill;
mod status;
mod steered;
#[cfg(test)]
mod tests;
mod told;
mod upgrade;
mod ways;

use ::program::kernel::{Range, error_from};
use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::schema::{Table, joined};
use ::program::tools::Tools;
use ::program::{
    Awaiting, Cause, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, already_exists,
    invalid, not_found, unauthorized, unexpected_reply, wrong_state,
};
use abi::AccountNumber;
use abi::open::{Later, Open};
use abi::role::halo::{Capability as Grant, Given, MAX_PAGE, Placement, PlacementId, Servers};
use adapters::Off;
pub use attempts::{ASSIGNMENTS, Assignment, AttemptState};
use attempts::{UNREACHED, UNSENT};
use awaits_role::Several;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use contract::*;
use halo_queue::given;
use harness_provider_trait::Answering;
use identity_role::{AsksAccount as _, CallsAccount as _, name_and_number};
pub use lapses::{ACCESS, Access, LAPSES, Lapse, RENEWED, Renewed};
pub use own::{FILES, TOLD_ON};
pub use readings::{CHECKS, Check};
use renewals::Announcement;
pub use renewals::{RENEWALS, is_under_way};
use scheduler_role::{Schedule, run_apart};
pub use status::{Generation, NUMBER, registered};
use status::{LABELS, LAST_NUMBER, number};
use std::collections::{BTreeMap, BTreeSet};
use store::glance::{Glance, GlanceMark};
use store::{Item, KeyCodec, Map, Set};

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

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    fn why_out(&self) -> Option<&String> {
        match &self.state {
            State::Failed(why) | State::Lapsed(why) => Some(why),
            State::Waiting | State::Ready => None,
        }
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
const OWNERS: Item<ownership_role::GroupId> = Item::new("owners");
const ORDER: Map<String, Vec<String>> = Map::new("order/");
pub const ARRIVED: Set<(String, u64)> = Set::new("arrived/");
pub const RETURNED: Set<(String, String, u64)> = Set::new("returned/");
pub const ARRIVED_FOR: Set<(String, u8, u64)> = Set::new("arrived_for/");
const RETURNED_FOR: Set<(String, u8, String, u64)> = Set::new("returned_for/");
const REQUIREMENTS: Map<u64, Capability> = Map::new("requirements/");
const ASKERS: Map<u64, AccountNumber> = Map::new("askers/");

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
    ORDER.table(),
    ARRIVED.table(),
    RETURNED.table(),
    LAST_NUMBER.table(),
    NUMBER.table(),
    VERIFIED.table(),
    LABELS.table(),
    ASSIGNMENTS.table(),
    attempts::OPEN.table(),
    readings::rows::WINDOWS_READ.table(),
    readings::rows::HEARD.table(),
    readings::rows::TOGETHER.table(),
    CHECKS.table(),
    REASONS.table(),
    ARRIVED_FOR.table(),
    RETURNED_FOR.table(),
    REQUIREMENTS.table(),
    ASKERS.table(),
    OWNERS.table(),
    RENEWALS.table(),
    LAPSES.table(),
    ACCESS.table(),
    RENEWED.table(),
    UNSENT.table(),
    UNREACHED.table(),
    told::TOLD.table(),
    adapters::CHOSEN.table(),
    letting_in::ASKED.table(),
    steered::ANSWERED.table(),
    steered::NOTED.table(),
    steered::PAST.table(),
    steered::PAST_NOTED.table(),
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
            grants: &[Grant::Lane, Grant::Submit],
            targets: &[],
            optional: &[Grant::Http, Grant::Secrets, Grant::Loopback, Grant::Upload],
        }),
    };

    const IMPLEMENTS: Option<::program::implements::Implements> = Some(
        ::program::implements!(Model: figures_trait, harness_provider_trait, model_trait, notifier_trait, pending_trait, placed_trait, sealed_asks_trait),
    );
    const ASKS: ::program::implements::Traits = ::program::asks!();

    const SPLIT_OFF: &'static [&'static str] = &[
        "ducktape-industries/model-adapter-anthropic",
        "ducktape-industries/model-adapter-google",
        "ducktape-industries/model-adapter-openai",
    ];
    // It hears a request from the agent it is for, and harness asked as itself before. It asks owners to
    // sign, by a trait that older approvals does not answer. It asks halo how it stands on one computer,
    // has owners sign halo's PlaceWithin and hears of a computer by the placed trait, none of which older
    // halo knows.
    const LANDS_AFTER: &'static [&'static str] = &[
        "ducktape-industries/harness",
        "ducktape-industries/approvals",
        "halo",
    ];

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "AI accounts",
        says: "Keeps the AI accounts and calls their models for the agents.",
        works_for: WorksFor::Named,
    });

    const TABLES: &'static [Table] = &joined::<
        { OWN.len() + own::TABLES.len() + halo_queue::TABLES.len() + moves::TABLES.len() },
    >(&[OWN, own::TABLES, halo_queue::TABLES, moves::TABLES]);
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

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        adapters::every_account_is_called(ctx)?;
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        halo_queue::counts_anew(ctx);
        open_lanes(ctx)?;
        notifications_trait::introduce(ctx);
        moves::land(ctx, &[], &Op::CarryOn, crate::upgrade::carry_on)
    }
}

::program::respond! {
    Model;
    Accounts(ctx, request) => accounts(ctx, &request.page),
    Status(ctx, request) => status::page(ctx, &request.page),
    InShort(ctx, request) => in_short::page(ctx, &request.page),
    UnderWay(ctx, request) => attempts::under_way(ctx, &request.page),
    HowManyWait(ctx, _) => halo_queue::how_many_wait(ctx),
    Node(ctx, request) => on_node(ctx, &request.node, &request.page),
    Sealed(ctx, request) => sealed(ctx, &request.node, &request.page),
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
    DeliveringCalls(ctx, request) => {
        halo_queue::open_calls(ctx, &request.requester, &request.delivery, &request.page)
    },
    Usage(ctx, request) => usage_of(ctx, &request.page),
    Limits(ctx, request) => limits_of(ctx, &request.page),
    Unreached(ctx, request) => unreached_of(ctx, &request.page),
    Answerers(ctx, request) => answerers(ctx, &request.page),
    Opener(_ctx, _) => Err(invalid(contract::on_chain::NO_OPENER)),
    Order(ctx, request) => Ok(names(&ordered(ctx, &request.provider)?)),
    Owners(ctx, _) => ownership_role::network_owners_or(ctx, &OWNERS),
    Calls(ctx, request) => halo_queue::pending_calls(ctx, &request.node, &request.page),
    Queued(ctx, request) => halo_queue::queued(ctx, &request.page),
    Ways(ctx, request) => ways::ways(ctx, &[], &request.page),
    WaysIn(ctx, request) => ways::ways(ctx, &request.languages, &request.page),
    WaysToAdd(ctx, request) => ways::to_add(ctx, &request.languages, &request.page),
    LinkGlances(ctx, ask::LinkGlances(asked)) => {
        store::glance::answer(ctx, asked, |path| glance(ctx, path))
    },
    SignIn(ctx, request) => ways::opening(
        ctx,
        &request.provider,
        &request.way,
        &request.challenge,
        &request.state,
    ),
    Adapters(ctx, request) => adapters::listed(ctx, &request.page),
    AdapterOf(ctx, request) => adapters::asked_as(ctx, &request.provider),
    WaysHanded(ctx, _) => Ok(PageResponse {
        height: ctx.env().height,
        items: Vec::new(),
        next: None,
    }),
    LiveFeed(ctx, request) => feeds::live_feed(ctx, &request.requester, &request.delivery),
    MayHear(ctx, request) => {
        feeds::may_hear(ctx, request.call, request.turn, &request.node, request.key)
    },
    OwnRounds(ctx, request) => own::rounds(ctx, request.person, &request.page),
    MayTell(ctx, request) => {
        own::may_tell(ctx, (request.call, request.turn), &request.node, request.key)
    },
    OwnDue(ctx, request) => {
        let talk = (request.agent, request.talk);
        own::now(ctx, (&request.node, &talk), request.since)
    },
    SignIns(_ctx, _) => Err(invalid(contract::on_chain::GONE)),
    Login(_ctx, _) => Err(invalid(contract::on_chain::GONE)),
    Panels(ctx, ask::Panels(of)) => {
        notifier_trait::for_the_seat(ctx)?;
        let panels = panels::panels(ctx, of)?.into_iter();
        Ok(panels.map(Open::from).collect::<Vec<_>>())
    },
    Standstill(ctx, request) => {
        let pool = destinations(ctx, &request.provider, Purpose::Route, None)?;
        let standstill = standstill::of(ctx, &request.provider, pool)?;
        Ok(standstill.as_ref().map(Open::of))
    },
    Words(ctx, request) => {
        notifier_trait::for_the_seat(ctx)?;
        told::words(ctx, &request.change.0).map(|words| words.map(Box::new))
    },
}

impl Awaiting for Model {
    #[allow(deprecated)]
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_queue::signed_by_an_account_or_node(&ctx)?;
        match op {
            Op::Add {
                node,
                name,
                base,
                kind,
                sealed,
            } => {
                let provider = adapters::provider_at(&ctx, &base)?;
                let one = Addition {
                    name,
                    base,
                    kind,
                    sealed,
                    allow_failure: false,
                };
                register(&ctx, node, [one], Some(&provider), Existing::Replace)?;
                unroutable(&ctx, &provider).await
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
                register(&ctx, node, [addition], None, Existing::Reject(&label)).map(drop)
            }
            Op::Join {
                provider,
                node,
                name,
                base,
                kind,
                sealed,
                label,
            } => {
                let one = Addition {
                    name,
                    base,
                    kind,
                    sealed,
                    allow_failure: false,
                };
                let existing = label.as_deref().map_or(Existing::Replace, Existing::Reject);
                register(&ctx, node, [one], Some(&provider), existing)?;
                unroutable(&ctx, &provider).await
            }
            Op::Adapt { provider, chosen } => {
                let what = format!("what calls {provider} is chosen");
                by_an_owner(&ctx, &what)?;
                adapters::turned_on(&ctx, &provider, chosen)?;
                unroutable(&ctx, &provider).await
            }
            Op::Label { account, label } => status::rename(&ctx, account, &label),
            Op::OpenLanes => open_lanes(&ctx),
            Op::AddMany { node, accounts } => {
                let results = register(&ctx, node, accounts, None, Existing::Keep)?;
                ctx.set_return_data(abi::encode(&results));
                Ok(())
            }
            Op::Remove { provider, name } => {
                remove(&ctx, (provider.clone(), name))?;
                unroutable(&ctx, &provider).await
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
            } => {
                let ask = asked_of(provider, head, body);
                requested(&ctx, ask, None, delivery).await
            }
            Op::RequestFor {
                provider,
                capability,
                head,
                body,
                delivery,
            } => {
                let ask = asked_of(provider, head, body);
                requested(&ctx, ask, Some(capability), delivery).await
            }
            Op::Report { attempt, report } => {
                let call = attempt.call;
                let says_more = matches!(report, Report::Events(_));
                attempts::report(&ctx, attempt, report).await?;
                let enough = says_more && attempts::had_enough(&ctx, call)?;
                ctx.set_return_data(abi::encode(&enough));
                Ok(())
            }
            Op::Measured(readings) => {
                let providers = (readings.iter())
                    .map(|read| read.account.provider.clone())
                    .collect();
                readings::measured(&ctx, readings)?;
                unroutable_each(&ctx, providers).await
            }
            Op::CarryOn => crate::upgrade::carry_on(&ctx),
            Op::AskUsage => readings::request_all(&ctx),
            Op::Withdraw { delivery } => withdrawn(&ctx, delivery).await,
            Op::Rejoin { delivery } => halo_queue::rejoin(&ctx, &delivery).map(drop),
            Op::Lost { node, limit } => lost(&ctx, node, limit).await,
            #[allow(deprecated)]
            Op::Hear => Ok(()),
            Op::Opener { .. } => Err(invalid(contract::on_chain::NO_OPENER)),
            Op::Order { provider, name, at } => reorder(&ctx, (provider, name), at),
            Op::Ahead { provider, name, of } => ahead(&ctx, (provider, name), &of),
            Op::Hand { .. } => Err(invalid(
                "model runs no program and hands no work to one: an agent that may use a computer runs one there",
            )),
            Op::Unroutable { provider } => unroutable(&ctx, &provider).await,
            Op::Holds {
                account,
                ends,
                renews_at,
            } => {
                let held = Announcement::Held(Access::Until(ends));
                renewals::said(&ctx, account, held, ends, renews_at).await
            }
            Op::Renewed {
                account,
                number,
                ends,
                renews_at,
            } => {
                let held = Announcement::Held(Access::Renewal(number));
                renewals::said(&ctx, account, held, ends, renews_at).await
            }
            Op::Unrenewed {
                account,
                number,
                ends,
                renews_at,
            } => {
                let access = number.map_or(Access::Until(ends), Access::Renewal);
                let missed = Announcement::Unrenewed(access);
                renewals::said(&ctx, account, missed, ends, renews_at).await
            }
            Op::Renew { account, at } => renewals::due(&ctx, account, at),
            Op::Lapsed { account, why } => renewals::refused(&ctx, account, why).await,
            Op::OwnTold { attempt, key, upto } => own::told(&ctx, &attempt, key, upto),
            Op::OwnForgotten {
                agent,
                talk,
                since,
                files,
            } => own::told_no_more(&ctx, (agent, talk), (since, files)),
            Op::OpenSignIn { .. }
            | Op::FinishSignIn { .. }
            | Op::ReportSignIn { .. }
            | Op::AddKey { .. }
            | Op::AskLogin { .. }
            | Op::ReportLogin { .. } => Err(invalid(contract::on_chain::GONE)),
        }
    }
}

fn open_lanes(ctx: &ExecCtx) -> Result<(), Error> {
    let program = ctx.env().program.clone();
    for lane in contract::lanes(&program) {
        halo_role::open_lane(ctx, &lane, halo_role::Class::Client)?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum Existing<'a> {
    Replace,
    Keep,
    Reject(&'a str),
}

/// What the computer `node` does not let model do there of all that an account needs. `slot`, model's there,
/// says the powers, and the servers inside it are asked of halo where the account's is one of them.
fn unlet(
    ctx: &QueryCtx,
    node: &[u8],
    slot: &Placement,
    base: &str,
    kind: Kind,
) -> Result<Given, Error> {
    let servers = match contract::address::inside(base) {
        Some(_) => calls_inside(ctx, node)?,
        None => Open::default(),
    };
    let lets = Given {
        servers,
        ..given::powers(&slot.grants)
    };
    Ok(given::beyond(&lets, &contract::takes(base, kind)))
}

/// Which servers inside `node` model may call with the power to call any. Every one where halo names none:
/// it is from before an owner could.
fn calls_inside(ctx: &QueryCtx, node: &[u8]) -> Result<Open<Servers>, Error> {
    let there = halo_role::given_there(ctx, node, &ctx.env().program)?;
    Ok(there.map_or_else(|| Open::of(&Servers::Every), |given| given.servers))
}

fn does(needs: &Given) -> String {
    given::would(needs).join(" and ")
}

/// How `node`'s owner gives model `needs` there, after the vote that lets model ask for them where it has yet to.
fn starting(ctx: &ExecCtx, node: &[u8], needs: &Given) -> Result<String, Error> {
    let program = &ctx.env().program;
    let nobody = halo_queue::Callers::Named(Vec::new());
    let place = halo_queue::placing(ctx, node, program, needs, nobody)?.written();
    let offers = match halo_queue::offering(ctx, program, &needs.powers)? {
        Some(offers) => format!(
            "no computer of this network may let it yet, which the validators' vote changes with halo's Permit, {offers}. Then "
        ),
        None => String::new(),
    };
    Ok(format!(
        "{offers}its owner puts model there to do that with halo's op {place}, and names in callers the agents it answers, or everyone"
    ))
}

fn register(
    ctx: &ExecCtx,
    node: Vec<u8>,
    accounts: impl IntoIterator<Item = Addition>,
    provider: Option<&str>,
    existing: Existing<'_>,
) -> Result<Vec<Registration>, Error> {
    let mut accounts = accounts.into_iter().peekable();
    let Some(slot) = halo_queue::placed_on(ctx, &node)? else {
        let first = accounts.peek();
        let needs = first.map_or_else(Given::default, |one| contract::takes(&one.base, one.kind));
        return Err(wrong_state(format!(
            "model is not placed on node {}, and an account is added to a node that runs it: {}",
            abi::hex(&node),
            starting(ctx, &node, &needs)?
        )));
    };
    let sender = ctx.sender_account()?;
    notifications_trait::introduce(ctx);
    let mut orders = BTreeMap::new();
    let mut results = Vec::new();
    let mut added = Vec::new();
    for account in accounts {
        let provider = match account_provider(ctx, &account, provider, &node) {
            Ok(provider) => provider,
            Err(error) => {
                results.push(rejection(account.allow_failure, error)?);
                continue;
            }
        };
        let unlet = unlet(ctx, &node, &slot, &account.base, account.kind)?;
        if !given::is_nothing(&unlet) {
            let error = wrong_state(format!(
                "node {} does not let model {}, which account {} needs: {}",
                abi::hex(&node),
                does(&unlet),
                account.name,
                starting(ctx, &node, &unlet)?
            ));
            results.push(rejection(account.allow_failure, error)?);
            continue;
        }
        let key = (provider.clone(), account.name);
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
                told::ended(ctx, &key)?;
                CHECKS.remove(ctx, &(kept.node.clone(), key.clone()));
                ON_NODE.remove(ctx, &(kept.node.clone(), key.clone()));
                WAITING.remove(ctx, &(kept.node, key.clone()));
            }
            None => {
                let order = match orders.entry(provider.clone()) {
                    std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        entry.insert(names(&ordered(ctx, &provider)?))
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
        RENEWED.remove(ctx, &key);
        LIMITS.remove(ctx, &key);
        REASONS.remove(ctx, &key);
        UNREACHED.remove(ctx, &key);
        WINDOWS.remove(ctx, &key);
        USAGE.remove(ctx, &key);
        VERIFIED.remove(ctx, &key);
        readings::rows::remove(ctx, &key);
        added.push(status::added(ctx, &key, existing)?);
        results.push(Registration::Added);
    }
    for (provider, order) in orders {
        put_order(ctx, &provider, &order);
    }
    CHECKED_FOR.ending(ctx, &added, None)?;
    Ok(results)
}

fn unchecked(ctx: &ExecCtx, account: &Registered, how: &str) -> Result<(), Error> {
    let Registered { provider, name, .. } = account;
    let said = format!("{provider} account {name} was {how} before its node said it ready");
    let outcome = awaits_role::WorkEnd::withdrawn(said);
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
        waited_for |= CHECKED_FOR.over(ctx, &account, awaits_role::WorkEnd::failed(said))?;
    }
    Ok(waited_for)
}

fn rejection(allow_failure: bool, error: Error) -> Result<Registration, Error> {
    if allow_failure {
        return Ok(Registration::Rejected(error.message));
    }
    Err(error)
}

fn account_provider(
    ctx: &ExecCtx,
    account: &Addition,
    named: Option<&str>,
    node: &[u8],
) -> Result<String, Error> {
    if account.name.is_empty() {
        return Err(invalid("an account names itself"));
    }
    if account.sealed.is_empty() && account.kind != Kind::None {
        return Err(invalid("an account comes sealed to the node that holds it"));
    }
    let provider = match named {
        Some(provider) => provider.to_owned(),
        None => adapters::provider_at(ctx, &account.base)?,
    };
    adapters::calls(ctx, &provider, &account.base, node)?;
    Ok(provider)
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

fn let_go(ctx: &ExecCtx, key: Key, kept: Kept) -> Result<(), Error> {
    let before = registered(&key, number(ctx, &key)?);
    unchecked(ctx, &before, "removed")?;
    told::ended(ctx, &key)?;
    ACCOUNTS.remove(ctx, &key);
    RENEWALS.remove(ctx, &key);
    LAPSES.remove(ctx, &key);
    ACCESS.remove(ctx, &key);
    RENEWED.remove(ctx, &key);
    NUMBER.remove(ctx, &key);
    VERIFIED.remove(ctx, &key);
    LABELS.remove(ctx, &key);
    CHECKS.remove(ctx, &(kept.node.clone(), key.clone()));
    readings::rows::remove(ctx, &key);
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
    by_an_owner(ctx, &format!("{} account {} is moved", key.0, key.1))
}

fn by_an_owner(ctx: &ExecCtx, what: &str) -> Result<(), Error> {
    let Some(group) = ownership_role::network_owners_or(ctx, &OWNERS)? else {
        return Err(wrong_state(format!(
            "no owners group is named, by a member of which {what}: ownership's NameOwners names the network's"
        )));
    };
    let sender = ctx.sender_account()?;
    if !ownership_role::acts_for(ctx, &ownership_role::Party::Group(group), sender)? {
        return Err(unauthorized(format!(
            "{what} by a member of owners group {group} alone. {}",
            ownership_role::asked_of_a_member(ctx, group, "this op")?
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
        became(ctx, account, state)?;
    }
    Ok(())
}

fn became(ctx: &ExecCtx, account: Registered, state: State) -> Result<(), Error> {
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
            "a node says an account ready or failed; one its provider refuses lapses by the Refused of its attempt's Report, which hands the call on",
        ));
    }
    let accepts = matches!(kept.state, State::Waiting | State::Ready);
    if !accepts {
        return Ok(());
    }
    match state {
        State::Ready => VERIFIED.insert(ctx, &key),
        _ => VERIFIED.remove(ctx, &key),
    }
    SEALED.remove(ctx, &key);
    WAITING.remove(ctx, &(kept.node.clone(), key.clone()));
    let first_ready = !matches!(kept.state, State::Ready) || !readings::rows::HEARD.has(ctx, &key);
    let Registered { provider, name, .. } = &account;
    let outcome = match &state {
        State::Failed(why) => {
            awaits_role::WorkEnd::failed(format!("{provider} account {name} failed: {why}"))
        }
        _ => awaits_role::WorkEnd::done(format!("{provider} account {name} is ready")),
    };
    CHECKED_FOR.over(ctx, &account, outcome)?;
    let went_out = kept.state == State::Ready && state != State::Ready;
    if went_out {
        told::out_of_use(ctx, &key, kept.owner)?;
    }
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

fn moved_into_the_pool(ctx: &ExecCtx, old: Key, before: Before) -> Result<(), Error> {
    let key = (adapters::provider_at(ctx, &before.base)?, old.1.clone());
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

/// An account a call may go to, and its computer, whose slot says whose calls it takes.
#[derive(Clone)]
struct Destination {
    key: Key,
    node: Vec<u8>,
}

impl Destination {
    /// The first that takes it, one on the computer `near` ahead of every other.
    fn first<'a>(
        ctx: &QueryCtx,
        among: impl Iterator<Item = &'a Self>,
        whose: Whose,
        near: Option<&[u8]>,
    ) -> Result<Option<Self>, Error> {
        let (ahead, rest): (Vec<_>, Vec<_>) =
            among.partition(|to| near == Some(to.node.as_slice()));
        ahead
            .into_iter()
            .chain(rest)
            .find_map(|to| match takes_there(ctx, &to.node, whose) {
                Ok(Takes::It) => Some(Ok(to.clone())),
                Ok(Takes::ButIsAnothers | Takes::Not) => None,
                Err(broken) => Some(Err(broken)),
            })
            .transpose()
    }
}

/// Whom a computer is asked about before it takes a call. Its owner says whose calls may use the
/// accounts on it. The list of the models an account reaches (`/models`) uses none of it, no more than
/// reading how full it is does, so it is anybody's where no computer that holds an account takes the
/// asker. Where one does, the list is asked there, since the asker's other calls go there too.
/// Whether a provider answers, asked for nobody in particular, is anybody's as well. What somebody told
/// an agent that acts for them, in a talk nobody on the network reads, a computer of their own answers
/// alone where one holds an account that can.
#[derive(Clone, Copy)]
enum Whose {
    Anybodys,
    Of(Option<AccountNumber>),
    OnTheirOwn {
        agent: AccountNumber,
        person: AccountNumber,
    },
}

impl Whose {
    fn of(ctx: &QueryCtx, ask: &Ask, asker: Option<AccountNumber>) -> Result<Self, Error> {
        if let Some(OwnAsk { own, .. }) = &ask.own.0 {
            return Whose::own(ctx, &ask.provider, (own.person, own.agent));
        }
        let of_the_asker = Whose::Of(asker);
        let target = ask.head.target.split('?').next();
        let lists = target == Some(model_wire::LISTED);
        match lists && !of_the_asker.is_taken_somewhere(ctx, &ask.provider)? {
            true => Ok(Whose::Anybodys),
            false => Ok(of_the_asker),
        }
    }

    fn waiting(ctx: &QueryCtx, id: u64) -> Result<Self, Error> {
        let asker = ASKERS.get(ctx, &id)?;
        let Some(waiting) = halo_queue::waiting(ctx, id)? else {
            return Ok(Whose::Of(asker));
        };
        let ask = abi::decode(&waiting.ask).map_err(error_from)?;
        Whose::of(ctx, &ask, asker)
    }

    fn is_taken_somewhere(self, ctx: &QueryCtx, provider: &str) -> Result<bool, Error> {
        Ok(!self.taken_on(ctx, provider)?.is_empty())
    }

    /// The computers that hold an account of the provider and take the call.
    fn taken_on(self, ctx: &QueryCtx, provider: &str) -> Result<Vec<Vec<u8>>, Error> {
        let held = ordered(ctx, provider)?.into_iter();
        let nodes: BTreeSet<Vec<u8>> = held.map(|(_, kept)| kept.node).collect();
        let mut takers = Vec::new();
        for node in nodes {
            let runs_there = halo_queue::placed_on(ctx, &node)?.is_some();
            if runs_there && takes_there(ctx, &node, self)? == Takes::It {
                takers.push(node);
            }
        }
        Ok(takers)
    }

    /// Whose a request is that holds what `person` said to `agent` encrypted.
    fn own(
        ctx: &QueryCtx,
        provider: &str,
        (person, agent): (AccountNumber, AccountNumber),
    ) -> Result<Self, Error> {
        let on_their_own = Whose::OnTheirOwn { agent, person };
        Ok(match on_their_own.is_taken_somewhere(ctx, provider)? {
            true => on_their_own,
            false => Whose::Of(Some(agent)),
        })
    }
}

/// Whether a computer takes a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Takes {
    It,
    /// Its slot does, but an answer from there would steer an agent of somebody else (`steered`).
    ButIsAnothers,
    Not,
}

/// Whether the slot model has on `node` takes a call. model picks the computer itself, by the
/// account it holds, so each call names that computer where its slot asks for it.
fn takes_there(ctx: &QueryCtx, node: &[u8], whose: Whose) -> Result<Takes, Error> {
    let asker = match whose {
        Whose::Anybodys => return Ok(Takes::It),
        Whose::Of(asker) => asker,
        Whose::OnTheirOwn { agent, person } => {
            if !steered::is_their_own(ctx, node, person, agent)? {
                return Ok(Takes::Not);
            }
            Some(agent)
        }
    };
    let Some(there) = halo_queue::slot_on(ctx, node)? else {
        return Ok(Takes::Not);
    };
    let slot = there.placement.id;
    let named = steered::kept_by_its_owner(&there.terms, node);
    let lets_it_in = steered::answers_past_its_list(ctx, (slot, node))?
        || halo_queue::takes(ctx, node, named.as_slice(), asker)?;
    if !lets_it_in {
        return Ok(Takes::Not);
    }
    let is_the_networks_choice = named.is_none();
    let may_answer = is_the_networks_choice || steered::may_answer(ctx, (slot, node), asker)?;
    Ok(match may_answer {
        true => Takes::It,
        false => Takes::ButIsAnothers,
    })
}

enum Purpose<'a> {
    Route,
    HandOn(&'a str),
    Check(UsageCheck),
}

impl Purpose<'_> {
    fn wants(&self, key: &Key) -> bool {
        match self {
            Purpose::HandOn(passing) => *passing != key.1,
            Purpose::Route | Purpose::Check(_) => true,
        }
    }
}

#[derive(Default)]
struct Destinations {
    unlimited: Vec<Destination>,
    nearly_full: usize,
    passed_over: Vec<String>,
    count: u64,
    limited: Vec<(u64, Destination)>,
    waiting_on: Vec<Vec<u8>>,
    checking: bool,
    needs_usage: bool,
    unavailable: Option<String>,
    out: Vec<(Key, Kept)>,
    slots: BTreeMap<PlacementId, Vec<u8>>,
    /// Those of them with an account in use, in the accounts' order.
    in_use: Vec<(PlacementId, Vec<u8>)>,
    without_a_slot: bool,
}

/// What a call that goes nowhere now comes to.
enum Outlook {
    /// It waits for an account whose computer takes it.
    Waits,
    /// A computer's owner could have it answered there, and nobody else could.
    AsksItsOwner(letting_in::Yes),
    Never(Error),
}

impl Destinations {
    fn routable(&self) -> u64 {
        self.count.max(u64::from(!self.limited.is_empty()))
    }

    fn settles_arrived(&self) -> bool {
        let takes_none = self.slots.is_empty() && !self.without_a_slot;
        takes_none || !self.unlimited.is_empty() || !self.limited.is_empty()
    }

    fn outlook(
        &self,
        ctx: &QueryCtx,
        provider: &str,
        need: Option<Capability>,
        whose: Whose,
    ) -> Result<Outlook, Error> {
        if self.without_a_slot {
            return Ok(Outlook::Waits);
        }
        if self.slots.is_empty() {
            return Ok(Outlook::Never(not_found(none_ready_for(provider, need))));
        }
        let mut anothers = None;
        for node in self.slots.values() {
            match takes_there(ctx, node, whose)? {
                Takes::It => return Ok(Outlook::Waits),
                Takes::ButIsAnothers => anothers = anothers.or(Some(node.as_slice())),
                Takes::Not => {}
            }
        }
        if let Whose::Of(Some(agent)) = whose
            && let Some((slot, node)) = self.once_let_in(ctx, agent)?
        {
            let node = node.to_vec();
            return Ok(Outlook::AsksItsOwner(letting_in::Yes { slot, node, agent }));
        }
        let opened_by = match anothers {
            Some(node) => steered::chosen_by_the_network(ctx, node)?,
            None => "its owner says in Computers, under AI accounts, whom it answers, and one the workspace sends no work to answers none but them and the agents they manage".into(),
        };
        let none_open_to = none_open_to(ctx, provider, whose)?;
        Ok(Outlook::Never(unauthorized(format!(
            "{none_open_to}: {opened_by}"
        ))))
    }

    /// The computer that would answer `agent` once its owner let it in: one of whoever manages it, else
    /// the first that may answer an agent of somebody else.
    fn once_let_in(
        &self,
        ctx: &QueryCtx,
        agent: AccountNumber,
    ) -> Result<Option<(PlacementId, &[u8])>, Error> {
        let mut anothers = None;
        for (slot, node) in &self.in_use {
            let open = halo_queue::Terms {
                callers: None,
                ..halo_queue::terms_on(ctx, node)?
            };
            let named = steered::kept_by_its_owner(&open, node);
            if !open.takes(named.as_slice(), None) {
                continue;
            }
            if steered::acts_for_its_owner(ctx, node, Vec::new(), agent)? {
                return Ok(Some((*slot, node)));
            }
            if named.is_none() || steered::may_answer(ctx, (*slot, node), Some(agent))? {
                anothers = anothers.or(Some((*slot, node.as_slice())));
            }
        }
        Ok(anothers)
    }

    /// Why a call that goes nowhere now never will, once whoever could have it answered is asked.
    async fn never_takes(
        &self,
        ctx: &Ctx,
        provider: &str,
        need: Option<Capability>,
        whose: Whose,
    ) -> Result<Option<Error>, Error> {
        match self.outlook(ctx, provider, need, whose)? {
            Outlook::Waits => Ok(None),
            Outlook::AsksItsOwner(yes) => letting_in::asked(ctx, yes).await,
            Outlook::Never(why) => Ok(Some(why)),
        }
    }

    /// What becomes of a call of `whose`, said before it is made, by what `requested` goes by as it comes.
    fn answering(
        &self,
        ctx: &QueryCtx,
        provider: &str,
        need: Option<Capability>,
        whose: Whose,
    ) -> Result<Answering, Error> {
        let closed = self.closed_to(ctx, whose)?;
        let may_take = |node: &Vec<u8>| !closed.contains(node);
        let ready = self.unlimited.iter().filter(|to| may_take(&to.node));
        let ready = ready.count() as u64;
        if ready != 0 {
            return Ok(Answering::Now(ready));
        }
        let is_limited = self.limited.iter().any(|(_, to)| may_take(&to.node));
        let comes_later = is_limited || self.waiting_on.iter().any(may_take);
        if comes_later {
            return Ok(Answering::Later);
        }
        let mut out = self.out.iter().filter(|(_, kept)| may_take(&kept.node));
        if let Some(why) = out.find_map(|(_, kept)| kept.why_out()) {
            return Ok(Answering::Held(why.clone()));
        }
        if self.slots.is_empty() {
            let does_not = self.unavailable.clone();
            return Ok(does_not.map_or(Answering::Never, Answering::Refused));
        }
        Ok(match self.outlook(ctx, provider, need, whose)? {
            Outlook::Waits => Answering::Later,
            Outlook::AsksItsOwner(yes) => match letting_in::nobody_can_ask(ctx, &yes)? {
                Some(why) => Answering::Refused(why.message),
                None => Answering::Held(letting_in::awaited(ctx, &yes)?),
            },
            Outlook::Never(why) => Answering::Refused(why.message),
        })
    }

    /// The computers that hold an account and take no call of `whose`.
    fn closed_to(&self, ctx: &QueryCtx, whose: Whose) -> Result<BTreeSet<Vec<u8>>, Error> {
        let mut closed = BTreeSet::new();
        for node in self.slots.values() {
            if takes_there(ctx, node, whose)? != Takes::It {
                closed.insert(node.clone());
            }
        }
        Ok(closed)
    }

    fn availability(self, after: u64) -> Availability {
        if self.count != 0 {
            return Availability::Available(self.count);
        }
        if !self.waiting_on.is_empty() {
            return Availability::Waiting { after };
        }
        if self.needs_usage {
            return Availability::NeedsUsage { after };
        }
        if let Some((reset, _)) = self.limited.first() {
            let until = (*reset != u64::MAX).then_some(*reset);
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

    fn with_much_room(&self) -> usize {
        self.unlimited.len() - self.nearly_full
    }

    fn pass_over(&mut self, key: &Key) {
        if self.with_much_room() == 0 {
            self.passed_over.push(key.1.clone());
        }
    }

    fn leave_out(&mut self, key: Key, kept: Kept) {
        if let Some(why) = kept.why_out() {
            self.unavailable.get_or_insert_with(|| why.clone());
        }
        self.pass_over(&key);
        self.out.push((key, kept));
    }

    fn include(&mut self, destination: Destination, limit: Option<u64>, is_nearly_full: bool) {
        let Some(until) = limit else {
            self.count += 1;
            if is_nearly_full {
                self.pass_over(&destination.key);
                self.unlimited.push(destination);
                self.nearly_full += 1;
            } else {
                self.unlimited.insert(self.with_much_room(), destination);
            }
            return;
        };
        self.pass_over(&destination.key);
        let sooner = self.limited.partition_point(|(other, _)| *other <= until);
        self.limited.insert(sooner, (until, destination));
    }

    /// `near` is the computer that has what the call says already, and `held_by` the account that holds
    /// its conversation.
    fn taken(
        &self,
        ctx: &QueryCtx,
        whose: Whose,
        near: Option<&[u8]>,
        held_by: Option<&str>,
    ) -> Result<Option<Destination>, Error> {
        let holds = |to: &&Destination| held_by == Some(to.key.1.as_str());
        let holder = self.unlimited.iter().filter(holds);
        let with_room = holder.chain(&self.unlimited);
        match Destination::first(ctx, with_room, whose, near)? {
            Some(to) => Ok(Some(to)),
            None => {
                let limited = self.limited.iter().map(|(_, to)| to);
                Destination::first(ctx, limited, whose, near)
            }
        }
    }

    fn with_room(&self, ctx: &QueryCtx, whose: Whose) -> Result<Vec<String>, Error> {
        let mut names = Vec::new();
        for to in &self.unlimited {
            if takes_there(ctx, &to.node, whose)? == Takes::It {
                names.push(to.key.1.clone());
            }
        }
        Ok(names)
    }

    fn another(
        &self,
        ctx: &QueryCtx,
        passed: &[String],
        whose: Whose,
        near: Option<&[u8]>,
    ) -> Result<Option<Destination>, Error> {
        let others = self.unlimited.iter();
        let others = others.filter(|to| !passed.contains(&to.key.1));
        Destination::first(ctx, others, whose, near)
    }
}

fn supports(ctx: &QueryCtx, provider: &str, need: Option<Capability>) -> Result<bool, Error> {
    Ok(match need {
        None => true,
        Some(Capability::Image) => {
            let about = adapters::about(ctx, provider)?;
            about.is_none_or(|about| about.draws_with.is_some())
        }
    })
}

fn destinations(
    ctx: &QueryCtx,
    provider: &str,
    purpose: Purpose<'_>,
    need: Option<Capability>,
) -> Result<Destinations, Error> {
    let mut pool = Destinations::default();
    let mut slots: BTreeMap<Vec<u8>, Option<Placement>> = BTreeMap::new();
    let off = adapters::of(ctx, provider)?.err();
    let supports = supports(ctx, provider, need)?;
    for (key, kept) in ordered(ctx, provider)? {
        if !purpose.wants(&key) {
            continue;
        }
        if !supports {
            pool.unavailable
                .get_or_insert_with(|| none_ready_for(provider, need));
            continue;
        }
        let slot = match slots.get(&kept.node) {
            Some(slot) => slot.clone(),
            None => {
                let slot = halo_queue::placed_on(ctx, &kept.node)?;
                slots.insert(kept.node.clone(), slot.clone());
                slot
            }
        };
        let state = stands(ctx, &key, &kept, slot.as_ref(), off.clone())?;
        let slot = slot.map(|slot| slot.id);
        pool.slots.extend(slot.map(|id| (id, kept.node.clone())));
        pool.without_a_slot |= slot.is_none();
        let is_out = matches!(state, State::Failed(_) | State::Lapsed(_));
        if !is_out {
            pool.in_use.extend(slot.map(|id| (id, kept.node.clone())));
        }
        match (state, slot) {
            (state @ (State::Failed(_) | State::Lapsed(_)), _) => {
                pool.leave_out(key, Kept { state, ..kept });
            }
            (State::Waiting, _) | (State::Ready, None) => {
                pool.checking |= kept.state != State::Waiting;
                pool.waiting_on.push(kept.node);
            }
            (State::Ready, Some(_)) => {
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
                let is_nearly_full = readings::nearly_full(ctx, &key)?;
                let node = kept.node;
                pool.include(Destination { key, node }, limit, is_nearly_full);
            }
        }
    }
    Ok(pool)
}

fn routed(ctx: &ExecCtx, provider: &str, need: Option<Capability>) -> Result<Destinations, Error> {
    let pool = destinations(ctx, provider, Purpose::Route, need)?;
    let another_takes_over = pool.with_much_room() > 0 && !pool.passed_over.is_empty();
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
        None => format!("no ready {provider} account is held by a node model is placed on"),
        Some(Capability::Image) => format!(
            "no ready {provider} account supports image generation on a node model is placed on"
        ),
    }
}

fn none_open_to(ctx: &QueryCtx, provider: &str, whose: Whose) -> Result<String, Error> {
    let whose = match whose {
        Whose::Of(Some(asker)) | Whose::OnTheirOwn { agent: asker, .. } => {
            name_and_number(&ctx.called(asker)?, asker)
        }
        Whose::Of(None) => "one with no account".into(),
        Whose::Anybodys => "anybody".into(),
    };
    Ok(format!(
        "no computer that holds an account of {provider} takes the calls of {whose}"
    ))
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
    whose: Whose,
) -> Result<bool, Error> {
    let others = destinations(ctx, provider, Purpose::HandOn(passing), need)?;
    Ok(others.checking || others.another(ctx, &[], whose, None)?.is_some())
}

/// A request in the clear, before an account takes it.
fn asked_of(provider: String, head: Head, body: Vec<abi::BlobId>) -> Ask {
    Ask {
        account: String::new(),
        provider,
        head,
        body,
        own: Later(None),
    }
}

async fn requested(
    ctx: &Ctx,
    ask: Ask,
    need: Option<Capability>,
    delivery: Delivery,
) -> Result<(), Error> {
    let asker = identity_role::asker(ctx)?;
    let provider = ask.provider.clone();
    let whose = Whose::of(ctx, &ask, asker)?;
    let pool = routed(ctx, &provider, need)?;
    let near = own::near(ctx, &ask)?;
    let held_by = model_wire::budget::account(&ask.head.headers);
    let destination = pool.taken(ctx, whose, near.as_deref(), held_by)?;
    if destination.is_none()
        && let Some(why) = pool.never_takes(ctx, &provider, need, whose).await?
    {
        return Err(why);
    }
    let id = halo_queue::queue_untimed(ctx, abi::encode(&ask), delivery).await?;
    if let Some(capability) = need {
        REQUIREMENTS.put(ctx, &id, &capability);
    }
    if let Some(asker) = asker {
        ASKERS.put(ctx, &id, &asker);
    }
    own::asked(ctx, id, &ask);
    match destination {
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

async fn assigned(ctx: &Ctx, id: u64, ask: Ask, to: Destination) -> Result<(), Error> {
    let taken = Ask {
        account: to.key.1,
        ..ask
    };
    halo_queue::assign_untimed_as(ctx, id, to.node, abi::encode(&taken)).await?;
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
    let need = REQUIREMENTS.get(ctx, &id)?;
    attempts::returned(ctx, id, AttemptState::Returned)?;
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

/// What one sweep settled of the calls that wait: each goes to an account that takes it, ends with
/// why none ever will, or is left waiting.
#[derive(Default)]
struct Sweep {
    arrived: u64,
    returned: u64,
}

impl Sweep {
    fn is_a_page(&self) -> bool {
        self.arrived == u64::from(MAX_PAGE)
    }

    fn told(self) -> (bool, bool) {
        let page = u64::from(MAX_PAGE);
        let over = [self.arrived, self.returned];
        (over != [0; 2], over.contains(&page))
    }

    async fn arrived(
        &mut self,
        ctx: &Ctx,
        pool: &Destinations,
        provider: &str,
        need: Option<Capability>,
        id: u64,
    ) -> Result<(), Error> {
        let whose = Whose::waiting(ctx, id)?;
        let near = own::near_call(ctx, id)?;
        match pool.taken(ctx, whose, near.as_deref(), None)? {
            Some(destination) => waited(ctx, id, destination).await?,
            None => match pool.never_takes(ctx, provider, need, whose).await? {
                Some(why) => waited_in_vain(ctx, id, why.message).await?,
                None => return Ok(()),
            },
        }
        self.arrived += 1;
        Ok(())
    }

    async fn returned(
        &mut self,
        ctx: &Ctx,
        pool: &Destinations,
        provider: &str,
        need: Option<Capability>,
        (account, id): (String, u64),
    ) -> Result<(), Error> {
        let renewing = matches!(ASSIGNMENTS.get(ctx, &id)?, Some(AttemptState::Renewing(_)));
        let mut passed = UNSENT.get(ctx, &id)?.unwrap_or_default();
        if !renewing {
            passed.push(account.clone());
        }
        let whose = Whose::waiting(ctx, id)?;
        let near = own::near_call(ctx, id)?;
        match pool.another(ctx, &passed, whose, near.as_deref())? {
            Some(destination) => waited(ctx, id, destination).await?,
            None if pool.checking => return Ok(()),
            None => {
                let why = match renewing {
                    true => format!(
                        "{REFUSED}: {provider} refused access for account {account} and no replacement or other ready account is available"
                    ),
                    false => none_other_for(provider, need, !pool.limited.is_empty()),
                };
                waited_in_vain(ctx, id, why).await?;
            }
        }
        self.returned += 1;
        Ok(())
    }
}

async fn waited_in_vain(ctx: &Ctx, id: u64, why: String) -> Result<(), Error> {
    if let Some(waiting) = halo_queue::waiting(ctx, id)? {
        unlisted(ctx, &waiting.ask, id)?;
    }
    unanswered(ctx, id, why).await
}

async fn swept_plain(ctx: &Ctx, provider: &str) -> Result<(bool, bool), Error> {
    let pool = routed(ctx, provider, None)?;
    let prefix = provider.to_owned();
    let mut sweep = Sweep::default();
    if pool.settles_arrived() {
        for (_, id) in ARRIVED.scan(ctx, ARRIVED.prefix_of(&prefix))? {
            if sweep.is_a_page() {
                break;
            }
            sweep.arrived(ctx, &pool, provider, None, id).await?;
        }
    }
    let page = u64::from(MAX_PAGE);
    for (_, account, id) in RETURNED.scan(ctx, RETURNED.prefix_of(&prefix).limit(page))? {
        let call = (account, id);
        sweep.returned(ctx, &pool, provider, None, call).await?;
    }
    Ok(sweep.told())
}

async fn swept_for(
    ctx: &Ctx,
    provider: &str,
    capability: Capability,
) -> Result<(bool, bool), Error> {
    let need = Some(capability);
    let pool = routed(ctx, provider, need)?;
    let prefix = (provider.to_owned(), capability as u8);
    let mut sweep = Sweep::default();
    if pool.settles_arrived() {
        for (_, _, id) in ARRIVED_FOR.scan(ctx, ARRIVED_FOR.prefix_of(&prefix))? {
            if sweep.is_a_page() {
                break;
            }
            sweep.arrived(ctx, &pool, provider, need, id).await?;
        }
    }
    let page = u64::from(MAX_PAGE);
    let returned = RETURNED_FOR.prefix_of(&prefix).limit(page);
    for (_, _, account, id) in RETURNED_FOR.scan(ctx, returned)? {
        let call = (account, id);
        sweep.returned(ctx, &pool, provider, need, call).await?;
    }
    Ok(sweep.told())
}

async fn unanswered(ctx: &Ctx, call: u64, why: String) -> Result<(), Error> {
    attempts::forgotten(ctx, call)?;
    halo_queue::fail_queued(ctx, call, why).await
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

async fn given_back(ctx: &Ctx, id: u64, ask: Ask, failing: String) -> Result<(), Error> {
    let need = REQUIREMENTS.get(ctx, &id)?;
    let whose = Whose::of(ctx, &ask, ASKERS.get(ctx, &id)?)?;
    let others = destinations(ctx, &ask.provider, Purpose::HandOn(&ask.account), need)?;
    let passed = UNSENT.get(ctx, &id)?.unwrap_or_default();
    let near = own::near(ctx, &ask)?;
    let next = others.another(ctx, &passed, whose, near.as_deref())?;
    let next = match (next, others.checking) {
        (None, false) => {
            attempts::forgotten(ctx, id)?;
            return halo_queue::answer(ctx, id, Answer::Failed(failing)).await;
        }
        (next, _) => next,
    };
    attempts::returned(ctx, id, AttemptState::Returned)?;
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
        attempts::forgotten(ctx, id)?;
    }
    Ok(())
}

async fn lost(ctx: &Ctx, node: Vec<u8>, limit: u64) -> Result<(), Error> {
    let hex = abi::hex(&node);
    if let Some(slot) = halo_queue::placed_on(ctx, &node)? {
        if steered::told_whom_it_answers(ctx, &slot)? {
            return Ok(());
        }
        return Err(wrong_state(format!(
            "node {hex} still holds model's placement: its calls end by what it sends"
        )));
    }
    if !cleared(ctx, node, limit).await? {
        return Err(not_found(format!(
            "no open call is named to node {hex}, and no queued call is left without an account"
        )));
    }
    Ok(())
}

/// Whether there was anything left of a node that runs model no more.
async fn cleared(ctx: &Ctx, node: Vec<u8>, limit: u64) -> Result<bool, Error> {
    let hex = abi::hex(&node);
    let mut ended = never_checked(ctx, &node)?;
    ended |= steered::taken_off(ctx, &node);
    let limit = limit.clamp(1, u64::from(MAX_PAGE));
    ended |= letting_in::taken_off(ctx, &node, limit)?;
    let page = PageRequest {
        after: None,
        limit: Some(limit),
    };
    let calls = halo_queue::pending_calls(ctx, &node, &page)?;
    let mut left = calls.next.is_some();
    ended |= !calls.items.is_empty();
    for call in calls.items {
        halo_queue::untimed(ctx, call.id).await?;
        attempts::interrupted(ctx, call.id)?;
        let ask = ask_of(&call)?;
        let need = REQUIREMENTS.get(ctx, &call.id)?;
        let returns = match halo_queue::delivered(ctx, call.id)? {
            true => false,
            false => {
                let whose = Whose::of(ctx, &ask, ASKERS.get(ctx, &call.id)?)?;
                another_may_take(ctx, &ask.provider, &ask.account, need, whose)?
            }
        };
        if returns {
            attempts::returned(ctx, call.id, AttemptState::Returned)?;
            halo_queue::put_back_untold(ctx, call.id).await?;
            enqueue_returned(ctx, ask.provider, need, ask.account, call.id);
            continue;
        }
        let why = format!("node {hex} holds model's placement no more");
        attempts::forgotten(ctx, call.id)?;
        halo_queue::lose(ctx, call.id, why).await?;
    }
    let forgets_it = !left && halo_queue::off_the_list(ctx, &node)?;
    if forgets_it {
        left = forgotten(ctx, &node, limit)?;
        ended = true;
    }
    for provider in waited_for(ctx)? {
        ended |= swept(ctx, &provider).await?;
    }
    halo_queue::lost_on(ctx, left, &Op::Lost { node, limit }).await?;
    Ok(ended)
}

/// The providers a call waits for an account of.
fn waited_for(ctx: &QueryCtx) -> Result<BTreeSet<String>, Error> {
    let mut providers = first_of_each(ctx, ARRIVED, |(provider, _)| provider)?;
    providers.extend(first_of_each(ctx, RETURNED, |(provider, _, _)| provider)?);
    providers.extend(first_of_each(ctx, ARRIVED_FOR, |(provider, _, _)| {
        provider
    })?);
    providers.extend(first_of_each(ctx, RETURNED_FOR, |(provider, _, _, _)| {
        provider
    })?);
    Ok(providers)
}

fn waiting_calls(ctx: &QueryCtx) -> Result<Vec<u64>, Error> {
    let arrived = ARRIVED.all(ctx)?.into_iter().map(|(_, id)| id);
    let returned = RETURNED.all(ctx)?.into_iter().map(|(_, _, id)| id);
    let arrived_for = ARRIVED_FOR.all(ctx)?.into_iter().map(|(_, _, id)| id);
    let returned_for = RETURNED_FOR.all(ctx)?.into_iter();
    let returned_for = returned_for.map(|(_, _, _, id)| id);
    let for_any_answer = arrived.chain(returned);
    Ok(for_any_answer
        .chain(arrived_for)
        .chain(returned_for)
        .collect())
}

/// The provider each key begins with, passing over the rest of a provider's keys once one is read.
fn first_of_each<K: KeyCodec>(
    ctx: &QueryCtx,
    calls: Set<K>,
    provider_of: fn(K) -> String,
) -> Result<BTreeSet<String>, Error> {
    let mut found = BTreeSet::new();
    let mut rest = Range::prefix(calls.prefix());
    while let Some(call) = calls.scan(ctx, rest.clone().limit(1))?.pop() {
        let provider = provider_of(call);
        let of_this_one = calls.prefix_of(&provider);
        found.insert(provider);
        let Some(past) = of_this_one.end else { break };
        rest = Range::new(past, rest.end);
    }
    Ok(found)
}

fn forgotten(ctx: &ExecCtx, node: &Vec<u8>, limit: u64) -> Result<bool, Error> {
    let first = PageRequest::first(limit.clamp(1, u64::from(MAX_PAGE)));
    let sealed_to_it = ON_NODE.range_of(ctx, node, &first)?;
    for (_, key) in sealed_to_it.items {
        let kept = kept(ctx, &key)?;
        let_go(ctx, key, kept)?;
    }
    Ok(sealed_to_it.next.is_some())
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

/// How an account stands now, for whoever routes a call by it and whoever reads it: as its row says, unless
/// its node runs model no more or does not let it do what the account needs, or no program here calls its
/// provider (`off`), or its node is still to check it, or its login is being renewed.
fn stands(
    ctx: &QueryCtx,
    key: &Key,
    kept: &Kept,
    slot: Option<&Placement>,
    off: Option<String>,
) -> Result<State, Error> {
    let name = &key.1;
    let Some(slot) = slot else {
        let why = format!("The computer holding {name} no longer runs model");
        return Ok(State::Failed(why));
    };
    let unlet = unlet(ctx, &kept.node, slot, &kept.base, kept.kind)?;
    if !given::is_nothing(&unlet) {
        let does = does(&unlet);
        let why = format!("The computer holding {name} does not let model {does}");
        return Ok(State::Failed(why));
    }
    if let Some(why) = off {
        return Ok(State::Failed(why));
    }
    let may_come_back = match &kept.state {
        State::Ready => !VERIFIED.has(ctx, key),
        State::Lapsed(_) => lapses::awaits_its_renewal(ctx, key)?,
        State::Waiting | State::Failed(_) => false,
    };
    Ok(match may_come_back {
        true => State::Waiting,
        false => kept.state.clone(),
    })
}

fn held(ctx: &QueryCtx, off: &mut Off, key: Key, mut kept: Kept) -> Result<Held, Error> {
    let slot = halo_queue::placed_on(ctx, &kept.node)?;
    kept.state = stands(ctx, &key, &kept, slot.as_ref(), off.why(ctx, &key.0)?)?;
    let limited = Window::of(ctx, &key)?.limit(ctx, &key)?;
    Ok(Held {
        account: account_of(key, kept),
        limited,
    })
}

fn account_of((provider, name): Key, kept: Kept) -> Account {
    Account {
        provider,
        name,
        node: kept.node,
        base: kept.base,
        kind: kept.kind,
        owner: kept.owner,
        state: kept.state,
    }
}

fn accounts(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Held>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    let mut off = Off::default();
    ACCOUNTS
        .range(ctx, &page)?
        .try_map(|(key, kept)| held(ctx, &mut off, key, kept))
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

fn holds_an_account(ctx: &QueryCtx, node: &[u8]) -> Result<bool, Error> {
    let held = ON_NODE.range_of(ctx, &node.to_vec(), &PageRequest::first(1))?;
    Ok(!held.items.is_empty())
}

fn on_node(ctx: &QueryCtx, node: &[u8], page: &PageRequest) -> Result<PageResponse<Held>, Error> {
    let page = page.bounded(u64::from(MAX_PAGE));
    let mut off = Off::default();
    ON_NODE
        .range_of(ctx, &node.to_vec(), &page)?
        .try_map(|(_, key)| held(ctx, &mut off, key.clone(), kept(ctx, &key)?))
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

#[allow(deprecated)]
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
        Op::Report { attempt, .. } => call(
            format!("Report attempt {} of call {}", attempt.turn, attempt.call),
            attempt.call,
        ),
        Op::OwnTold { attempt, .. } => call(
            format!("Have the words of call {}", attempt.call),
            attempt.call,
        ),
        Op::OwnForgotten { agent, talk, .. } => (
            format!("Have the words of talk {talk} of account {agent} no more"),
            Vec::new(),
        ),
        Op::Measured(readings) => (
            format!("Report {} account measurements", readings.len()),
            Vec::new(),
        ),
        Op::Request { provider, body, .. } | Op::RequestFor { provider, body, .. } => (
            format!("Ask {provider}"),
            vec![field("parts", Value::count(body.len() as u64))],
        ),
        Op::CarryOn => (
            "Move model's older rows on by a page".to_owned(),
            Vec::new(),
        ),
        Op::Withdraw { .. } => (
            "Withdraw the calls delivered as named".to_owned(),
            Vec::new(),
        ),
        #[allow(deprecated)]
        Op::Hear => (
            "Do nothing: halo tells model of its computers by itself".to_owned(),
            Vec::new(),
        ),
        Op::Lost { node, limit } => (
            format!("End up to {limit} calls of computer {}", abi::hex(node)),
            Vec::new(),
        ),
        Op::AskUsage => (
            "Ask the computers to read each account's usage".to_owned(),
            Vec::new(),
        ),
        Op::Opener { node, .. } => (
            format!("Give computer {} a key, which is refused", abi::hex(node)),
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
        Op::Hand { .. } => (
            "Hand work to a program, which model refuses".to_owned(),
            Vec::new(),
        ),
        Op::OpenSignIn { .. }
        | Op::FinishSignIn { .. }
        | Op::ReportSignIn { .. }
        | Op::AddKey { .. }
        | Op::AskLogin { .. }
        | Op::ReportLogin { .. } => (
            "Sign in to an AI account by an op, which model refuses".to_owned(),
            Vec::new(),
        ),
        Op::Rejoin { .. } => (
            "Wait again on the call delivered as named".to_owned(),
            Vec::new(),
        ),
        Op::Holds { account, .. } | Op::Renewed { account, .. } => (
            format!("Say which access login {} holds", account.name),
            Vec::new(),
        ),
        Op::Unrenewed { account, .. } => (
            format!("Say login {} got no replacement access token", account.name),
            Vec::new(),
        ),
        Op::Renew { account, .. } => (format!("Have login {} renewed", account.name), Vec::new()),
        Op::Lapsed { account, .. } => (
            format!("Say login {} was refused its renewal", account.name),
            Vec::new(),
        ),
        Op::Join { provider, name, .. } => (format!("Add {provider} account {name}"), Vec::new()),
        Op::Adapt { provider, chosen } => match chosen {
            Some(chosen) => (
                format!("Have {} call {provider}", chosen.program),
                vec![field("code", Value::Hash(chosen.code.digest().to_vec()))],
            ),
            None => (
                format!("Leave {provider} to the program of model's own publisher"),
                Vec::new(),
            ),
        },
        Op::Unroutable { provider } => (
            format!("Move or fail the waiting {provider} calls"),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}

design::sentences!();
