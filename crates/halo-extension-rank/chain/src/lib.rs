//! The rank extension's chain side: a program's ask, checked and stripped of the items its
//! skip_status names, goes to a placed node whose rank slot's terms take its params' labels and
//! that offers its ranker, one whose last ask expired only when no other does; its answer or expiry answers.
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use ::program::schema::Return;
use ::program::tools::{Described, Tools};
use ::program::{
    Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx, decoded, invalid, not_found, unauthorized,
    wrong_state,
};
use abi::role::halo::MAX_PAGE;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use halo_queue::{claimed_owner, owner_of};
use identity_contract::AccountNumber;
use store::{Map, Set};

pub use contract::*;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OwnersOffer {
    pub owner: AccountNumber,
    pub rankers: Vec<Ranker>,
}

const OFFERS: Map<Vec<u8>, OwnersOffer> = Map::new("offers/");
const STALLED: Set<Vec<u8>> = Set::new("stalled/");

pub struct Rank;

impl Program for Rank {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    const RETURNS: &'static [Return] = <Op as Described>::RETURNS;

    const TABLES: &'static [::program::schema::Table] = &[OFFERS.table(), STALLED.table()];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Pending { node, page } => {
                Ok(Reply::Pending(halo_queue::pending(ctx, &node, &page)?))
            }
            Query::Request { id } => Ok(Reply::Request(halo_queue::row(ctx, id)?)),
            Query::Rankers { node } => {
                Ok(Reply::Rankers(honoured(ctx, &node)?.unwrap_or_default()))
            }
            Query::Offers { page } => {
                let page = page.bounded(u64::from(MAX_PAGE));
                let found = OFFERS.range(ctx, &page)?;
                let mut items = Vec::with_capacity(found.items.len());
                for (node, made) in found.items {
                    if claimed_owner(ctx, &node)? == Some(made.owner) {
                        let rankers = made.rankers;
                        items.push(Offered { node, rankers });
                    }
                }
                Ok(Reply::Offers(PageResponse {
                    height: found.height,
                    items,
                    next: found.next,
                }))
            }
        }
    }
}

impl Awaiting for Rank {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        let expiring = |id| Op::Expire { id };
        match op {
            Op::Rank { ask, wait } => {
                let ask = kept(ask)?;
                let asker = ctx.sender_account().ok();
                let (node, ranker) = chosen(&ctx, ask.ranker.as_deref(), asker)?;
                let asked = Asked {
                    question: ask.question,
                    limit: ask.limit,
                    items: ask.items,
                    ranker,
                };
                let queued = halo_queue::Asked {
                    ask: abi::encode(&asked),
                    node,
                    delivery: Delivery::Whole,
                    wait,
                };
                halo_queue::request(&ctx, queued, expiring).await.map(drop)
            }
            Op::Offer { node, rankers } => offer(&ctx, node, rankers),
            Op::Answer { id, answer } => {
                let node = asked_of(&ctx, id)?;
                halo_queue::answer(&ctx, id, answer).await?;
                STALLED.remove(&ctx, &node);
                Ok(())
            }
            Op::Expire { id } => {
                let node = asked_of(&ctx, id)?;
                halo_queue::expire(&ctx, id)?;
                STALLED.insert(&ctx, &node);
                Ok(())
            }
        }
    }
}

fn asked_of(ctx: &QueryCtx, id: u64) -> Result<Vec<u8>, Error> {
    let row = halo_queue::row(ctx, id)?.ok_or_else(|| not_found(format!("no open ask {id}")))?;
    Ok(row.node)
}

fn config(ctx: &QueryCtx) -> Result<Config, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = ::programs::Query::Program(ctx.env().program.clone());
    match ctx.query::<::programs::Query, ::programs::Reply>(programs, &asked)? {
        ::programs::Reply::Program {
            entry: Some(entry), ..
        } => decoded(PROGRAM, "Config", &entry.params),
        ::programs::Reply::Program { entry: None, .. } => Ok(Config::default()),
        _ => Err(wrong_state("programs answered Program with another reply")),
    }
}

fn honoured(ctx: &QueryCtx, node: &[u8]) -> Result<Option<Vec<Ranker>>, Error> {
    let Some(made) = OFFERS.get(ctx, &node.to_vec())? else {
        return Ok(None);
    };
    let current = claimed_owner(ctx, node)? == Some(made.owner);
    Ok(current.then_some(made.rankers))
}

fn word(status: &str) -> String {
    status.trim().to_lowercase()
}

fn kept(mut ask: Ask) -> Result<Ask, Error> {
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

fn chosen(
    ctx: &QueryCtx,
    named: Option<&str>,
    asker: Option<AccountNumber>,
) -> Result<(Vec<u8>, Ranker), Error> {
    let labels = config(ctx)?.labels;
    let mut stalled = None;
    let mut page = PageRequest::first(MAX_PAGE.into());
    loop {
        let found = OFFERS.range(ctx, &page)?;
        for (node, made) in found.items {
            let picked = match named {
                Some(name) => made.rankers.into_iter().find(|ranker| ranker.name == name),
                None => made.rankers.into_iter().next(),
            };
            let Some(ranker) = picked else {
                continue;
            };
            if claimed_owner(ctx, &node)? != Some(made.owner) {
                continue;
            }
            let placed = halo_queue::placed_on(ctx, &node)?.is_some();
            let taken = halo_queue::terms_on(ctx, &node)?.takes(&labels, asker);
            let placed_and_taken = placed & taken;
            if !placed_and_taken {
                continue;
            }
            if !STALLED.has(ctx, &node) {
                return Ok((node, ranker));
            }
            stalled.get_or_insert((node, ranker));
        }
        let Some(next) = found.next else {
            break;
        };
        page = PageRequest::resume(Some(next), MAX_PAGE.into());
    }
    stalled.ok_or_else(|| {
        not_found(match named {
            Some(name) => {
                format!("no node whose rank slot's terms take this ask offers ranker {name}")
            }
            None => "no node whose rank slot's terms take this ask offers a ranker".to_owned(),
        })
    })
}

fn offer(ctx: &ExecCtx, node: Vec<u8>, rankers: Vec<Ranker>) -> Result<(), Error> {
    let owner = owner_of(ctx, &node)?;
    if ctx.sender_account()? != owner {
        return Err(unauthorized(format!(
            "only node {}'s owner, account {owner}, says which rankers it offers",
            abi::hex(&node)
        )));
    }
    let mut names = BTreeSet::new();
    for ranker in &rankers {
        if ranker.name.trim().is_empty() {
            return Err(invalid("each ranker has a name"));
        }
        if !names.insert(ranker.name.as_str()) {
            return Err(invalid(format!("ranker {} is offered twice", ranker.name)));
        }
    }
    match rankers.is_empty() {
        true => OFFERS.remove(ctx, &node),
        false => OFFERS.put(ctx, &node, &OwnersOffer { owner, rankers }),
    }
    STALLED.remove(ctx, &node);
    Ok(())
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let numbered = |title: String, id: u64| (title, vec![field("ask", Value::count(id))]);
    let (title, fields) = match op {
        Op::Rank { ask, .. } => (
            format!("Rank {} items", ask.items.len()),
            vec![field("items", Value::count(ask.items.len() as u64))],
        ),
        Op::Offer { rankers, .. } => (
            format!("Offer {} rankers on this node", rankers.len()),
            vec![field("rankers", Value::count(rankers.len() as u64))],
        ),
        Op::Answer { id, .. } => numbered(format!("Answer ask {id}"), *id),
        Op::Expire { id } => numbered(format!("Expire ask {id}"), *id),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[cfg(feature = "program")]
::program::export_awaiting!(Rank);
