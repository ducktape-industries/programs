//! Model's network pool: each account is sealed to a node. A request goes to the first unlimited
//! account, or the one whose limit ends soonest. Availability counts only unlimited accounts.
mod examples;
#[cfg(test)]
mod tests;

use ::program::kernel::error_from;
use ::program::tools::Tools;
use ::program::{
    Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, ProgramId, QueryCtx,
    already_exists, decoded, invalid, not_found, unauthorized, wrong_state,
};
use abi::role::halo::MAX_PAGE;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use model_wire::adapt::Provider;
use std::collections::BTreeMap;
use store::{Item, Map, Set};

pub use contract::*;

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
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Accounts(PageResponse<crate::Held>))]
    #[tool_query(description = "Every account, by provider and name: its node, base, kind, the account that added it, whether it waits for its node, is ready, lapsed or failed, and the time in unix milliseconds it is limited until; a page at a time.", example = crate::examples::accounts)]
    Accounts { page: PageRequest },
    #[ask(Reply::Node(PageResponse<crate::Held>))]
    #[tool_query(description = "The accounts one node holds, as Accounts says them, a page at a time.", example = crate::examples::node)]
    Node { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Sealed(PageResponse<Sealed>))]
    #[tool_query(description = "The accounts added to a node that it has not taken yet, each sealed to its key, a page at a time: what its placement opens.", example = crate::examples::sealed)]
    Sealed { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Pending(PageResponse<Row>))]
    #[tool_query(description = "The calls named to a node and not answered yet that were asked with an expiry, each with its expiry entry, a page at a time; Calls answers every call named to a node.", example = crate::examples::pending)]
    Pending { node: Vec<u8>, page: PageRequest } = 5,
    #[ask(Reply::Ready(u64))]
    #[tool_query(description = "How many of a provider's accounts a call to it may be named to now, each ready and held by a node model is placed on that has heard its calls: the unlimited ones, or with none, the one whose limit ends soonest; a call is named to a node while any is.", example = crate::examples::ready)]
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
    #[ask(Reply::Usage(PageResponse<crate::AccountUse>))]
    #[tool_query(description = "Every account's usage as its provider last answered its node, or why the node could not read it, with when it read (0 for never), and how many calls it answered with a 2xx and times its provider limited it since model began counting; a page at a time.", example = crate::examples::usage)]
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
    #[ask(Reply::Order(Vec<String>))]
    #[tool_query(description = "A provider's account names in the order model asks them: the order Order sets, each added at its end, then any it does not list, by name; at most the one page a call's pick reads.", example = crate::examples::order)]
    Order { provider: String },
    #[ask(Reply::Owners(Option<u64>))]
    #[tool_query(description = "The ownership group SetOwners named, whose members alone order model's accounts; null while none is named.", example = crate::examples::owners)]
    Owners,
    #[ask(Reply::Availability(crate::Availability))]
    #[tool_query(description = "How many accounts can answer now; otherwise the opening or usage wait, earliest reset in Unix milliseconds (null if unknown), failure or empty pool. Known uses the last reading. Refresh requests a fresh check of logins: on NeedsUsage send AskUsage once and query with After that height, waiting on model writes while still needed.", example = crate::examples::availability)]
    Availability { provider: String, usage: UsageCheck },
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
pub const ON_NODE: Set<(Vec<u8>, Key)> = Set::new("on/");
pub const SEALED: Map<Key, Vec<u8>> = Map::new("sealed/");
pub const WAITING: Set<(Vec<u8>, Key)> = Set::new("waiting/");
const LIMITS: Map<Key, u64> = Map::new("limited/");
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
    ];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn reply(_ctx: &ExecCtx, _id: &MessageId, _outcome: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Accounts { page } => Ok(Reply::Accounts(accounts(ctx, &page)?)),
            Query::Node { node, page } => Ok(Reply::Node(on_node(ctx, &node, &page)?)),
            Query::Sealed { node, page } => Ok(Reply::Sealed(sealed(ctx, &node, &page)?)),
            Query::Pending { node, page } => {
                Ok(Reply::Pending(halo_queue::pending(ctx, &node, &page)?))
            }
            Query::Ready { provider } => {
                let pool = destinations(ctx, &provider, Purpose::Route)?;
                Ok(Reply::Ready(pool.routable()))
            }
            Query::Availability { provider, usage } => {
                let pool = destinations(ctx, &provider, Purpose::Check(usage))?;
                Ok(Reply::Availability(pool.availability(ctx.env().height)))
            }
            Query::Delivering {
                requester,
                delivery,
            } => Ok(Reply::Delivering(halo_queue::delivering(
                ctx, &requester, &delivery,
            )?)),
            Query::Call { id } => Ok(Reply::Call(halo_queue::row(ctx, id)?)),
            Query::Usage { page } => Ok(Reply::Usage(usage_of(ctx, &page)?)),
            Query::Answerers { page } => Ok(Reply::Answerers(answerers(ctx, &page)?)),
            Query::Opener => Ok(Reply::Opener(config(ctx)?.opener)),
            Query::Order { provider } => Ok(Reply::Order(names(&ordered(ctx, &provider)?))),
            Query::Owners => Ok(Reply::Owners(OWNERS.get(ctx)?)),
            Query::Calls { node, page } => {
                Ok(Reply::Calls(halo_queue::pending_calls(ctx, &node, &page)?))
            }
        }
    }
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
                    base,
                    kind,
                    sealed,
                    allow_failure: false,
                };
                register(&ctx, node, [one], Existing::Replace).map(drop)
            }
            Op::AddMany { node, accounts } => {
                let results = register(&ctx, node, accounts, Existing::Keep)?;
                ctx.set_return_data(abi::encode(&results));
                Ok(())
            }
            Op::Remove { provider, name } => remove(&ctx, (provider, name)),
            Op::Account {
                provider,
                name,
                state,
            } => became(&ctx, (provider, name), state),
            Op::Request {
                provider,
                prefer: _,
                head,
                body,
                delivery,
                wait: _,
            } => {
                let (account, node) = picked_for_request(&ctx, &provider)?;
                let ask = Ask {
                    account,
                    provider,
                    head,
                    body,
                };
                let called = halo_queue::Called {
                    ask: abi::encode(&ask),
                    node,
                    delivery,
                };
                halo_queue::call(&ctx, called).map(drop)
            }
            Op::Answer { id, .. }
            | Op::End { id, .. }
            | Op::Limited { id, .. }
            | Op::Refused { id, .. }
                if halo_queue::left(&ctx, id)? =>
            {
                Ok(())
            }
            Op::Answer { id, answer } => {
                if let Answer::Output(response) = &answer {
                    heard_its_provider_answer(&ctx, id, response)?;
                }
                halo_queue::answer(&ctx, id, answer).await
            }
            Op::Events(events) => match still_its(&ctx, events)? {
                Some(events) => halo_queue::events(&ctx, events, |id| Op::Expire { id }).await,
                None => Ok(()),
            },
            Op::End { id, events, end } => {
                if let End::Complete(response) = &end {
                    heard_its_provider_answer(&ctx, id, response)?;
                }
                halo_queue::end(&ctx, id, events, end).await
            }
            Op::Limited { id, until } => limited(&ctx, id, until).await,
            Op::Expire { .. } => Ok(()),
            Op::Refused { id, why } => refused(&ctx, id, why).await,
            Op::Serving => Err(invalid(
                "Serving is retired: model passes no node over, so no node serves again",
            )),
            Op::Migrate { limit } => migrate(&ctx, limit),
            Op::AskUsage => ask_usage(&ctx),
            Op::Usage(read) => heard_usage(&ctx, read),
            Op::Withdraw { delivery } => withdrawn(&ctx, delivery).await,
            Op::Rejoin { delivery } => halo_queue::rejoin(&ctx, &delivery).map(drop),
            Op::Lost { node, limit } => lost(&ctx, node, limit).await,
            Op::Opener { node, key, sealed } => opener(&ctx, node, key, sealed),
            Op::Order { provider, name, at } => reorder(&ctx, (provider, name), at),
            Op::SetOwners { group } => set_owners(&ctx, group),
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
        if !halo_queue::left(ctx, event.id)? {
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

fn provider_of(base: &str) -> Result<&'static str, Error> {
    Provider::serving(base).map(Provider::word).ok_or_else(|| {
        invalid(format!(
            "{base} is no provider's: an account calls api.anthropic.com, api.openai.com or chatgpt.com"
        ))
    })
}

#[derive(Clone, Copy)]
enum Existing {
    Replace,
    Keep,
}

fn register(
    ctx: &ExecCtx,
    node: Vec<u8>,
    accounts: impl IntoIterator<Item = Addition>,
    existing: Existing,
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
            Some(_) if matches!(existing, Existing::Keep) => {
                results.push(Registration::Kept);
                continue;
            }
            Some(kept) => {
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
        WINDOWS.remove(ctx, &key);
        USAGE.remove(ctx, &key);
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
    ON_NODE.remove(ctx, &(kept.node.clone(), key.clone()));
    SEALED.remove(ctx, &key);
    WAITING.remove(ctx, &(kept.node, key.clone()));
    LIMITS.remove(ctx, &key);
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

fn became(ctx: &ExecCtx, key: Key, state: State) -> Result<(), Error> {
    let mut kept = ACCOUNTS
        .get(ctx, &key)?
        .ok_or_else(|| not_found(format!("no {} account {}", key.0, key.1)))?;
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
    SEALED.remove(ctx, &key);
    WAITING.remove(ctx, &(kept.node.clone(), key.clone()));
    kept.state = state;
    ACCOUNTS.put(ctx, &key, &kept);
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
    first: Option<Destination>,
    count: u64,
    soonest: Option<(u64, Destination)>,
    waiting: bool,
    needs_usage: bool,
    unavailable: Option<String>,
}

impl Destinations {
    fn routable(&self) -> u64 {
        self.count.max(u64::from(self.soonest.is_some()))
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
            self.first.get_or_insert(destination);
            self.count += 1;
            return;
        };
        let earlier = self.soonest.as_ref().is_none_or(|(best, _)| until < *best);
        if earlier {
            self.soonest = Some((until, destination));
        }
    }
}

fn destinations(
    ctx: &QueryCtx,
    provider: &str,
    purpose: Purpose<'_>,
) -> Result<Destinations, Error> {
    let mut pool = Destinations::default();
    for (key, kept) in ordered(ctx, provider)? {
        if matches!(purpose, Purpose::HandOn(passing) if passing == key.1) {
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

fn picked_for_request(ctx: &ExecCtx, provider: &str) -> Result<(String, Vec<u8>), Error> {
    let pool = destinations(ctx, provider, Purpose::Route)?;
    let destination = pool.first.or_else(|| pool.soonest.map(|(_, seat)| seat));
    used_for_the_call(provider, destination)
}

fn picked_to_hand_on(
    ctx: &ExecCtx,
    provider: &str,
    passing: &str,
) -> Result<(String, Vec<u8>), Error> {
    let unlimited = destinations(ctx, provider, Purpose::HandOn(passing))?.first;
    used_for_the_call(provider, unlimited)
}

fn used_for_the_call(
    provider: &str,
    ready: Option<(Key, Vec<u8>)>,
) -> Result<(String, Vec<u8>), Error> {
    let Some((key, node)) = ready else {
        return Err(not_found(format!(
            "no ready {provider} account is held by a node model is placed on"
        )));
    };
    Ok((key.1, node))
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

fn provider_answered_2xx(response: &[u8]) -> bool {
    abi::decode::<Response>(response).is_ok_and(|response| (200..300).contains(&response.status))
}

fn heard_its_provider_answer(ctx: &Ctx, id: u64, response: &[u8]) -> Result<(), Error> {
    let ask = this_nodes_call(ctx, id)?;
    let key = (ask.provider, ask.account);
    if !provider_answered_2xx(response) {
        return Ok(());
    }
    let still_held = ACCOUNTS.get(ctx, &key)?.is_some();
    if !still_held {
        return Ok(());
    }
    if LIMITS.get(ctx, &key)?.is_some() {
        LIMITS.remove(ctx, &key);
    }
    let mut window = Window::of(ctx, &key)?;
    window.full_until = None;
    window.answered_at = Some(ctx.env().time);
    WINDOWS.put(ctx, &key, &window);
    count(ctx, &key, |counts| counts.answered += 1)
}

fn count(ctx: &ExecCtx, key: &Key, change: impl FnOnce(&mut Counts)) -> Result<(), Error> {
    let mut counts = COUNTS.get(ctx, key)?.unwrap_or_default();
    change(&mut counts);
    COUNTS.put(ctx, key, &counts);
    Ok(())
}

fn ask_usage(ctx: &ExecCtx) -> Result<(), Error> {
    USAGE_ASKED.put(ctx, &ctx.env().height);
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
        if on_this_node {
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

async fn handed_on(ctx: &Ctx, id: u64, ask: Ask, none_ready: String) -> Result<(), Error> {
    match picked_to_hand_on(ctx, &ask.provider, &ask.account) {
        Ok((account, node)) => {
            let handed = Ask { account, ..ask };
            halo_queue::hand(ctx, id, node, abi::encode(&handed)).map(drop)
        }
        Err(_) => halo_queue::answer(ctx, id, Answer::Failed(none_ready)).await,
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
        halo_queue::cut(ctx, id, format!("{sender} withdrew call {id}")).await?;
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
    let calls = halo_queue::pending_calls(ctx, &node, &page)?.items;
    if calls.is_empty() {
        return Err(not_found(format!("no open call is named to node {hex}")));
    }
    for call in calls {
        halo_queue::untimed(ctx, call.id).await?;
        let ask = ask_of(&call)?;
        let to = match halo_queue::delivered(ctx, call.id)? {
            true => None,
            false => picked_to_hand_on(ctx, &ask.provider, &ask.account).ok(),
        };
        match to {
            Some((account, to)) => {
                let handed = abi::encode(&Ask { account, ..ask });
                halo_queue::hand_over(ctx, call.id, to, handed)?;
            }
            None => {
                let why = format!("node {hex} holds model's placement no more");
                halo_queue::lose(ctx, call.id, why).await?;
            }
        }
    }
    Ok(())
}

async fn limited(ctx: &Ctx, id: u64, until: Option<u64>) -> Result<(), Error> {
    let ask = this_nodes_call(ctx, id)?;
    let key = (ask.provider.clone(), ask.account.clone());
    let still_held = ACCOUNTS.get(ctx, &key)?.is_some();
    if still_held {
        LIMITS.put(ctx, &key, &until.unwrap_or(u64::MAX));
        count(ctx, &key, |counts| counts.limited += 1)?;
    }
    let none_ready = format!(
        "{LIMITED}: {} limited account {} and no other is ready",
        ask.provider, ask.account
    );
    handed_on(ctx, id, ask, none_ready).await
}

async fn refused(ctx: &Ctx, id: u64, why: String) -> Result<(), Error> {
    let ask = this_nodes_call(ctx, id)?;
    let key = (ask.provider.clone(), ask.account.clone());
    let signer = ctx.env().signer()?;
    let kept = ACCOUNTS.get(ctx, &key)?;
    if let Some(mut kept) = kept.filter(|kept| kept.node == signer) {
        kept.state = State::Lapsed(why.clone());
        ACCOUNTS.put(ctx, &key, &kept);
    }
    let none_ready = format!(
        "{REFUSED}: {} refused account {} ({why}) and no other is ready",
        ask.provider, ask.account
    );
    handed_on(ctx, id, ask, none_ready).await
}

fn held(ctx: &QueryCtx, key: Key, kept: Kept) -> Result<Held, Error> {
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
        Op::Add { name, .. } => (format!("Add account {name}"), Vec::new()),
        Op::AddMany { accounts, .. } => {
            (format!("Add {} model accounts", accounts.len()), Vec::new())
        }
        Op::Remove { provider, name } => (format!("Remove {provider} account {name}"), Vec::new()),
        Op::Account { provider, name, .. } => (
            format!("Say what became of {provider} account {name}"),
            Vec::new(),
        ),
        Op::Request { provider, body, .. } => (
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
    };
    describe::Description { title, fields }
}
