//! metrics' own code on a computer. It follows the round, and once in each asks the node and the halo
//! there what they counted and tells what is new of it, named by program, so that what stands still
//! costs next to nothing. On a computer that is no member of the network it tells nothing.
mod counted;
mod health;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;

use std::collections::BTreeMap;

use abi::ProgramId;
use abi::open::Open;
use abi::role::halo::http::Response;
use abi::role::halo::{
    Event, FollowAsk, HALO_COUNTED, HEALTH, HEALTH_COUNTED, HaloCounted, Heads, HealthAsk,
    HealthCounted, PLACEMENT, Placement, QUERY, QueryAsk, SUBMIT,
};
use abi::role::{HALO, VALIDATORS};
use borsh::{BorshDeserialize, BorshSerialize};
use program::kernel::error_from;
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx, code, wrong_state};

use crate::shelf::{LastSaid, Teller, read_as, said_from_here, slot_at};
use crate::state::{LEADS, ROUND};
use crate::told::{
    Computer, beside_asked, beside_told, leads, member_asked, member_told, shelf_of, thing_of,
};
use crate::{Count, Counted, Counts, Op, Takes, Told, Whose, Work};

pub(crate) const ROUNDS: u32 = 0;
const LISTS: [&str; 4] = ["runs", "tables", "queries", "stored"];
const ANSWERED: u16 = 200;

pub struct MetricsHalo;

impl Program for MetricsHalo {
    const NAME: &'static str = crate::PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Placed for MetricsHalo {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for MetricsHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => follow(&ctx).await,
            Event::Seeded { id: ROUNDS, .. } => {
                submit(&ctx, &Op::Work { work: Work::Round }).await?;
                tell(&ctx).await
            }
            Event::Changed { id: ROUNDS, .. } | Event::Unanswered { id: ROUNDS, .. } => {
                tell(&ctx).await
            }
            _ => Ok(()),
        }
    }
}

async fn follow(ctx: &Ctx) -> Result<(), Error> {
    let round = FollowAsk {
        id: ROUNDS,
        program: ctx.env().program.clone(),
        prefixes: vec![ROUND.key()],
    };
    halo_queue::placed_follow(ctx, &round).await
}

async fn submit(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let asked = (ctx.env().program.clone(), abi::encode(op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}

async fn asked<T: BorshDeserialize>(ctx: &Ctx, what: &str, ask: Vec<u8>) -> Result<T, Error> {
    abi::decode(&ctx.call_raw(what, ask).await?).map_err(error_from)
}

async fn asked_where_known<T: BorshDeserialize>(
    ctx: &Ctx,
    what: &str,
    ask: Vec<u8>,
) -> Result<Option<T>, Error> {
    match asked(ctx, what, ask).await {
        Ok(answer) => Ok(Some(answer)),
        Err(refused) if refused.code == code::UNSUPPORTED => Ok(None),
        Err(refused) => Err(refused),
    }
}

async fn answered<T: BorshDeserialize>(
    ctx: &Ctx,
    role: &str,
    query: &impl BorshSerialize,
) -> Result<T, Error> {
    let ask = QueryAsk {
        program: ctx.env().role(role)?.clone(),
        query: abi::encode(query),
    };
    asked(ctx, QUERY, abi::encode(&ask)).await
}

async fn computer(ctx: &Ctx) -> Result<Option<Computer>, Error> {
    let Placement { node: halo, .. } = asked(ctx, PLACEMENT, Vec::new()).await?;
    let node = beside_told(answered(ctx, HALO, &beside_asked(&halo)).await?)?;
    let computer = Computer::of(&halo, node);
    let is_member = member_told(answered(ctx, VALIDATORS, &member_asked(&computer)).await?)?;
    Ok(is_member.then_some(computer))
}

async fn health(ctx: &Ctx) -> Result<Vec<u8>, Error> {
    let ask = HealthCounted {
        since: None,
        counted: LISTS.map(str::to_owned).to_vec(),
    };
    let answer: Option<Response> =
        asked_where_known(ctx, HEALTH_COUNTED, abi::encode(&ask)).await?;
    if let Some(answer) = answer.filter(|answer| answer.status == ANSWERED) {
        return Ok(answer.body);
    }
    let ask = HealthAsk { since: None };
    let answer: Response = asked(ctx, HEALTH, abi::encode(&ask)).await?;
    Ok(answer.body)
}

async fn tell(ctx: &Ctx) -> Result<(), Error> {
    let Some(Computer(key)) = computer(ctx).await? else {
        return Ok(());
    };
    let node = health::counted(&health(ctx).await?, &key)
        .map_err(|why| wrong_state(format!("a node's health does not read: {why}")))?;
    let halo: Option<Open<HaloCounted>> = asked_where_known(ctx, HALO_COUNTED, Vec::new()).await?;
    let halo = halo.and_then(|halo| halo.read());
    let halo = halo.map(|halo| counted::counted(halo, ctx.env().time));
    let news = |counts: Option<Counts>| match counts {
        Some(counts) => news(ctx, &key, counts),
        None => Ok(None),
    };
    let (node, halo) = (news(node)?, news(halo)?);
    if node.is_none() & halo.is_none() {
        return Ok(());
    }
    submit(ctx, &Op::Tell { node, halo }).await
}

fn count(of: Counted, total: u64) -> Count {
    Count {
        of,
        total,
        per: None,
    }
}

fn mean(of: Counted, total: u64, per: u64) -> Count {
    Count {
        of,
        total,
        per: Some(per),
    }
}

fn of(program: ProgramId, part: Option<String>, counts: Vec<Count>) -> Told {
    Told {
        program: Some(program),
        part,
        counts,
    }
}

fn news(ctx: &QueryCtx, here: &[u8], counts: Counts) -> Result<Option<Counts>, Error> {
    let Counts { began, told } = counts;
    let leader = LEADS.row_of(ctx, &ctx.env().program)?;
    let leads = leads(leader.as_ref(), here, slot_at(ctx.env().time));
    let teller = Teller { by: here, began };
    let by = abi::hex(here);
    let mut said: BTreeMap<_, LastSaid> = BTreeMap::new();
    let mut news: Vec<Told> = Vec::new();
    let mut unchanged = BTreeMap::new();
    for told in told {
        let mut counts = Vec::new();
        for count in &told.counts {
            let is_anothers = (count.of.whose() == Whose::AnyOnes) & !leads;
            if is_anothers {
                continue;
            }
            let shelf = shelf_of(&told, count.of, &by);
            let key = shelf.key();
            if !said.contains_key(&key) {
                said.insert(key.clone(), said_from_here(ctx, shelf, teller)?);
            }
            let series = (count.of.name().to_owned(), thing_of(&told, count.of, &by));
            let total = read_as(count.of.takes(), count.total, count.per, 0).total();
            let stood = said[&key].get(&series) == Some(&total);
            let stands_still = match count.of.takes() {
                Takes::Growing | Takes::Mean => stood,
                Takes::Standing | Takes::Since => false,
            };
            if !stands_still {
                counts.push(*count);
            }
        }
        if let Some(program) = &told.program {
            let is_named = unchanged.entry(program.clone()).or_insert(true);
            *is_named &= counts.is_empty();
        }
        if !counts.is_empty() {
            news.push(Told { counts, ..told });
        }
    }
    if news.is_empty() {
        return Ok(None);
    }
    let unchanged = unchanged.into_iter().filter(|(_, is_all)| *is_all);
    news.extend(unchanged.map(|(program, _)| Told {
        program: Some(program),
        part: None,
        counts: Vec::new(),
    }));
    Ok(Some(Counts { began, told: news }))
}
