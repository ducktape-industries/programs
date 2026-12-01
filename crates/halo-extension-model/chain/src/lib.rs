//! The model extension's chain side: the accounts each node model runs on holds, added sealed to
//! it by any account (a `<provider>.<n>` name by account n alone) and moved by their adder adding
//! them again; a call goes to an unlimited ready account's node, else the soonest-limited one's.
mod examples;
#[cfg(test)]
mod tests;

use ::program::kernel::error_from;
use ::program::tools::Tools;
use ::program::{
    Awaiting, Ctx, Error, ExecCtx, Program, ProgramId, QueryCtx, already_exists, decoded, invalid,
    not_found, unauthorized, wrong_state,
};
use abi::role::halo::MAX_PAGE;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Map, Set};

pub use contract::*;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Held {
    pub account: Account,
    pub limited: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Adds {
    pub owner: u64,
    pub members: bool,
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
pub enum Query {
    #[ask(Reply::Accounts(PageResponse<crate::Held>))]
    #[tool_query(description = "Every account, by provider and name: its node, base, kind, the account that added it (none for the node owner's), whether it waits for its node, is ready, lapsed or failed, and the time in unix milliseconds it is limited until; a page at a time.", example = crate::examples::accounts)]
    Accounts { page: PageRequest },
    #[ask(Reply::Node(PageResponse<crate::Held>))]
    #[tool_query(description = "The accounts one node holds, as Accounts says them, a page at a time.", example = crate::examples::node)]
    Node { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Sealed(PageResponse<Sealed>))]
    #[tool_query(description = "The accounts added to a node that it has not taken yet, each sealed to its key, a page at a time: what its placement opens.", example = crate::examples::sealed)]
    Sealed { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Members(crate::Adds))]
    #[tool_query(description = "A node's owner and the members switch it last set, which no add reads now: any account adds to a node model runs on.", example = crate::examples::members)]
    Members { node: Vec<u8> },
    #[ask(Reply::Provider(Option<u64>))]
    #[tool_query(description = "The account that holds a provider: the one model's params name for it, or account n for a name `<provider>.<n>`; the only one that adds under a `<provider>.<n>` name, while a bare provider takes any account's; null for a provider no one holds.", example = crate::examples::provider)]
    Provider { name: String },
    #[ask(Reply::Pending(PageResponse<Row>))]
    #[tool_query(description = "The calls named to a node and not answered yet, a page at a time: what its placement answers.", example = crate::examples::pending)]
    Pending { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Ready(u64))]
    #[tool_query(description = "How many of a provider's accounts a call to it may be named to now, each ready and held by a node model is placed on: the unlimited ones, or with none, the one whose limit ends soonest; a call is named to a node while any is.", example = crate::examples::ready)]
    Ready { provider: String },
    #[ask(Reply::Delivering(bool))]
    #[tool_query(description = "Whether a call a program asked with this streaming delivery is still open: its events still come as they are sent.", example = crate::examples::delivering)]
    Delivering {
        requester: ProgramId,
        delivery: Delivery,
    },
    #[ask(Reply::Call(Option<Row>))]
    #[tool_query(description = "A call still open, with the node it is named to; null once it ended.", example = crate::examples::call)]
    Call { id: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Accounts(PageResponse<Held>),
    Node(PageResponse<Held>),
    Sealed(PageResponse<Sealed>),
    Members(Adds),
    Provider(Option<u64>),
    Pending(PageResponse<Row>),
    Ready(u64),
    Delivering(bool),
    Call(Option<Row>),
}

type Key = (String, String);

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Kept {
    node: Vec<u8>,
    base: String,
    kind: Kind,
    owner: Option<u64>,
    state: State,
}

impl Kept {
    pub fn owner(&self) -> Option<u64> {
        self.owner
    }
}

pub const ACCOUNTS: Map<Key, Kept> = Map::new("account/");
pub const ON_NODE: Set<(Vec<u8>, Key)> = Set::new("on/");
pub const SEALED: Map<Key, Vec<u8>> = Map::new("sealed/");
pub const WAITING: Set<(Vec<u8>, Key)> = Set::new("waiting/");
const MEMBERS: Set<Vec<u8>> = Set::new("members/");
const LIMITS: Map<Key, u64> = Map::new("limited/");
const USED: Map<Key, u64> = Map::new("used/");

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
        MEMBERS.table(),
        LIMITS.table(),
        USED.table(),
    ];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Accounts { page } => Ok(Reply::Accounts(accounts(ctx, &page)?)),
            Query::Node { node, page } => Ok(Reply::Node(on_node(ctx, &node, &page)?)),
            Query::Sealed { node, page } => Ok(Reply::Sealed(sealed(ctx, &node, &page)?)),
            Query::Members { node } => Ok(Reply::Members(Adds {
                owner: halo_queue::owner_of(ctx, &node)?,
                members: MEMBERS.has(ctx, &node),
            })),
            Query::Provider { name } => Ok(Reply::Provider(holder(ctx, &name)?)),
            Query::Pending { node, page } => {
                Ok(Reply::Pending(halo_queue::pending(ctx, &node, &page)?))
            }
            Query::Ready { provider } => {
                let destinations = request_destinations(ctx, &provider, None)?;
                Ok(Reply::Ready(destinations.len() as u64))
            }
            Query::Delivering {
                requester,
                delivery,
            } => Ok(Reply::Delivering(halo_queue::delivering(
                ctx, &requester, &delivery,
            )?)),
            Query::Call { id } => Ok(Reply::Call(halo_queue::row(ctx, id)?)),
        }
    }
}

impl Awaiting for Model {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        let expiring = |id| Op::Expire { id };
        match op {
            Op::Add {
                node,
                provider,
                name,
                base,
                kind,
                sealed,
            } => add(&ctx, node, (provider, name), base, kind, sealed),
            Op::Remove { provider, name } => remove(&ctx, (provider, name)),
            Op::Members { node, add } => members(&ctx, node, add),
            Op::Account {
                provider,
                name,
                state,
            } => became(&ctx, (provider, name), state),
            Op::Request {
                provider,
                prefer,
                head,
                body,
                delivery,
                wait,
            } => {
                let (account, node) = picked_for_request(&ctx, &provider, prefer.as_deref())?;
                let ask = Ask {
                    account,
                    provider,
                    head,
                    body,
                };
                let asked = halo_queue::Asked {
                    ask: abi::encode(&ask),
                    node,
                    delivery,
                    wait,
                };
                halo_queue::request(&ctx, asked, expiring).await.map(drop)
            }
            Op::Answer { id, answer } => {
                if let Answer::Output(response) = &answer {
                    clear_the_limit_once_its_provider_answered(&ctx, id, response)?;
                }
                halo_queue::answer(&ctx, id, answer).await
            }
            Op::Events(events) => halo_queue::events(&ctx, events, expiring).await,
            Op::End { id, events, end } => {
                if let End::Complete(response) = &end {
                    clear_the_limit_once_its_provider_answered(&ctx, id, response)?;
                }
                halo_queue::end(&ctx, id, events, end).await
            }
            Op::Limited { id, until } => limited(&ctx, id, until).await,
            Op::Expire { id } => halo_queue::expire(&ctx, id),
            Op::Refused { id, why } => refused(&ctx, id, why).await,
        }
    }
}

fn add(
    ctx: &ExecCtx,
    node: Vec<u8>,
    key: Key,
    base: String,
    kind: Kind,
    sealed: Vec<u8>,
) -> Result<(), Error> {
    let named = !key.0.is_empty() && !key.1.is_empty();
    if !named {
        return Err(invalid("an account names its provider and its own name"));
    }
    if sealed.is_empty() {
        return Err(invalid("an account comes sealed to the node that holds it"));
    }
    if halo_queue::placed_on(ctx, &node)?.is_none() {
        return Err(wrong_state(format!(
            "model is not placed on node {}: an account is added to a node that runs it",
            abi::hex(&node)
        )));
    }
    let sender = ctx.sender_account()?;
    if let Some(whose) = own_of(&key.0).filter(|whose| *whose != sender) {
        return Err(unauthorized(format!(
            "{} is account {whose}'s own name: it alone adds accounts there",
            key.0
        )));
    }
    let node_owner = halo_queue::owner_of(ctx, &node)?;
    let owner = (sender != node_owner).then_some(sender);
    match ACCOUNTS.get(ctx, &key)? {
        Some(kept) => {
            let adder = match kept.owner {
                Some(adder) => adder,
                None => halo_queue::owner_of(ctx, &kept.node)?,
            };
            if adder != sender {
                return Err(already_exists(format!(
                    "{} account {} is account {adder}'s: it adds it again or removes it",
                    key.0, key.1
                )));
            }
            ON_NODE.remove(ctx, &(kept.node.clone(), key.clone()));
            WAITING.remove(ctx, &(kept.node, key.clone()));
        }
        None if provider_accounts(ctx, &key.0)?.len() >= MAX_PAGE as usize => {
            return Err(wrong_state(format!(
                "{} holds {MAX_PAGE} accounts, the one page a call's pick reads",
                key.0
            )));
        }
        None => {}
    }
    let kept = Kept {
        node: node.clone(),
        base,
        kind,
        owner,
        state: State::Waiting,
    };
    ACCOUNTS.put(ctx, &key, &kept);
    ON_NODE.insert(ctx, &(node.clone(), key.clone()));
    SEALED.put(ctx, &key, &sealed);
    WAITING.insert(ctx, &(node, key.clone()));
    LIMITS.remove(ctx, &key);
    Ok(())
}

fn remove(ctx: &ExecCtx, key: Key) -> Result<(), Error> {
    let kept = ACCOUNTS
        .get(ctx, &key)?
        .ok_or_else(|| not_found(format!("no {} account {}", key.0, key.1)))?;
    let sender = ctx.sender_account()?;
    let node_owner = halo_queue::owner_of(ctx, &kept.node)?;
    let allowed = Some(sender) == kept.owner || sender == node_owner;
    if !allowed {
        return Err(unauthorized(format!(
            "{} account {} is removed by the account that added it or its node's owner",
            key.0, key.1
        )));
    }
    ACCOUNTS.remove(ctx, &key);
    ON_NODE.remove(ctx, &(kept.node.clone(), key.clone()));
    SEALED.remove(ctx, &key);
    WAITING.remove(ctx, &(kept.node, key.clone()));
    LIMITS.remove(ctx, &key);
    USED.remove(ctx, &key);
    Ok(())
}

fn holder(ctx: &QueryCtx, provider: &str) -> Result<Option<u64>, Error> {
    let own = own_of(provider);
    if own.is_some() {
        return Ok(own);
    }
    let held = config(ctx)?
        .holders
        .into_iter()
        .find(|(name, _)| name == provider);
    match held {
        Some((_, holder)) => Ok(Some(holder)),
        None => founder(ctx),
    }
}

fn own_of(provider: &str) -> Option<u64> {
    provider
        .split_once('.')
        .and_then(|(_, whose)| whose.parse::<u64>().ok())
}

fn founder(ctx: &QueryCtx) -> Result<Option<u64>, Error> {
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = identity_contract::Query::Founder;
    match ctx.query::<identity_contract::Query, identity_contract::Reply>(identity, &asked)? {
        identity_contract::Reply::Number(founder) => Ok(founder),
        _ => Err(wrong_state("identity answered Founder with another reply")),
    }
}

fn config(ctx: &QueryCtx) -> Result<Config, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = ::programs::Query::Program(ctx.env().program.clone());
    let params = match ctx.query::<::programs::Query, ::programs::Reply>(programs, &asked)? {
        ::programs::Reply::Program { entry, .. } => {
            entry.map(|entry| entry.params).unwrap_or_default()
        }
        _ => return Err(wrong_state("programs answered Program with another reply")),
    };
    match params.is_empty() {
        true => Ok(Config::default()),
        false => decoded(PROGRAM, "Config", &params),
    }
}

fn members(ctx: &ExecCtx, node: Vec<u8>, add: bool) -> Result<(), Error> {
    let owner = halo_queue::owner_of(ctx, &node)?;
    if ctx.sender_account()? != owner {
        return Err(unauthorized(format!(
            "only node {}'s owner, account {owner}, lets members add accounts",
            abi::hex(&node)
        )));
    }
    match add {
        true => MEMBERS.insert(ctx, &node),
        false => MEMBERS.remove(ctx, &node),
    }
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

fn provider_accounts(ctx: &QueryCtx, provider: &str) -> Result<Vec<(Key, Kept)>, Error> {
    let range = ACCOUNTS.prefix_of(&provider.to_owned());
    ACCOUNTS.scan(ctx, range.limit(u64::from(MAX_PAGE)))
}

fn ready(ctx: &QueryCtx, key: &Key, kept: &Kept) -> Result<bool, Error> {
    let now = ctx.env().time;
    let unlimited = LIMITS.get(ctx, key)?.is_none_or(|until| until <= now);
    Ok(kept.state == State::Ready && unlimited)
}

fn ready_ones(
    ctx: &QueryCtx,
    provider: &str,
    prefer: Option<&str>,
    passing: Option<&str>,
) -> Result<Vec<(Key, Vec<u8>)>, Error> {
    let mut ready_ones = Vec::new();
    for (key, kept) in provider_accounts(ctx, provider)? {
        let passed = passing == Some(key.1.as_str());
        if passed || !ready(ctx, &key, &kept)? {
            continue;
        }
        let preferred = prefer == Some(key.1.as_str());
        let used = USED.get(ctx, &key)?;
        ready_ones.push((!preferred, used, key, kept.node));
    }
    ready_ones.sort_by_key(|ready| (ready.0, ready.1));
    let mut placed = Vec::new();
    for (_, _, key, node) in ready_ones {
        if halo_queue::placed_on(ctx, &node)?.is_some() {
            placed.push((key, node));
        }
    }
    Ok(placed)
}

fn soonest_limited_ready_one(
    ctx: &QueryCtx,
    provider: &str,
) -> Result<Option<(Key, Vec<u8>)>, Error> {
    let mut limited_ones = Vec::new();
    for (key, kept) in provider_accounts(ctx, provider)? {
        let Some(until) = LIMITS.get(ctx, &key)? else {
            continue;
        };
        if kept.state == State::Ready {
            let used = USED.get(ctx, &key)?;
            limited_ones.push((until, used, key, kept.node));
        }
    }
    limited_ones.sort_by_key(|limited| (limited.0, limited.1));
    for (_, _, key, node) in limited_ones {
        if halo_queue::placed_on(ctx, &node)?.is_some() {
            return Ok(Some((key, node)));
        }
    }
    Ok(None)
}

fn request_destinations(
    ctx: &QueryCtx,
    provider: &str,
    prefer: Option<&str>,
) -> Result<Vec<(Key, Vec<u8>)>, Error> {
    let unlimited = ready_ones(ctx, provider, prefer, None)?;
    if !unlimited.is_empty() {
        return Ok(unlimited);
    }
    let soonest_limited = soonest_limited_ready_one(ctx, provider)?;
    Ok(soonest_limited.into_iter().collect())
}

fn picked_for_request(
    ctx: &ExecCtx,
    provider: &str,
    prefer: Option<&str>,
) -> Result<(String, Vec<u8>), Error> {
    let destination = request_destinations(ctx, provider, prefer)?
        .into_iter()
        .next();
    used_for_the_call(ctx, provider, destination)
}

fn picked_to_hand_on(
    ctx: &ExecCtx,
    provider: &str,
    passing: &str,
) -> Result<(String, Vec<u8>), Error> {
    let unlimited = ready_ones(ctx, provider, None, Some(passing))?
        .into_iter()
        .next();
    used_for_the_call(ctx, provider, unlimited)
}

fn used_for_the_call(
    ctx: &ExecCtx,
    provider: &str,
    ready: Option<(Key, Vec<u8>)>,
) -> Result<(String, Vec<u8>), Error> {
    let Some((key, node)) = ready else {
        return Err(not_found(format!(
            "no ready {provider} account is held by a node model is placed on"
        )));
    };
    USED.put(ctx, &key, &ctx.env().height);
    Ok((key.1, node))
}

fn ask_of(row: &Row) -> Result<Ask, Error> {
    abi::decode(&row.ask).map_err(error_from)
}

fn this_nodes_call(ctx: &Ctx, id: u64) -> Result<Ask, Error> {
    let row = halo_queue::row(ctx, id)?.ok_or_else(|| not_found(format!("no open call {id}")))?;
    if row.node != ctx.env().signer()? {
        return Err(unauthorized(format!("call {id} is another node's")));
    }
    ask_of(&row)
}

fn provider_answered_2xx(response: &[u8]) -> bool {
    abi::decode::<Response>(response).is_ok_and(|response| (200..300).contains(&response.status))
}

fn clear_the_limit_once_its_provider_answered(
    ctx: &Ctx,
    id: u64,
    response: &[u8],
) -> Result<(), Error> {
    let ask = this_nodes_call(ctx, id)?;
    let key = (ask.provider, ask.account);
    let limited = LIMITS.get(ctx, &key)?.is_some();
    if !limited {
        return Ok(());
    }
    if provider_answered_2xx(response) {
        LIMITS.remove(ctx, &key);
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

async fn limited(ctx: &Ctx, id: u64, until: Option<u64>) -> Result<(), Error> {
    let ask = this_nodes_call(ctx, id)?;
    let key = (ask.provider.clone(), ask.account.clone());
    LIMITS.put(ctx, &key, &until.unwrap_or(u64::MAX));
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

fn held(ctx: &QueryCtx, (provider, name): Key, kept: Kept) -> Result<Held, Error> {
    let limited = LIMITS.get(ctx, &(provider.clone(), name.clone()))?;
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
        Op::Add { provider, name, .. } => (format!("Add {provider} account {name}"), Vec::new()),
        Op::Remove { provider, name } => (format!("Remove {provider} account {name}"), Vec::new()),
        Op::Members { add: true, .. } => ("Let members add accounts".to_owned(), Vec::new()),
        Op::Members { add: false, .. } => ("Stop members adding accounts".to_owned(), Vec::new()),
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
        Op::Expire { id } => call(format!("Expire call {id}"), *id),
        Op::Refused { id, .. } => call(format!("Say call {id}'s account was refused"), *id),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[cfg(feature = "program")]
::program::export_awaiting!(Model);
