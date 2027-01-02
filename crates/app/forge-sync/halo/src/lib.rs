//! forge-sync's placed code: as a pack opens or a node it is placed on leaves, it takes up each pack
//! asked of this forge that no node builds, lands it part by part, and tells it built or not; a pack
//! this node began and no run of it builds any more is told not built.
mod hosted;
mod newest;
mod objects;
mod order;
#[cfg(test)]
mod tests;

use abi::role::halo::{Event, Heads, Lock, LockAsk};
use forge_sync::{Code, NEWEST, OPEN, Op, PACKS, Pack, Packing};
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx};

use objects::Source;

const OPEN_READ: u64 = 64;
const SLICE: usize = 16 << 20;
const RESTARTED: &str = "the node building it restarted";

pub struct ForgeSyncHalo;

impl Program for ForgeSyncHalo {
    const NAME: &'static str = forge_sync::PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Placed for ForgeSyncHalo {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for ForgeSyncHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        if followed_trait::is_of(&event, RUNS) {
            follows_who_else_runs(&ctx).await?;
        }
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => followed(&ctx).await,
            Event::Seeded { .. } | Event::Changed { .. } => open(&ctx, RESTARTED).await,
            Event::Unanswered { why, .. } => open(&ctx, &why).await,
            Event::Head { .. } | Event::Lane { .. } | Event::Cut { .. } => Ok(()),
        }
    }
}

/// The question which computers run this program.
pub(crate) const RUNS: u32 = 1;

async fn follows_who_else_runs(ctx: &Ctx) -> Result<(), Error> {
    let slots = halo_role::Query::Slots {
        program: ctx.env().program.clone(),
        node: None,
        taking: None,
        after: None,
        limit: None,
    };
    followed_trait::follow::<halo_role::Contract>(ctx, RUNS, &slots)
        .await
        .map(drop)
}

async fn followed(ctx: &Ctx) -> Result<(), Error> {
    let open = vec![OPEN.prefix().as_bytes().to_vec()];
    halo_queue::placed_follow(ctx, &halo_queue::following(&ctx.env().program, open)).await?;
    follows_who_else_runs(ctx).await
}

async fn open(ctx: &Ctx, ended: &str) -> Result<(), Error> {
    let program = ctx.env().program.clone();
    let node = hosted::node(ctx).await?;
    let scan = OPEN.prefix_of(&()).limit(OPEN_READ);
    let mut ran = Vec::new();
    for n in OPEN.rows_of(ctx, &program, scan)? {
        ran.push(locked(ctx, &node, n, ended).await);
    }
    ran.into_iter().collect()
}

async fn locked(ctx: &Ctx, node: &[u8], n: u64, ended: &str) -> Result<(), Error> {
    let name = format!("pack/{n}").into_bytes();
    let taken: Lock = hosted::lock(ctx, LockAsk::Take { name: name.clone() }).await?;
    if taken == Lock::Busy {
        return Ok(());
    }
    let ran = taken_up(ctx, node, n, ended).await;
    hosted::lock::<()>(ctx, LockAsk::Release { name }).await?;
    ran
}

async fn taken_up(ctx: &Ctx, node: &[u8], n: u64, ended: &str) -> Result<(), Error> {
    let Some(asked) = PACKS.row_of(ctx, &ctx.env().program, &n)? else {
        return Ok(());
    };
    match &asked.state {
        Packing::Open => build(ctx, &asked).await,
        Packing::Begun { node: by, .. } if by == node => {
            let why = ended.to_owned();
            hosted::landed(ctx, &Op::Unpackable { n, why })
                .await
                .map(drop)
        }
        Packing::Begun { node: by, .. } => match hosted::is_placed(ctx, by).await? {
            true => Ok(()),
            false => build(ctx, &asked).await,
        },
        Packing::Built { .. } => Ok(()),
    }
}

async fn build(ctx: &Ctx, asked: &Pack) -> Result<(), Error> {
    let n = asked.n;
    if !hosted::landed(ctx, &Op::Begin { n }).await? {
        return Ok(());
    }
    let end = match sent(ctx, asked).await {
        Ok(Some(built)) => built,
        Ok(None) => return Ok(()),
        Err(error) => Op::Unpackable {
            n,
            why: error.message,
        },
    };
    hosted::landed(ctx, &end).await.map(drop)
}

/// Lands each part of the pack and answers what ends it, or none where the pack moved on meanwhile.
async fn sent(ctx: &Ctx, asked: &Pack) -> Result<Option<Op>, Error> {
    let n = asked.n;
    let source = Source::of(ctx, asked).await?;
    let (listed, built) = match NEWEST.row_of(ctx, &ctx.env().program, &n)? {
        Some(branch) => {
            let newest = source.newest(ctx, asked, branch.given.as_deref()).await?;
            let (cut, from) = (newest.cut(), newest.from());
            let listed = source.objects_of(ctx, &newest).await?;
            (listed, Op::BuiltCut { n, cut, from })
        }
        None => {
            let listed = source.closure(ctx, &asked.wants, &asked.haves).await?;
            (listed, Op::Built { n })
        }
    };
    let ordered = source.ordered(ctx, &listed).await?;
    let mut parts = match asked.whole {
        true => order::Parts::whole(source.hash),
        false => order::Parts::of(source.hash, SLICE, source.bounds.max_objects),
    };
    let mut sent = std::collections::BTreeSet::new();
    for ids in ordered.chunks(objects::PAGE) {
        for entry in source.entries(ctx, ids, &mut sent).await? {
            let Some(full) = parts.add(entry)? else {
                continue;
            };
            if !part(ctx, n, full).await? {
                return Ok(None);
            }
        }
    }
    let is_over = match parts.last()? {
        Some(last) => part(ctx, n, last).await?,
        None => true,
    };
    Ok(is_over.then_some(built))
}

async fn part(ctx: &Ctx, n: u64, body: Vec<u8>) -> Result<bool, Error> {
    let len = body.len() as u64;
    let (bundle, blob) = hosted::put(ctx, body).await?;
    let part = Code { blob, len };
    let landed = hosted::landed(ctx, &Op::Part { n, part }).await;
    hosted::release(ctx, bundle).await?;
    landed
}
