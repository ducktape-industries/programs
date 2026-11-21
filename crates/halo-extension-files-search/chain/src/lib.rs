//! files-search's chain side: a reader's search kept named to the node it asks, answered in place
//! by that node with hits sealed to the reader, and dropped by its own scheduled run once its
//! wait runs out; the node, not the chain, judges whether the asker reads the folder.
#[cfg(test)]
mod tests;

use ::program::tools::Tools;
use ::program::{
    Awaiting, Cause, Ctx, Error, ExecCtx, Origin, Program, QueryCtx, invalid, not_found,
    unauthorized, wrong_state,
};
use abi::role::halo::MAX_PAGE;
use halo_queue::DEFAULT_WAIT;
use scheduler_contract::Schedule as _;
use store::{Item, Map, Set};

pub use contract::*;

const SEARCHES: Map<u64, Search> = Map::new("search/");
const NAMED: Set<(Vec<u8>, u64)> = Set::new("named/");
const COUNT: Item<u64> = Item::new("count");

pub struct FilesSearch;

impl Program for FilesSearch {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;

    const TABLES: &'static [::program::schema::Table] =
        &[SEARCHES.table(), NAMED.table(), COUNT.table()];

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::Pending { node, page } => {
                let page = page.bounded(u64::from(MAX_PAGE));
                let named = NAMED.range_of(ctx, &node, &page)?;
                Ok(Reply::Pending(named.try_map(|(_, id)| pending(ctx, id))?))
            }
            Query::Search { id } => Ok(Reply::Search(SEARCHES.get(ctx, &id)?)),
        }
    }
}

impl Awaiting for FilesSearch {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        match op {
            Op::Search {
                folder,
                node,
                to,
                query,
                wait,
            } => {
                let id = search(&ctx, folder, node, to, query, wait).await?;
                ctx.set_return_data(abi::encode(&id));
                Ok(())
            }
            Op::Answer { id, answer } => answered(&ctx, id, answer),
            Op::Expire { id } => expire(&ctx, id),
        }
    }
}

async fn search(
    ctx: &Ctx,
    folder: String,
    node: Vec<u8>,
    to: [u8; 32],
    query: Sealed,
    wait: Option<u64>,
) -> Result<u64, Error> {
    if !folder.starts_with('/') {
        return Err(invalid(format!("folder {folder} is not an absolute path")));
    }
    let asker = ctx.sender_account()?;
    if halo_queue::placed_as(ctx, &node, DEVICE)?.is_none() {
        return Err(not_found(format!(
            "no {DEVICE} placement runs on node {}",
            abi::hex(&node)
        )));
    }
    let asked = ctx.env().height;
    let expires = expires(asked, wait)?;
    let id = COUNT.get(ctx)?.unwrap_or(0) + 1;
    COUNT.put(ctx, &id);
    let me = ctx.env().program.clone();
    ctx.schedule(expires, me, &Op::Expire { id }).await?;
    let row = Asked {
        id,
        folder,
        asker,
        node,
        to,
        query,
        asked,
        expires,
    };
    NAMED.insert(ctx, &(row.node.clone(), id));
    SEARCHES.put(ctx, &id, &Search::Pending(row));
    Ok(id)
}

pub fn expires(asked: u64, wait: Option<u64>) -> Result<u64, Error> {
    halo_queue::expiry_height(asked, wait.unwrap_or(DEFAULT_WAIT))
}

fn pending(ctx: &QueryCtx, id: u64) -> Result<Asked, Error> {
    match SEARCHES.get(ctx, &id)? {
        Some(Search::Pending(asked)) => Ok(asked),
        _ => Err(wrong_state(format!("search {id} is named but not pending"))),
    }
}

fn answered(ctx: &ExecCtx, id: u64, answer: Answer) -> Result<(), Error> {
    let Some(Search::Pending(asked)) = SEARCHES.get(ctx, &id)? else {
        return Err(not_found(format!("search {id} is not pending")));
    };
    if ctx.env().signer()? != asked.node {
        return Err(unauthorized(format!(
            "search {id} is named to node {}",
            abi::hex(&asked.node)
        )));
    }
    NAMED.remove(ctx, &(asked.node.clone(), id));
    let asker = asked.asker;
    SEARCHES.put(ctx, &id, &Search::Answered { asker, answer });
    Ok(())
}

fn expire(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let env = ctx.env();
    if !matches!(env.cause, Cause::Scheduled { .. }) {
        return Err(unauthorized(
            "a search expires only by its own scheduled run",
        ));
    }
    if env.origin != Origin::Program(env.program.clone()) {
        return Err(unauthorized(
            "a search expires only by the run files-search scheduled",
        ));
    }
    let Some(search) = SEARCHES.get(ctx, &id)? else {
        return Err(not_found(format!("no search {id}")));
    };
    if let Search::Pending(asked) = &search {
        NAMED.remove(ctx, &(asked.node.clone(), id));
    }
    SEARCHES.remove(ctx, &id);
    Ok(())
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let numbered = |title: String, id: u64| (title, vec![field("search", Value::count(id))]);
    let (title, fields) = match op {
        Op::Search { folder, .. } => (format!("Search {folder} on its node"), Vec::new()),
        Op::Answer { id, .. } => numbered(format!("Answer search {id}"), *id),
        Op::Expire { id } => numbered(format!("Expire search {id}"), *id),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[cfg(feature = "program")]
::program::export_awaiting!(FilesSearch);
