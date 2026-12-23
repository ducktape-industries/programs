//! The rank extension's chain side: one network pool of rankers, each added by anyone at an endpoint
//! rank's params name, sealed to a node rank runs on and removed or moved by its adder alone; an ask
//! goes to a ready one on the node whose slot takes it that holds the fewest asks.
#[cfg(test)]
mod tests;

use ::program::kernel::error_from;
use ::program::requires::{Halo, Requires};
use ::program::schema::{Table, joined};
use ::program::tools::Tools;
use ::program::{
    Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx, already_exists, decoded, invalid, not_found,
    unauthorized, wrong_state,
};
use abi::role::halo::{Capability, MAX_PAGE};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use contract::*;
use halo_queue::claimed_owner;
use identity_contract::AccountNumber;
use std::collections::{BTreeMap, BTreeSet};
use store::{Map, Set};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OwnersOffer {
    pub owner: AccountNumber,
    pub rankers: Vec<Ranker>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Kept {
    pub node: Vec<u8>,
    pub url: String,
    pub model: String,
    pub sealed: Vec<u8>,
    pub owner: u64,
    pub state: State,
}

const OFFERS: Map<Vec<u8>, OwnersOffer> = Map::new("offers/");
pub const POOL: Map<String, Kept> = Map::new("pool/");
const ON_NODE: Set<(Vec<u8>, String)> = Set::new("on/");
pub const WAITING: Set<(Vec<u8>, String)> = Set::new("waiting/");
const READY: Set<(Vec<u8>, String)> = Set::new("ready/");
const READY_ON: Set<Vec<u8>> = Set::new("ready_on/");

const NODE_LEFT: &str = "its node no longer runs rank";

pub struct Rank;

const OWN: &[Table] = &[
    OFFERS.table(),
    POOL.table(),
    ON_NODE.table(),
    WAITING.table(),
    READY.table(),
    READY_ON.table(),
];

impl Program for Rank {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        halo: Some(Halo {
            grants: &[Capability::Http, Capability::Secrets, Capability::Submit],
            targets: &[],
            optional: &[],
        }),
    };

    const TABLES: &'static [Table] =
        &joined::<{ OWN.len() + halo_queue::TABLES.len() }>(&[OWN, halo_queue::TABLES]);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Pending { node, page } => {
                Ok(Reply::Pending(halo_queue::pending(ctx, &node, &page)?))
            }
            Query::Request { id } => Ok(Reply::Request(halo_queue::row(ctx, id)?)),
            Query::Pool { page } => {
                let page = page.bounded(u64::from(MAX_PAGE));
                Ok(Reply::Pool(pooled(ctx, POOL.range(ctx, &page)?)?))
            }
            Query::Node { node, page } => {
                let page = page.bounded(u64::from(MAX_PAGE));
                let found = ON_NODE.range_of(ctx, &node, &page)?;
                let found = found.try_map(|(_, name)| {
                    let kept = kept(ctx, &name)?;
                    Ok::<_, Error>((name, kept))
                })?;
                Ok(Reply::Node(pooled(ctx, found)?))
            }
        }
    }
}

impl Awaiting for Rank {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        match op {
            Op::Rank { ask, wait } => ranked(&ctx, ask, Delivery::Whole, wait).await,
            Op::RankNamed { ask, name, wait } => {
                ranked(&ctx, ask, Delivery::Named { name }, wait).await
            }
            Op::Withdraw { name } => {
                let delivery = Delivery::Named { name };
                halo_queue::withdraw_delivering(&ctx, &delivery)
                    .await
                    .map(drop)
            }
            Op::Answer { id, answer } => halo_queue::answer(&ctx, id, answer).await,
            Op::Expire { id } => halo_queue::expire(&ctx, id),
            Op::Add {
                node,
                name,
                url,
                model,
                sealed,
            } => add(&ctx, node, name, url, model, sealed),
            Op::Remove { name } => remove(&ctx, name),
            Op::Ranker { name, seal, state } => became(&ctx, name, seal, state),
            Op::Serving => Err(invalid(
                "Serving is retired: rank passes over no node, so none says it serves again",
            )),
            Op::Migrate { limit } => migrate(&ctx, limit),
            Op::Refused { id, why } => refused(&ctx, id, why).await,
            Op::Lost { node, limit } => lost(&ctx, node, limit).await,
            Op::Hear => hear(&ctx),
        }
    }
}

async fn ranked(ctx: &Ctx, ask: Ask, delivery: Delivery, wait: Option<u64>) -> Result<(), Error> {
    let ask = asked(ask)?;
    let asker = ctx.sender_account().ok();
    let (node, ranker) = chosen(ctx, ask.ranker.as_deref(), asker)?;
    let asked = Asked {
        question: ask.question,
        limit: ask.limit,
        items: ask.items,
        ranker,
    };
    let queued = halo_queue::Asked {
        ask: abi::encode(&asked),
        node,
        delivery,
        wait,
    };
    let expiring = |id| Op::Expire { id };
    halo_queue::request(ctx, queued, expiring).await.map(drop)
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
) -> Result<PageResponse<Pooled>, Error> {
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
        Ok(Pooled {
            name,
            node: kept.node,
            url: kept.url,
            model: kept.model,
            owner: kept.owner,
            state,
        })
    })
}

fn kept(ctx: &QueryCtx, name: &String) -> Result<Kept, Error> {
    POOL.get(ctx, name)?
        .ok_or_else(|| wrong_state(format!("ranker {name} has no row")))
}

fn word(status: &str) -> String {
    status.trim().to_lowercase()
}

fn asked(mut ask: Ask) -> Result<Ask, Error> {
    if ask.question.trim().is_empty() {
        return Err(invalid("question is empty"));
    }
    if ask.limit == 0 {
        return Err(invalid("limit is 0; ask for at least one item"));
    }
    if ask.items.is_empty() {
        return Err(invalid("items is empty"));
    }
    let mut seen = BTreeSet::new();
    for item in &ask.items {
        if !seen.insert(item.id) {
            return Err(invalid(format!("item {} appears twice", item.id)));
        }
    }
    let skipped: Vec<String> = (ask.skip_status.take().unwrap_or_default().iter())
        .map(|status| word(status))
        .collect();
    ask.items
        .retain(|item| !skipped.contains(&word(&item.status)));
    if ask.items.is_empty() {
        return Err(invalid("every item's status is one skip_status skips"));
    }
    Ok(ask)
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

fn handed(name: String, kept: Kept) -> (Vec<u8>, Ranker) {
    let ranker = Ranker {
        name,
        url: kept.url,
        model: kept.model,
        sealed: kept.sealed,
    };
    (kept.node, ranker)
}

fn chosen(
    ctx: &QueryCtx,
    named: Option<&str>,
    asker: Option<AccountNumber>,
) -> Result<(Vec<u8>, Ranker), Error> {
    let labels = config(ctx)?.labels;
    if let Some(name) = named {
        let name = name.to_owned();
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
            "no ranker is ready on a node whose rank slot's terms take this ask",
        )),
    }
}

fn ready_on(ctx: &QueryCtx, node: &[u8]) -> Result<(Vec<u8>, Ranker), Error> {
    let name = first_ready_on(ctx, node)?
        .ok_or_else(|| wrong_state(format!("node {} holds no ready ranker", abi::hex(node))))?;
    let kept = kept(ctx, &name)?;
    Ok(handed(name, kept))
}

fn add(
    ctx: &ExecCtx,
    node: Vec<u8>,
    name: String,
    url: String,
    model: String,
    sealed: Vec<u8>,
) -> Result<(), Error> {
    if name.trim().is_empty() {
        return Err(invalid("a ranker names itself"));
    }
    if sealed.is_empty() {
        return Err(invalid(
            "a ranker's key comes sealed to the node that holds it",
        ));
    }
    let endpoints = config(ctx)?.endpoints;
    if !endpoints.contains(&url) {
        return Err(invalid(format!(
            "{url} is not a jev endpoint rank's params name: a ranker calls one of [{}]",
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
    }
    let kept = Kept {
        node: node.clone(),
        url,
        model,
        sealed,
        owner: sender,
        state: State::Waiting,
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
    POOL.remove(ctx, &name);
    ON_NODE.remove(ctx, &(kept.node.clone(), name.clone()));
    WAITING.remove(ctx, &(kept.node.clone(), name.clone()));
    unreadied(ctx, &kept.node, &name)
}

fn settled(ctx: &ExecCtx, name: &String, mut kept: Kept, state: State) -> Result<(), Error> {
    match state {
        State::Ready => readied(ctx, &kept.node, name),
        State::Waiting | State::Failed(_) => unreadied(ctx, &kept.node, name)?,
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
    let name = asked.ranker.name.clone();
    let held = POOL.get(ctx, &name)?;
    let same = |kept: &Kept| kept.node == signer && kept.sealed == asked.ranker.sealed;
    if let Some(kept) = held.filter(same) {
        let state = State::Failed(format!("jev refused its key: {why}"));
        settled(ctx, &name, kept, state)?;
    }
    match chosen(ctx, None, None) {
        Ok((node, ranker)) => {
            let handed = Asked { ranker, ..asked };
            halo_queue::hand(ctx, id, node, abi::encode(&handed)).map(drop)
        }
        Err(_) => {
            let failed = format!("jev refused ranker {name}'s key ({why}) and no other is ready");
            halo_queue::answer(ctx, id, Answer::Failed(failed)).await
        }
    }
}

async fn lost(ctx: &Ctx, node: Vec<u8>, limit: u64) -> Result<(), Error> {
    let (ids, left) = halo_queue::left_by(ctx, &node, limit)?;
    for id in ids {
        let row =
            halo_queue::row(ctx, id)?.ok_or_else(|| not_found(format!("no open ask {id}")))?;
        let asked: Asked = abi::decode(&row.ask).map_err(error_from)?;
        match chosen(ctx, None, None) {
            Ok((node, ranker)) => {
                let handed = Asked { ranker, ..asked };
                halo_queue::hand_over(ctx, id, node, abi::encode(&handed))?;
            }
            Err(_) => halo_queue::lose_left(ctx, &node, id).await?,
        }
    }
    ctx.set_return_data(abi::encode(&left));
    halo_queue::lost_on(ctx, left, &Op::Lost { node, limit }).await
}

fn hear(ctx: &ExecCtx) -> Result<(), Error> {
    let lost = Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::hear_lost(ctx, &lost)
}

fn migrate(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let page = PageRequest::first(limit.clamp(1, u64::from(MAX_PAGE)));
    let offers = OFFERS.range(ctx, &page)?.items;
    if offers.is_empty() {
        return Err(not_found("no offer is left to move into the pool"));
    }
    let endpoints = config(ctx)?.endpoints;
    for (node, made) in offers {
        OFFERS.remove(ctx, &node);
        if claimed_owner(ctx, &node)? != Some(made.owner) {
            continue;
        }
        for ranker in made.rankers {
            if !endpoints.contains(&ranker.url) {
                return Err(invalid(format!(
                    "ranker {} calls {}, which rank's params do not name",
                    ranker.name, ranker.url
                )));
            }
            moved_into_the_pool(ctx, &node, made.owner, ranker)?;
        }
    }
    Ok(())
}

fn moved_into_the_pool(
    ctx: &ExecCtx,
    node: &[u8],
    owner: AccountNumber,
    ranker: Ranker,
) -> Result<(), Error> {
    let name = ranker.name;
    if POOL.get(ctx, &name)?.is_some() {
        return Err(already_exists(format!(
            "ranker {name} offered on node {} is already in the pool: one of them is removed first",
            abi::hex(node)
        )));
    }
    let kept = Kept {
        node: node.to_vec(),
        url: ranker.url,
        model: ranker.model,
        sealed: ranker.sealed,
        owner,
        state: State::Ready,
    };
    POOL.put(ctx, &name, &kept);
    ON_NODE.insert(ctx, &(node.to_vec(), name.clone()));
    readied(ctx, node, &name);
    Ok(())
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let numbered = |title: String, id: u64| (title, vec![field("ask", Value::count(id))]);
    let named = |title: String| (title, Vec::new());
    let (title, fields) = match op {
        Op::Rank { ask, .. } | Op::RankNamed { ask, .. } => (
            format!("Rank {} items", ask.items.len()),
            vec![field("items", Value::count(ask.items.len() as u64))],
        ),
        Op::Answer { id, .. } => numbered(format!("Answer ask {id}"), *id),
        Op::Expire { id } => numbered(format!("Expire ask {id}"), *id),
        Op::Add { name, .. } => named(format!("Add ranker {name}")),
        Op::Remove { name } => named(format!("Remove ranker {name}")),
        Op::Ranker { name, state, .. } => named(match state {
            State::Waiting => format!("Ranker {name} waits"),
            State::Ready => format!("Ranker {name} is ready"),
            State::Failed(_) => format!("Ranker {name} failed"),
        }),
        Op::Withdraw { .. } => named("End the ask asked under a name".to_owned()),
        Op::Serving => named("A retired word of serving again".to_owned()),
        Op::Hear => named("Hear from halo each node that stops running rank".to_owned()),
        Op::Lost { node, limit } => (
            "Hand on the asks a node left".to_owned(),
            vec![
                field("node", Value::Hash(node.clone())),
                field("limit", Value::count(*limit)),
            ],
        ),
        Op::Migrate { limit } => (
            "Move offers into the pool".to_owned(),
            vec![field("limit", Value::count(*limit))],
        ),
        Op::Refused { id, .. } => numbered(format!("jev refused the key of ask {id}"), *id),
    };
    describe::Description { title, fields }
}
