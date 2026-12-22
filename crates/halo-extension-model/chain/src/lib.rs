//! Model's network pool: each account is sealed to a node. A request waits in a queue until a node
//! takes it under the first unlimited account it holds, or the one whose limit ends soonest.
//! Availability counts only unlimited accounts.
mod attempts;
mod readings;

pub use attempts::{ASSIGNMENTS, Assignment, AttemptState};
use readings::EVIDENCE;
pub use readings::{CHECKS, Check};
mod examples;
mod status;
mod ways;

pub use status::{AccountStatus, Generation, NUMBER, registered};
use status::{LABELS, LAST_NUMBER, number};
#[cfg(test)]
mod tests;

use ::program::kernel::{Range, error_from};
use ::program::tools::Tools;
use ::program::{
    Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, ProgramId, QueryCtx,
    already_exists, decoded, invalid, not_found, unauthorized, wrong_state,
};
use abi::role::halo::MAX_PAGE;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use model_wire::adapt::{Credential, Provider};
use scheduler_contract::Schedule;
use std::collections::BTreeMap;
use store::{Item, KeyCodec, Map, Set};

pub use contract::*;
pub use halo_queue::{OpenCall, Queued};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Held {
    pub account: Account,
    pub limited: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AccountUse {
    pub provider: String,
    pub name: String,
    pub reading: Option<Reading>,
    pub at: u64,
    pub answered: u64,
    pub limited: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LimitReason {
    pub provider: String,
    pub name: String,
    pub until: Option<u64>,
    pub limit: Option<Limit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum UsageCheck {
    Known,
    Refresh,
    After(u64),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Availability {
    Available(u64),
    Waiting { after: u64 },
    NeedsUsage { after: u64 },
    Limited { until: Option<u64> },
    Unavailable(String),
    Missing,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Model)]
#[answers]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[reads(ACCOUNTS, VERIFIED, WINDOWS, USAGE, LIMITS)]
    #[ask(Reply::Accounts(PageResponse<crate::Held>))]
    #[tool_query(description = "Every account, by provider and name: its node, base, kind, the account that added it, whether it waits for its node, is ready, lapsed or failed, and the time in unix milliseconds it is limited until; a page at a time.", example = crate::examples::accounts)]
    Accounts { page: PageRequest },
    #[reads(ACCOUNTS, ON_NODE, VERIFIED, WINDOWS, USAGE, LIMITS)]
    #[ask(Reply::Node(PageResponse<crate::Held>))]
    #[tool_query(description = "The accounts one node holds, as Accounts says them, a page at a time.", example = crate::examples::node)]
    Node { node: Vec<u8>, page: PageRequest },
    #[reads(ACCOUNTS, WAITING, SEALED)]
    #[ask(Reply::Sealed(PageResponse<Sealed>))]
    #[tool_query(description = "The accounts added to a node that it has not taken yet, each sealed to its key, a page at a time: what its placement opens.", example = crate::examples::sealed)]
    Sealed { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Pending(PageResponse<Row>))]
    #[tool_query(description = "The calls named to a node and not answered yet that were asked with an expiry, each with its expiry entry, a page at a time; Calls answers every call named to a node.", example = crate::examples::pending)]
    Pending { node: Vec<u8>, page: PageRequest } = 5,
    #[ask(Reply::Ready(u64))]
    #[tool_query(description = "How many of a provider's accounts a call to it may be named to now, each ready and held by a node model is placed on that has heard its calls: the unlimited ones, or with none, the one whose limit ends soonest; a call is taken from the queue while any is.", example = crate::examples::ready)]
    Ready { provider: String },
    #[ask(Reply::Delivering(bool))]
    #[tool_query(description = "Whether a call a program asked with this streaming delivery is still open: its events still come as they are sent.", example = crate::examples::delivering)]
    Delivering {
        requester: ProgramId,
        delivery: Delivery,
    },
    #[ask(Reply::Call(Option<Row>))]
    #[tool_query(description = "A call asked with an expiry and still open, with its expiry entry; null once it ended or when it was asked without one. Calls answers every call named to a node.", example = crate::examples::call)]
    Call { id: u64 },
    #[reads(ACCOUNTS, USAGE, COUNTS)]
    #[ask(Reply::Usage(PageResponse<crate::AccountUse>))]
    #[tool_query(description = "Every account's usage as its provider last answered its node, or why the node could not read it, with when it read (0 for never), and the original cumulative counters by name (historically 2xx answers, now confirmed successful uses, and provider limits); a page at a time.", example = crate::examples::usage)]
    Usage { page: PageRequest },
    #[ask(Reply::Answerers(PageResponse<Vec<u8>>))]
    #[tool_query(description = "The nodes that answer model calls now, each holding at least one account and with model placed on it, by key, a page at a time; a node whose accounts span two pages is answered on both.", example = crate::examples::answerers)]
    Answerers { page: PageRequest },
    #[ask(Reply::Calls(PageResponse<Call>))]
    #[tool_query(description = "The calls named to a node and not answered yet, a page at a time: what its placement answers.", example = crate::examples::calls)]
    Calls { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Opener(Option<[u8; 32]>))]
    #[tool_query(description = "The opener key model's params name, set by the validators' vote: a picture meant for model is sealed to it, and only the nodes model is placed on hold its secret; null while the params name none.", example = crate::examples::opener)]
    Opener,
    #[reads(ACCOUNTS, ORDER)]
    #[ask(Reply::Order(Vec<String>))]
    #[tool_query(description = "A provider's account names in the order model asks them: the order Order sets, each added at its end, then any it does not list, by name; at most the one page a call's pick reads.", example = crate::examples::order)]
    Order { provider: String },
    #[reads(OWNERS)]
    #[ask(Reply::Owners(Option<u64>))]
    #[tool_query(description = "The ownership group SetOwners named, whose members alone order model's accounts; null while none is named.", example = crate::examples::owners)]
    Owners,
    #[ask(Reply::Availability(crate::Availability))]
    #[tool_query(description = "How many accounts can answer now; otherwise the opening or usage wait, earliest reset in Unix milliseconds (null if unknown), failure or empty pool. Known uses the last reading. Refresh requests a fresh check of logins: on NeedsUsage send AskUsage once and query with After that height, waiting on model writes while still needed.", example = crate::examples::availability)]
    Availability { provider: String, usage: UsageCheck },
    #[ask(Reply::Queued(PageResponse<halo_queue::Queued>))]
    #[tool_query(description = "The calls waiting in the queue, named to no node yet, oldest first, a page at a time: each call's id, its requester, its ask and delivery, and the height it began to wait at.", example = crate::examples::queued)]
    Queued { page: PageRequest },
    #[reads(
        ACCOUNTS, NUMBER, LABELS, VERIFIED, WINDOWS, USAGE, LIMITS, COUNTS, CHECKS, EVIDENCE
    )]
    #[ask(Reply::Status(PageResponse<crate::AccountStatus>))]
    #[tool_query(description = "Shared account facts as of the query. Each row is one registration, not a promise to select it. Read Order for configured order. Named quota periods retain individual dates, extra provider fields are the last supplementary set. An inherited full-until has no matching old period left. Times are Unix milliseconds, zero reset and the maximum restriction mean unknown; usage is in millionths. Reading issues no provider requests.", example = crate::examples::status)]
    Status { page: PageRequest },
    #[reads(ACCOUNTS, LIMITS, REASONS)]
    #[ask(Reply::Limits(PageResponse<crate::LimitReason>))]
    #[tool_query(description = "Each account's limit as its provider stated it when it refused a call: until when the account is refused (unix milliseconds; null when it is not refused now) and which limit the provider said was hit (item: the window's name as its usage names it, null when the provider named none) with the provider's words; a page at a time.", example = crate::examples::limits)]
    Limits { page: PageRequest },
    #[ask(Reply::AvailabilityFor(crate::Availability))]
    #[tool_query(description = "Same as Availability, filtered to accounts of provider whose credential kind supports capability (such as image generation).", example = crate::examples::availability_for)]
    AvailabilityFor {
        provider: String,
        capability: Capability,
        usage: UsageCheck,
    },
    #[ask(Reply::Ways(PageResponse<crate::sign_in::Offered>))]
    #[tool_query(description = "Every way a person gives model's pool an account, by provider: a key the provider issues (plan false) or a plan's browser sign-in (plan true, with the provider's terms when it names them), a page at a time. SignIn opens a plan's sign-in page; the account is then made on the sign-in lane of the node that will hold it.", example = crate::examples::ways)]
    Ways { page: PageRequest },
    #[ask(Reply::SignIn(Option<crate::sign_in::Opening>))]
    #[tool_query(description = "The page a plan's sign-in opens for the PKCE challenge (base64url SHA-256 of the verifier), state and nonce its signer drew, and the loopback address it returns to on the signer's computer (empty: the page shows a code to paste instead); null for a way that is no plan. The returned address or pasted code goes, sealed with the verifier, to the node's sign-in lane.", example = crate::examples::sign_in)]
    SignIn {
        provider: String,
        way: String,
        challenge: String,
        state: String,
        nonce: String,
    },
    #[ask(Reply::DeliveringCalls(PageResponse<halo_queue::OpenCall>))]
    #[tool_query(description = "The calls a program asked with this streaming delivery that are still open, a page at a time: each call's id, the node it is named to (null while it waits in the queue) and the height it was named to that node or began to wait at. Read by the delivery, so it costs the same however many calls other requesters have open; Delivering says only whether there is one, and Calls and Queued answer every requester's calls whole.", example = crate::examples::delivering_calls)]
    DeliveringCalls {
        requester: ProgramId,
        delivery: Delivery,
        page: PageRequest,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Accounts(PageResponse<Held>),
    Node(PageResponse<Held>),
    Sealed(PageResponse<Sealed>),
    Pending(PageResponse<Row>) = 5,
    Ready(u64),
    Delivering(bool),
    Call(Option<Row>),
    Usage(PageResponse<AccountUse>),
    Answerers(PageResponse<Vec<u8>>),
    Calls(PageResponse<Call>),
    Opener(Option<[u8; 32]>),
    Order(Vec<String>),
    Owners(Option<u64>),
    Availability(Availability),
    Queued(PageResponse<halo_queue::Queued>),
    Status(PageResponse<AccountStatus>),
    Limits(PageResponse<LimitReason>),
    AvailabilityFor(Availability),
    Ways(PageResponse<crate::sign_in::Offered>),
    SignIn(Option<crate::sign_in::Opening>),
    DeliveringCalls(PageResponse<halo_queue::OpenCall>),
}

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
const ORDER: Map<String, Vec<String>> = Map::new("order/");
const OWNERS: Item<u64> = Item::new("owners");
pub const ARRIVED: Set<(String, u64)> = Set::new("arrived/");
pub const RETURNED: Set<(String, String, u64)> = Set::new("returned/");
const ARRIVED_FOR: Set<(String, u8, u64)> = Set::new("arrived_for/");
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
    answered_at: Option<u64>,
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

impl Program for Model {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    const TABLES: &'static [::program::schema::Table] = &[
        ACCOUNTS.table(),
        ON_NODE.table(),
        SEALED.table(),
        WAITING.table(),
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
        OWNERS.table(),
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
    ];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    ::program::answers!(Query);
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
    Answerers(ctx, request) => answerers(ctx, &request.page),
    Opener(ctx, _) => Ok(config(ctx)?.opener),
    Order(ctx, request) => Ok(names(&ordered(ctx, &request.provider)?)),
    Owners(ctx, _) => OWNERS.get(ctx),
    Calls(ctx, request) => halo_queue::pending_calls(ctx, &request.node, &request.page),
    Queued(ctx, request) => halo_queue::queued(ctx, &request.page),
    Ways(ctx, request) => ways::ways(ctx, &request.page),
    SignIn(_ctx, request) => Ok(ways::opening(
        &request.provider,
        &request.way,
        &request.challenge,
        &request.state,
        &request.nonce,
    )),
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
            Op::OpenLanes => open_lanes(&ctx).await,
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
            Op::SetOwners { group } => set_owners(&ctx, group),
            Op::Unroutable { provider } => unroutable(&ctx, &provider).await,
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

fn opener(ctx: &ExecCtx, node: Vec<u8>, key: [u8; 32], sealed: Vec<u8>) -> Result<(), Error> {
    let Some(named) = config(ctx)?.opener else {
        return Err(wrong_state(
            "model's params name no opener key: the validators' vote sets one",
        ));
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
    let signer = ctx.env().signer()?;
    let from_a_model_node =
        signer.as_slice() != node.as_slice() && halo_queue::placed_on(ctx, &signer)?.is_some();
    let its_owner = ctx.sender_account().ok() == Some(halo_queue::owner_of(ctx, &node)?);
    if !from_a_model_node && !its_owner {
        return Err(unauthorized(format!(
            "only another node model is placed on, or node {}'s owner, gives it the opener",
            abi::hex(&node)
        )));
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

fn set_owners(ctx: &ExecCtx, group: u64) -> Result<(), Error> {
    programs::by_the_vote_or_the_names_holder(ctx, "names model's owners group")?;
    let guardian = ctx.env().role(abi::role::OWNERSHIP)?.clone();
    let asked = ownership::Query::Group { id: group };
    match ctx.query::<ownership::Query, ownership::Reply>(&guardian, &asked)? {
        ownership::Reply::Group(Some(_)) => {}
        ownership::Reply::Group(None) => {
            return Err(not_found(format!("ownership has no group {group}")));
        }
        other => return Err(::program::unexpected_reply(&guardian, "Group", &other)),
    }
    OWNERS.put(ctx, &group);
    Ok(())
}

async fn open_lanes(ctx: &Ctx) -> Result<(), Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let program = ctx.env().program.clone();
    for name in [login::lane(&program), sign_in::lane(&program)] {
        let listed = halo_contract::Query::Lane { name: name.clone() };
        match ctx.query(halo.clone(), &listed)? {
            halo_contract::Reply::Lane(Some(_)) => {}
            halo_contract::Reply::Lane(None) => {
                let open = halo_contract::Op::Open {
                    name,
                    cap: halo_contract::Class::Client,
                };
                ctx.call_raw(halo.clone(), abi::encode(&open)).await?;
            }
            other => return Err(::program::unexpected_reply(&halo, "Lane", &other)),
        }
    }
    Ok(())
}

fn provider_of(base: &str) -> Result<&'static str, Error> {
    Provider::serving(base).map(Provider::word).ok_or_else(|| {
        let hosts = Provider::hosts().join(", ");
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
        LIMITS.remove(ctx, &key);
        REASONS.remove(ctx, &key);
        WINDOWS.remove(ctx, &key);
        USAGE.remove(ctx, &key);
        VERIFIED.remove(ctx, &key);
        EVIDENCE.remove(ctx, &key);
        status::added(ctx, &key, existing)?;
        results.push(Registration::Added);
    }
    for (provider, order) in orders {
        put_order(ctx, provider, &order);
    }
    Ok(results)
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
        .ok_or_else(|| not_found(format!("no {} account {}", key.0, key.1)))?;
    if ctx.sender_account()? != kept.owner {
        return Err(unauthorized(format!(
            "{} account {} is removed by account {}, which added it",
            key.0, key.1, kept.owner
        )));
    }
    ACCOUNTS.remove(ctx, &key);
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
    WINDOWS.remove(ctx, &key);
    USED.remove(ctx, &key);
    USAGE.remove(ctx, &key);
    COUNTS.remove(ctx, &key);
    let order = names(&ordered(ctx, &key.0)?);
    put_order(ctx, &key.0, &order);
    Ok(())
}

fn reorder(ctx: &ExecCtx, key: Key, at: u64) -> Result<(), Error> {
    if ACCOUNTS.get(ctx, &key)?.is_none() {
        return Err(not_found(format!("no {} account {}", key.0, key.1)));
    }
    let Some(group) = OWNERS.get(ctx)? else {
        return Err(wrong_state(
            "no owners group is named: SetOwners names the group that orders model's accounts",
        ));
    };
    let sender = ctx.sender_account()?;
    if !ownership::acts_for(ctx, &ownership::Party::Group(group), sender)? {
        return Err(unauthorized(format!(
            "{} account {} is moved by a member of owners group {group} alone",
            key.0, key.1
        )));
    }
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
    kept.state = state;
    ACCOUNTS.put(ctx, &key, &kept);
    if kept.state != State::Ready {
        CHECKS.remove(ctx, &(kept.node, key));
    } else if first_ready {
        readings::request(ctx, &key, &kept)?;
    }
    Ok(())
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
}

#[derive(Default)]
struct Destinations {
    unlimited: Vec<Destination>,
    count: u64,
    soonest: Option<(u64, Destination)>,
    waiting: bool,
    checking: bool,
    needs_usage: bool,
    unavailable: Option<String>,
}

impl Destinations {
    fn routable(&self) -> u64 {
        self.count.max(u64::from(self.soonest.is_some()))
    }

    fn takes_calls(&self) -> bool {
        self.routable() != 0 || self.checking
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

    fn include(&mut self, destination: Destination, limit: Option<u64>) {
        let Some(until) = limit else {
            self.unlimited.push(destination);
            self.count += 1;
            return;
        };
        let earlier = self.soonest.as_ref().is_none_or(|(best, _)| until < *best);
        if earlier {
            self.soonest = Some((until, destination));
        }
    }

    fn taken(&self, returner: Option<&str>) -> Option<Destination> {
        let another = |(key, _): &&Destination| returner != Some(key.1.as_str());
        let unlimited = self.unlimited.iter().find(another);
        let may_be_limited = returner.is_none() && self.unlimited.is_empty();
        let soonest = self.soonest.as_ref().filter(|_| may_be_limited);
        unlimited.or(soonest.map(|(_, seat)| seat)).cloned()
    }

    fn stranded(&self, provider: &str) -> Option<Range> {
        if self.checking {
            return None;
        }
        match self.unlimited.as_slice() {
            [] => Some(RETURNED.prefix_of(&provider.to_owned())),
            [(only, _)] => Some(RETURNED.prefix_of(only)),
            _ => None,
        }
    }

    fn stranded_for(&self, provider: &str, capability: Capability) -> Option<Range> {
        if self.checking {
            return None;
        }
        let tag = capability as u8;
        match self.unlimited.as_slice() {
            [] => Some(RETURNED_FOR.prefix_of(&(provider.to_owned(), tag))),
            [(only, _)] => Some(RETURNED_FOR.prefix_of(&(only.0.clone(), tag, only.1.clone()))),
            _ => None,
        }
    }
}

fn credential_of(kind: Kind) -> Credential {
    match kind {
        Kind::Grant => Credential::Login,
        Kind::None | Kind::Key => Credential::Key,
    }
}

fn supports(provider: &str, kind: Kind, need: Option<Capability>) -> bool {
    match need {
        None => true,
        Some(Capability::Image) => {
            Provider::named(provider).is_some_and(|p| p.draws_with(credential_of(kind)))
        }
    }
}

fn destinations(
    ctx: &QueryCtx,
    provider: &str,
    purpose: Purpose<'_>,
    need: Option<Capability>,
) -> Result<Destinations, Error> {
    let mut pool = Destinations::default();
    for (key, kept) in ordered(ctx, provider)? {
        if matches!(purpose, Purpose::HandOn(passing) if passing == key.1) {
            continue;
        }
        if !supports(provider, kept.kind, need) {
            pool.unavailable
                .get_or_insert_with(|| none_ready_for(provider, need));
            continue;
        }
        if halo_queue::placed_on(ctx, &kept.node)?.is_none() {
            pool.unavailable
                .get_or_insert_with(|| format!("The node holding {} no longer runs model", key.1));
            continue;
        }
        match kept.state {
            State::Failed(why) | State::Lapsed(why) => {
                pool.unavailable.get_or_insert(why);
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

fn none_ready_for(provider: &str, need: Option<Capability>) -> String {
    match need {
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
    let pool = destinations(ctx, &provider, Purpose::Route, need)?;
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
    match pool.taken(None) {
        Some(destination) => assigned(ctx, id, ask, destination).await,
        None => {
            enqueue_arrived(ctx, provider, need, id);
            Ok(())
        }
    }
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
    let pool = destinations(ctx, provider, Purpose::Route, None)?;
    let prefix = provider.to_owned();
    let mut moved = 0;
    if let Some(destination) = pool.taken(None) {
        let arrived = ARRIVED.scan(ctx, ARRIVED.prefix_of(&prefix).limit(page))?;
        for (_, id) in arrived {
            moved += 1;
            waited(ctx, id, destination.clone()).await?;
        }
    }
    let returned = RETURNED.scan(ctx, RETURNED.prefix_of(&prefix).limit(page))?;
    for (_, returner, id) in returned {
        let Some(destination) = pool.taken(Some(returner.as_str())) else {
            continue;
        };
        moved += 1;
        waited(ctx, id, destination).await?;
    }
    let returned_failed = match pool.stranded(provider) {
        Some(stranded) => {
            let why = none_other_for(provider, None, pool.soonest.is_some());
            failed(ctx, RETURNED, stranded, |key| key.2, why).await?
        }
        None => 0,
    };
    let arrived_failed = match pool.takes_calls() {
        false => {
            let all = ARRIVED.prefix_of(&prefix);
            let why = none_ready_for(provider, None);
            failed(ctx, ARRIVED, all, |key| key.1, why).await?
        }
        true => 0,
    };
    let changed = moved + returned_failed + arrived_failed != 0;
    let more = moved.max(returned_failed).max(arrived_failed) == page;
    Ok((changed, more))
}

async fn swept_for(
    ctx: &Ctx,
    provider: &str,
    capability: Capability,
) -> Result<(bool, bool), Error> {
    let page = u64::from(MAX_PAGE);
    let pool = destinations(ctx, provider, Purpose::Route, Some(capability))?;
    let prefix = (provider.to_owned(), capability as u8);
    let mut moved = 0;
    if let Some(destination) = pool.taken(None) {
        let arrived = ARRIVED_FOR.scan(ctx, ARRIVED_FOR.prefix_of(&prefix).limit(page))?;
        for (_, _, id) in arrived {
            moved += 1;
            waited(ctx, id, destination.clone()).await?;
        }
    }
    let returned = RETURNED_FOR.scan(ctx, RETURNED_FOR.prefix_of(&prefix).limit(page))?;
    for (_, _, returner, id) in returned {
        let Some(destination) = pool.taken(Some(returner.as_str())) else {
            continue;
        };
        moved += 1;
        waited(ctx, id, destination).await?;
    }
    let returned_failed = match pool.stranded_for(provider, capability) {
        Some(stranded) => {
            let why = none_other_for(provider, Some(capability), pool.soonest.is_some());
            failed(ctx, RETURNED_FOR, stranded, |key| key.3, why).await?
        }
        None => 0,
    };
    let arrived_failed = match pool.takes_calls() {
        false => {
            let all = ARRIVED_FOR.prefix_of(&prefix);
            let why = none_ready_for(provider, Some(capability));
            failed(ctx, ARRIVED_FOR, all, |key| key.2, why).await?
        }
        true => 0,
    };
    let changed = moved + returned_failed + arrived_failed != 0;
    let more = moved.max(returned_failed).max(arrived_failed) == page;
    Ok((changed, more))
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
        let call = id(&key);
        ASSIGNMENTS.remove(ctx, &call);
        REQUIREMENTS.remove(ctx, &call);
        halo_queue::fail_queued(ctx, call, why.clone()).await?;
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
    let next = match (others.unlimited.first().cloned(), others.checking) {
        (None, false) => {
            ASSIGNMENTS.remove(ctx, &id);
            REQUIREMENTS.remove(ctx, &id);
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
        ASSIGNMENTS.remove(ctx, &id);
        match halo_queue::waiting(ctx, id)? {
            Some(waiting) => {
                unlisted(ctx, &waiting.ask, id)?;
                REQUIREMENTS.remove(ctx, &id);
                halo_queue::withdraw(ctx, id, why).await?;
            }
            None => {
                REQUIREMENTS.remove(ctx, &id);
                halo_queue::cut(ctx, id, why).await?;
            }
        }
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
    let page = PageRequest {
        after: None,
        limit: Some(limit.clamp(1, u64::from(MAX_PAGE))),
    };
    let calls = halo_queue::pending_calls(ctx, &node, &page)?;
    let left = calls.next.is_some();
    let mut ended = !calls.items.is_empty();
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
        ASSIGNMENTS.remove(ctx, &call.id);
        REQUIREMENTS.remove(ctx, &call.id);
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

fn held(ctx: &QueryCtx, key: Key, mut kept: Kept) -> Result<Held, Error> {
    let unchecked = kept.state == State::Ready && !VERIFIED.has(ctx, &key);
    if unchecked {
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
        Op::SetOwners { group } => (format!("Name group {group} the owners"), Vec::new()),
        Op::Rejoin { .. } => (
            "Wait again on the call delivered as named".to_owned(),
            Vec::new(),
        ),
        Op::Unroutable { provider } => (
            format!("Move or fail the waiting {provider} calls"),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}
