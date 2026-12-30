//! The rank extension's chain side: one network pool of rankers, each added by anyone at an endpoint
//! rank's params name, sealed to a node rank runs on and removed or moved by its adder alone; an ask
//! goes to a ready one on the node whose slot takes it that holds the fewest asks.
mod by_trait;
#[cfg(test)]
mod tests;
mod upgrade;

use ::program::kernel::error_from;
use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::schema::{Table, joined};
use ::program::tools::Tools;
use ::program::{
    Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx, already_exists, decoded, invalid, not_found,
    unauthorized, wrong_state,
};
use abi::open::{Later, Open};
use abi::role::halo::{Capability, MAX_PAGE};
use awaits_contract::{Ending, Ends as _};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use contract::*;
use identity_contract::AccountNumber;
use std::collections::{BTreeMap, BTreeSet};
use store::{Map, Set};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Kept {
    pub node: Vec<u8>,
    pub url: String,
    pub model: String,
    pub sealed: Vec<u8>,
    pub owner: u64,
    pub state: State,
    pub wire: Later<Wire>,
}

pub const POOL: Map<String, Kept> = Map::new("pool/");
const ON_NODE: Set<(Vec<u8>, String)> = Set::new("on/");
pub const WAITING: Set<(Vec<u8>, String)> = Set::new("waiting/");
const READY: Set<(Vec<u8>, String)> = Set::new("ready/");
const READY_ON: Set<Vec<u8>> = Set::new("ready_on/");

const NODE_LEFT: &str = "its node no longer runs rank";

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
struct AskedBy {
    account: Option<AccountNumber>,
    named: Option<String>,
}

const ASKED_BY: Map<u64, AskedBy> = Map::new("asked_by/");

pub struct Rank;

const OWN: &[Table] = &[
    POOL.table(),
    ON_NODE.table(),
    WAITING.table(),
    READY.table(),
    READY_ON.table(),
    ASKED_BY.table(),
    upgrade::OFFERS.table(),
];

impl Program for Rank {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[],
        halo: Some(Halo {
            grants: &[Capability::Http, Capability::Secrets, Capability::Submit],
            targets: &[],
            optional: &[],
        }),
    };

    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Rank: pending_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Ranking",
        says: "Asks a ranking service which results matter most, for agents that search.",
        works_for: WorksFor::Named,
    });

    const TABLES: &'static [Table] = &joined::<
        { OWN.len() + halo_queue::TABLES.len() + moves::TABLES.len() },
    >(&[OWN, halo_queue::TABLES, moves::TABLES]);
    const WALKS: &'static [&'static str] =
        &moves::names::<{ upgrade::MOVES.len() }>(upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, upgrade::MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, upgrade::carry_on)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Pending { node, page } => {
                Ok(Reply::Pending(halo_queue::pending(ctx, &node, &page)?))
            }
            Query::Request { id } => Ok(Reply::Request(halo_queue::row(ctx, id)?)),
            Query::Rankers { node: None, page } => {
                let page = page.bounded(u64::from(MAX_PAGE));
                Ok(Reply::Rankers(pooled(ctx, POOL.range(ctx, &page)?)?))
            }
            Query::Rankers {
                node: Some(node),
                page,
            } => {
                let page = page.bounded(u64::from(MAX_PAGE));
                let found = ON_NODE.range_of(ctx, &node, &page)?;
                let found = found.try_map(|(_, name)| {
                    let kept = kept(ctx, &name)?;
                    Ok::<_, Error>((name, kept))
                })?;
                Ok(Reply::Rankers(pooled(ctx, found)?))
            }
        }
    }
}

impl Awaiting for Rank {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_queue::signed_by_an_account_or_node(&ctx)?;
        match op {
            Op::Find { ask, name, wait } => found(&ctx, ask, name, wait).await,
            Op::Withdraw { name } => take_back(&ctx, Delivery::Named { name }).await,
            Op::Answer { id, answer } => {
                halo_queue::answer(&ctx, id, answer).await?;
                ASKED_BY.remove(&ctx, &id);
                Ok(())
            }
            Op::Expire { id } => {
                halo_queue::expire(&ctx, id)?;
                ASKED_BY.remove(&ctx, &id);
                Ok(())
            }
            Op::AddRanker {
                node,
                name,
                service,
            } => add(&ctx, node, name, service),
            Op::Remove { name } => remove(&ctx, name),
            Op::Ranker { name, seal, state } => became(&ctx, name, seal, state),
            Op::Refused { id, why } => refused(&ctx, id, why).await,
            Op::Lost { node, limit } => lost(&ctx, node, limit).await,
            Op::Hear => hear(&ctx),
            Op::CarryOn => upgrade::carry_on(&ctx),
        }
    }
}

async fn take_back(ctx: &Ctx, delivery: Delivery) -> Result<(), Error> {
    let id = halo_queue::withdraw_delivering(ctx, &delivery).await?;
    ASKED_BY.remove(ctx, &id);
    Ok(())
}

async fn found(
    ctx: &Ctx,
    ask: Open<Search>,
    name: Option<Vec<u8>>,
    wait: Option<u64>,
) -> Result<(), Error> {
    let (ask, items) = asked(ask)?;
    let asked_by = AskedBy {
        account: ctx.sender_account().ok(),
        named: ask.ranker,
    };
    let (node, ranker, service) = chosen(ctx, &asked_by)?;
    let asked = Asked {
        question: ask.question,
        limit: ask.limit,
        items,
        ranker,
        service,
    };
    let queued = halo_queue::Asked {
        ask: abi::encode(&asked),
        node,
        delivery: name.map_or(Delivery::Whole, |name| Delivery::Named { name }),
        wait,
    };
    let expiring = |id| Op::Expire { id };
    let id = halo_queue::request(ctx, queued, expiring).await?;
    ASKED_BY.put(ctx, &id, &asked_by);
    Ok(())
}

fn config(ctx: &QueryCtx) -> Result<Config, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = ::programs_contract::Query::Program(ctx.env().program.clone());
    match ctx.query::<::programs_contract::Query, ::programs_contract::Reply>(programs, &asked)? {
        ::programs_contract::Reply::Program {
            entry: Some(entry), ..
        } if !entry.params.is_empty() => decoded(PROGRAM, "Config", &entry.params),
        ::programs_contract::Reply::Program { .. } => Ok(Config::default()),
        _ => Err(wrong_state("programs answered Program with another reply")),
    }
}

fn pooled(
    ctx: &QueryCtx,
    found: PageResponse<(String, Kept)>,
) -> Result<PageResponse<Open<Pooled>>, Error> {
    let mut runs_rank = BTreeMap::new();
    found.try_map(|(name, kept)| {
        let runs = match runs_rank.get(&kept.node) {
            Some(runs) => *runs,
            None => {
                let runs = halo_queue::placed_on(ctx, &kept.node)?.is_some();
                runs_rank.insert(kept.node.clone(), runs);
                runs
            }
        };
        let state = match runs {
            true => kept.state,
            false => State::Failed(NODE_LEFT.to_owned()),
        };
        Ok(Open::of(&Pooled {
            name,
            node: kept.node,
            wire: kept.wire.0,
            url: kept.url,
            model: kept.model,
            owner: kept.owner,
            state,
        }))
    })
}

fn kept(ctx: &QueryCtx, name: &String) -> Result<Kept, Error> {
    POOL.get(ctx, name)?
        .ok_or_else(|| wrong_state(format!("ranker {name} has no row")))
}

fn asked(ask: Open<Search>) -> Result<(Search, Vec<Candidate>), Error> {
    let ask = ask.read().ok_or_else(|| invalid("the ask does not read"))?;
    if ask.question.trim().is_empty() {
        return Err(invalid("question is empty"));
    }
    if ask.limit == 0 {
        return Err(invalid("limit is 0; ask for at least one item"));
    }
    if ask.items.is_empty() {
        return Err(invalid("items is empty"));
    }
    let items: Option<Vec<Candidate>> = ask.items.iter().map(Open::read).collect();
    let items = items.ok_or_else(|| invalid("an item does not read"))?;
    let mut seen = BTreeSet::new();
    for item in &items {
        if !seen.insert(&item.key) {
            return Err(invalid(format!("item {} appears twice", item.key)));
        }
    }
    Ok((ask, items))
}

fn usable(
    ctx: &QueryCtx,
    kept: &Kept,
    labels: &[String],
    asker: Option<AccountNumber>,
) -> Result<bool, Error> {
    Ok(kept.state == State::Ready && serves(ctx, &kept.node, labels, asker)?)
}

fn serves(
    ctx: &QueryCtx,
    node: &[u8],
    labels: &[String],
    asker: Option<AccountNumber>,
) -> Result<bool, Error> {
    if halo_queue::placed_on(ctx, node)?.is_none() {
        return Ok(false);
    }
    Ok(halo_queue::terms_on(ctx, node)?.takes(labels, asker))
}

fn first_ready_on(ctx: &QueryCtx, node: &[u8]) -> Result<Option<String>, Error> {
    let found = READY.range_of(ctx, &node.to_vec(), &PageRequest::first(1))?;
    Ok(found.items.into_iter().next().map(|(_, name)| name))
}

fn handed(name: String, kept: Kept) -> (Vec<u8>, String, Service) {
    let service = Service {
        wire: kept.wire.0,
        url: kept.url,
        model: kept.model,
        sealed: kept.sealed,
    };
    (kept.node, name, service)
}

fn chosen(ctx: &QueryCtx, asked_by: &AskedBy) -> Result<(Vec<u8>, String, Service), Error> {
    let labels = config(ctx)?.labels;
    let asker = asked_by.account;
    if let Some(name) = asked_by.named.clone() {
        return match POOL.get(ctx, &name)? {
            Some(kept) if usable(ctx, &kept, &labels, asker)? => Ok(handed(name, kept)),
            _ => Err(not_found(format!(
                "ranker {name} is not ready on a node whose rank slot's terms take this ask"
            ))),
        };
    }
    let mut least: Option<(u64, Vec<u8>)> = None;
    let mut page = PageRequest::first(MAX_PAGE.into());
    loop {
        let found = READY_ON.range(ctx, &page)?;
        for node in found.items {
            if !serves(ctx, &node, &labels, asker)? {
                continue;
            }
            let fewer_than = least
                .as_ref()
                .map_or(u64::from(MAX_PAGE), |(open, _)| *open);
            let open = halo_queue::held(ctx, &node, fewer_than)?;
            if open == 0 {
                return ready_on(ctx, &node);
            }
            let fewest = least.is_none() | (open < fewer_than);
            if fewest {
                least = Some((open, node));
            }
        }
        let Some(next) = found.next else {
            break;
        };
        page = PageRequest::resume(Some(next), MAX_PAGE.into());
    }
    match least {
        Some((_, node)) => ready_on(ctx, &node),
        None => Err(not_found(
            "no ranker is ready to take this ask: Rankers lists the pool, which a new network starts without, and AddRanker adds one. Until then read the items themselves",
        )),
    }
}

fn ready_on(ctx: &QueryCtx, node: &[u8]) -> Result<(Vec<u8>, String, Service), Error> {
    let name = first_ready_on(ctx, node)?
        .ok_or_else(|| wrong_state(format!("node {} holds no ready ranker", abi::hex(node))))?;
    let kept = kept(ctx, &name)?;
    Ok(handed(name, kept))
}

fn add(ctx: &ExecCtx, node: Vec<u8>, name: String, service: Open<Service>) -> Result<(), Error> {
    let Service {
        wire,
        url,
        model,
        sealed,
    } = (service.read()).ok_or_else(|| invalid("the ranker's service does not read"))?;
    if name.trim().is_empty() {
        return Err(invalid("a ranker names itself"));
    }
    if sealed.is_empty() {
        return Err(invalid(
            "a ranker's key comes sealed to the node that holds it",
        ));
    }
    let endpoints = match wire {
        Wire::Jev => config(ctx)?.endpoints,
        Wire::Other(wire) => {
            return Err(invalid(format!(
                "this network's rank speaks no wire {wire}"
            )));
        }
    };
    if !endpoints.contains(&url) {
        return Err(invalid(format!(
            "{url} is not an address rank's params name for {wire:?}: a ranker calls one of [{}]",
            endpoints.join(", ")
        )));
    }
    if halo_queue::placed_on(ctx, &node)?.is_none() {
        return Err(wrong_state(format!(
            "rank is not placed on node {}: a ranker is added to a node that runs it",
            abi::hex(&node)
        )));
    }
    let sender = ctx.sender_account()?;
    if let Some(kept) = POOL.get(ctx, &name)? {
        if kept.owner != sender {
            return Err(already_exists(format!(
                "ranker {name} is account {}'s: it adds it again or removes it",
                kept.owner
            )));
        }
        ON_NODE.remove(ctx, &(kept.node.clone(), name.clone()));
        WAITING.remove(ctx, &(kept.node.clone(), name.clone()));
        unreadied(ctx, &kept.node, &name)?;
        ctx.end(&name, withdrawn(&name, "added again"))?;
    }
    ctx.ending(Ending::later(&name, None))?;
    let kept = Kept {
        node: node.clone(),
        url,
        model,
        sealed,
        owner: sender,
        state: State::Waiting,
        wire: Later(wire),
    };
    POOL.put(ctx, &name, &kept);
    ON_NODE.insert(ctx, &(node.clone(), name.clone()));
    WAITING.insert(ctx, &(node, name));
    Ok(())
}

fn remove(ctx: &ExecCtx, name: String) -> Result<(), Error> {
    let kept = POOL
        .get(ctx, &name)?
        .ok_or_else(|| not_found(format!("no ranker {name}")))?;
    if ctx.sender_account()? != kept.owner {
        return Err(unauthorized(format!(
            "ranker {name} is removed by account {}, which added it",
            kept.owner
        )));
    }
    let_go(ctx, name, &kept.node)
}

fn let_go(ctx: &ExecCtx, name: String, node: &[u8]) -> Result<(), Error> {
    POOL.remove(ctx, &name);
    ON_NODE.remove(ctx, &(node.to_vec(), name.clone()));
    WAITING.remove(ctx, &(node.to_vec(), name.clone()));
    unreadied(ctx, node, &name)?;
    ctx.end(&name, withdrawn(&name, "removed"))
}

fn withdrawn(name: &str, how: &str) -> awaits_contract::WorkEnd {
    let said = format!("ranker {name} was {how} before its node said it ready");
    awaits_contract::WorkEnd::withdrawn(said)
}

fn settled(ctx: &ExecCtx, name: &String, mut kept: Kept, state: State) -> Result<(), Error> {
    match &state {
        State::Ready => {
            readied(ctx, &kept.node, name);
            let ready = format!("ranker {name} is ready");
            ctx.end(name, awaits_contract::WorkEnd::done(ready))?;
        }
        State::Failed(why) => {
            unreadied(ctx, &kept.node, name)?;
            let failed = format!("ranker {name} failed: {why}");
            ctx.end(name, awaits_contract::WorkEnd::failed(failed))?;
        }
        State::Waiting => unreadied(ctx, &kept.node, name)?,
    }
    kept.state = state;
    POOL.put(ctx, name, &kept);
    Ok(())
}

fn readied(ctx: &ExecCtx, node: &[u8], name: &str) {
    READY.insert(ctx, &(node.to_vec(), name.to_owned()));
    READY_ON.insert(ctx, &node.to_vec());
}

fn unreadied(ctx: &ExecCtx, node: &[u8], name: &str) -> Result<(), Error> {
    READY.remove(ctx, &(node.to_vec(), name.to_owned()));
    if first_ready_on(ctx, node)?.is_none() {
        READY_ON.remove(ctx, &node.to_vec());
    }
    Ok(())
}

fn became(ctx: &ExecCtx, name: String, seal: [u8; 32], state: State) -> Result<(), Error> {
    let kept = POOL
        .get(ctx, &name)?
        .ok_or_else(|| not_found(format!("no ranker {name}")))?;
    if ctx.env().signer()? != kept.node {
        return Err(unauthorized(format!(
            "ranker {name} is said of by its node alone"
        )));
    }
    if ctx.sha256(kept.sealed.clone()) != seal {
        return Err(wrong_state(format!(
            "ranker {name} was added again since its node opened that seal"
        )));
    }
    if state == State::Waiting {
        return Err(invalid("a node says a ranker ready or failed"));
    }
    WAITING.remove(ctx, &(kept.node.clone(), name.clone()));
    settled(ctx, &name, kept, state)
}

async fn refused(ctx: &Ctx, id: u64, why: String) -> Result<(), Error> {
    let row = halo_queue::row(ctx, id)?.ok_or_else(|| not_found(format!("no open ask {id}")))?;
    let signer = ctx.env().signer()?;
    if row.node != signer {
        return Err(unauthorized(format!("ask {id} is another node's")));
    }
    let asked: Asked = abi::decode(&row.ask).map_err(error_from)?;
    let name = asked.ranker.clone();
    let held = POOL.get(ctx, &name)?;
    let same = |kept: &Kept| kept.node == signer && kept.sealed == asked.service.sealed;
    if let Some(kept) = held.filter(same) {
        let state = State::Failed(format!("its service refused its key: {why}"));
        settled(ctx, &name, kept, state)?;
    }
    let asked_by = ASKED_BY.get(ctx, &id)?.unwrap_or_default();
    let failed = match asked_by.named {
        Some(_) => {
            format!("the service of ranker {name}, which this ask named, refused its key ({why})")
        }
        None => match chosen(ctx, &asked_by) {
            Ok((node, ranker, service)) => {
                let handed = Asked {
                    ranker,
                    service,
                    ..asked
                };
                return halo_queue::hand(ctx, id, node, abi::encode(&handed)).map(drop);
            }
            Err(_) => {
                format!("ranker {name}'s service refused its key ({why}) and no other is ready")
            }
        },
    };
    halo_queue::answer(ctx, id, Answer::Failed(failed)).await?;
    ASKED_BY.remove(ctx, &id);
    Ok(())
}

fn never_checked(ctx: &ExecCtx, node: &Vec<u8>) -> Result<(), Error> {
    for (_, name) in WAITING.scan(ctx, WAITING.prefix_of(node))? {
        let said = format!("ranker {name} was not checked: its node runs rank no more");
        ctx.end(&name, awaits_contract::WorkEnd::failed(said))?;
    }
    Ok(())
}

async fn lost(ctx: &Ctx, node: Vec<u8>, limit: u64) -> Result<(), Error> {
    if halo_queue::placed_on(ctx, &node)?.is_none() {
        never_checked(ctx, &node)?;
    }
    let (ids, mut left) = halo_queue::left_by(ctx, &node, limit)?;
    for id in ids {
        let row =
            halo_queue::row(ctx, id)?.ok_or_else(|| not_found(format!("no open ask {id}")))?;
        let asked: Asked = abi::decode(&row.ask).map_err(error_from)?;
        let asked_by = ASKED_BY.get(ctx, &id)?.unwrap_or_default();
        match chosen(ctx, &asked_by) {
            Ok((node, ranker, service)) => {
                let handed = Asked {
                    ranker,
                    service,
                    ..asked
                };
                halo_queue::hand_over(ctx, id, node, abi::encode(&handed))?;
            }
            Err(_) => {
                halo_queue::lose_left(ctx, &node, id).await?;
                ASKED_BY.remove(ctx, &id);
            }
        }
    }
    if halo_queue::off_the_list(ctx, &node)? {
        let first = PageRequest::first(limit.clamp(1, u64::from(MAX_PAGE)));
        let sealed_to_it = ON_NODE.range_of(ctx, &node, &first)?;
        for (_, name) in sealed_to_it.items {
            let_go(ctx, name, &node)?;
        }
        left |= sealed_to_it.next.is_some();
    }
    halo_queue::lost_on(ctx, left, &Op::Lost { node, limit }).await?;
    ctx.set_return_data(abi::encode(&left));
    Ok(())
}

fn hear(ctx: &ExecCtx) -> Result<(), Error> {
    let lost = Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::hear_lost(ctx, &lost)
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let numbered = |title: String, id: u64| (title, vec![field("ask", Value::count(id))]);
    let named = |title: String| (title, Vec::new());
    let (title, fields) = match op {
        Op::Find { ask, .. } => {
            let items = ask.read().map_or(0, |ask| ask.items.len() as u64);
            (
                format!("Rank {items} items"),
                vec![field("items", Value::count(items))],
            )
        }
        Op::Answer { id, .. } => numbered(format!("Answer ask {id}"), *id),
        Op::Expire { id } => numbered(format!("Expire ask {id}"), *id),
        Op::AddRanker { name, .. } => named(format!("Add ranker {name}")),
        Op::Remove { name } => named(format!("Remove ranker {name}")),
        Op::Ranker { name, state, .. } => named(match state {
            State::Waiting => format!("Ranker {name} waits"),
            State::Ready => format!("Ranker {name} is ready"),
            State::Failed(_) => format!("Ranker {name} failed"),
        }),
        Op::Withdraw { .. } => named("End the ask asked under a name".to_owned()),
        Op::CarryOn => named("Move the next page of rank's older rows".to_owned()),
        Op::Hear => named("Hear from halo each node that stops running rank".to_owned()),
        Op::Lost { node, limit } => (
            "Hand on the asks a node left".to_owned(),
            vec![
                field("node", Value::Hash(node.clone())),
                field("limit", Value::count(*limit)),
            ],
        ),
        Op::Refused { id, .. } => numbered(format!("The key of ask {id} was refused"), *id),
    };
    describe::Description { title, fields }
}
