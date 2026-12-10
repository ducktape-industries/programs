//! forge's placed code: on a node forge is placed on, it follows `UNREACHED` and `NEWEST_NAMED`,
//! opens a collection once a root went, walks every root off chain and has forge let go of the
//! objects no root reaches, then closes the collection.
use abi::role::halo::{Event, FollowAsk, HOLD, QUERY, QueryAsk, SUBMIT};
use gitcore::Oid;
use program::{Awaiting, Ctx, Error, Program, QueryCtx, Range};

use crate::collect::{change_roots, hex_roots, oid_from, review_roots, staged_rooted};
use crate::contract::{ChangeState, Op, Query, Reply, UnreachedStep};
use crate::reach::{Next, Reach, Round};
use crate::state::{
    BOUNDS, CHANGES, MERGE_STAGED, NAMED, NEWEST_NAMED, OBJECTS, REFS, REVIEWS, STAGED, STATUSES,
    UNREACHED, storage,
};

const PROGRAM: &str = "forge";
const FOLLOWED: u32 = 1;

pub struct ForgeHalo;

impl Program for ForgeHalo {
    const NAME: &'static str = PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Awaiting for ForgeHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => {
                halo_queue::placed_follow(&ctx, &following()).await?;
                acted(&ctx).await
            }
            Event::Seeded { id: FOLLOWED, .. } | Event::Changed { id: FOLLOWED, .. } => {
                acted(&ctx).await
            }
            _ => Ok(()),
        }
    }
}

pub fn following() -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        program: PROGRAM.to_owned(),
        prefixes: vec![UNREACHED.key(), NEWEST_NAMED.key()],
    }
}

async fn acted(ctx: &Ctx) -> Result<(), Error> {
    ctx.call_raw(HOLD, Vec::new()).await?;
    let state = UNREACHED.row_of(ctx, PROGRAM)?.unwrap_or_default();
    match state.open {
        Some(open) => collected(ctx, open.at).await,
        None if state.gone > state.done => submit(ctx, UnreachedStep::Open).await,
        None => Ok(()),
    }
}

async fn collected(ctx: &Ctx, base: u64) -> Result<(), Error> {
    let bound = BOUNDS
        .row_of(ctx, PROGRAM)?
        .map(|bounds| bounds.push_walk)
        .ok_or_else(|| storage("forge holds no bounds"))?;
    let mut reach = Reach::default();
    let mut lapsed = roots(ctx, base, &mut reach)?;
    walked(ctx, &mut reach, bound).await?;
    let mut unreached = objects(ctx, bound)?;
    let mut folded: Option<Vec<u8>> = None;
    let mut first = true;
    loop {
        let read = ctx.env().height;
        let named = sets_after(ctx, &NAMED, bound, folded.clone())?;
        folded = named.last().map(|last| NAMED.key(last)).or(folded);
        reach.found(named.iter().filter_map(|(_, oid)| oid_from(oid)));
        walked(ctx, &mut reach, bound).await?;
        unreached = reach.unreached(&unreached);
        if !first {
            unreached = still_held(ctx, unreached)?;
            lapsed = still_staged(ctx, lapsed)?;
        }
        first = false;
        let named_before = first_named(ctx)?;
        let stepped = match let_go(ctx, base, read, &unreached, &lapsed, bound).await {
            Ok(()) => submit(ctx, UnreachedStep::Close { base, read }).await,
            refused => refused,
        };
        let state = UNREACHED.row_of(ctx, PROGRAM)?.unwrap_or_default();
        let round = Round {
            open: state.open.is_some_and(|open| open.at == base),
            stale: NEWEST_NAMED.row_of(ctx, PROGRAM)?.unwrap_or(0) > read,
            cleared: first_named(ctx)? != named_before,
        };
        if let Next::Done = round.next(stepped)? {
            return Ok(());
        }
    }
}

async fn let_go(
    ctx: &Ctx,
    base: u64,
    read: u64,
    unreached: &[Oid],
    lapsed: &[Vec<u8>],
    bound: u64,
) -> Result<(), Error> {
    let page = usize::try_from(bound).unwrap_or(usize::MAX);
    for oids in unreached.chunks(page) {
        let oids = oids.iter().map(|oid| oid.as_bytes().to_vec()).collect();
        let step = UnreachedStep::Let {
            base,
            read,
            oids,
            unstaged: Vec::new(),
        };
        submit(ctx, step).await?;
    }
    for unstaged in lapsed.chunks(page) {
        let step = UnreachedStep::Let {
            base,
            read,
            oids: Vec::new(),
            unstaged: unstaged.to_vec(),
        };
        submit(ctx, step).await?;
    }
    Ok(())
}

fn still_held(ctx: &QueryCtx, oids: Vec<Oid>) -> Result<Vec<Oid>, Error> {
    let mut held = Vec::new();
    for oid in oids {
        if OBJECTS.row_of(ctx, PROGRAM, &oid.as_bytes().to_vec())? {
            held.push(oid);
        }
    }
    Ok(held)
}

fn still_staged(ctx: &QueryCtx, stages: Vec<Vec<u8>>) -> Result<Vec<Vec<u8>>, Error> {
    let mut staged = Vec::new();
    for stage in stages {
        if STAGED.row_of(ctx, PROGRAM, &stage)?.is_some() {
            staged.push(stage);
        }
    }
    Ok(staged)
}

fn first_named(ctx: &QueryCtx) -> Result<Option<(u64, Vec<u8>)>, Error> {
    let first = NAMED.rows_of(ctx, PROGRAM, Range::prefix(NAMED.prefix()).limit(1))?;
    Ok(first.into_iter().next())
}

fn roots(ctx: &QueryCtx, base: u64, reach: &mut Reach) -> Result<Vec<Vec<u8>>, Error> {
    let bound = BOUNDS
        .row_of(ctx, PROGRAM)?
        .map(|bounds| bounds.push_walk)
        .unwrap_or(1);
    for (_, target) in maps(ctx, &REFS, bound)? {
        reach.found(oid_from(&target));
    }
    for (_, change) in maps(ctx, &CHANGES, bound)? {
        reach.found(change_roots(&change));
    }
    for ((repo, n, _), review) in maps(ctx, &REVIEWS, bound)? {
        let change = CHANGES.row_of(ctx, PROGRAM, &(repo, n))?;
        let open = change.is_some_and(|change| change.state == ChangeState::Open);
        if open {
            reach.found(review_roots(&review));
        }
    }
    for ((_, commit, _, _), _) in maps(ctx, &STATUSES, bound)? {
        reach.found(hex_roots([&Some(commit)]));
    }
    for (_, staged) in maps(ctx, &MERGE_STAGED, bound)? {
        reach.found(hex_roots([&Some(staged.commit)]));
    }
    let mut lapsed = Vec::new();
    for (oid, staged_at) in maps(ctx, &STAGED, bound)? {
        match staged_rooted(staged_at, base) {
            true => reach.found(oid_from(&oid)),
            false => lapsed.push(oid),
        }
    }
    Ok(lapsed)
}

async fn walked(ctx: &Ctx, reach: &mut Reach, bound: u64) -> Result<(), Error> {
    let batch = usize::try_from(bound).unwrap_or(usize::MAX);
    while !reach.walked() {
        let oids: Vec<Vec<u8>> = (reach.next(batch).iter())
            .map(|oid| oid.as_bytes().to_vec())
            .collect();
        let asked = QueryAsk {
            program: PROGRAM.to_owned(),
            query: abi::encode(&Query::Reaches { oids }),
        };
        let answer = ctx.call_raw(QUERY, abi::encode(&asked)).await?;
        let reply: Reply = abi::decode(&answer)
            .map_err(|fault| storage(format!("forge's Reaches answer: {}", fault.sentence)))?;
        let Reply::Reaches { children, .. } = reply else {
            return Err(storage("forge answered Reaches with another reply"));
        };
        let found = children
            .iter()
            .flatten()
            .filter_map(|bytes| oid_from(bytes));
        reach.found(found);
    }
    Ok(())
}

fn objects(ctx: &QueryCtx, bound: u64) -> Result<Vec<Oid>, Error> {
    let held = sets(ctx, &OBJECTS, bound)?;
    Ok(held.iter().filter_map(|bytes| oid_from(bytes)).collect())
}

fn maps<K, V>(
    ctx: &QueryCtx,
    table: &store::Map<K, V>,
    bound: u64,
) -> Result<Vec<(K, V::Value)>, Error>
where
    K: store::KeyCodec,
    V: store::Row,
{
    let mut rows = Vec::new();
    let mut after: Option<Vec<u8>> = None;
    loop {
        let mut range = Range::prefix(table.prefix());
        if let Some(after) = &after {
            range = range.after(after);
        }
        let page = table.rows_of(ctx, PROGRAM, range.limit(bound))?;
        let full = page.len() as u64 == bound;
        after = page.last().map(|(key, _)| table.key(key));
        rows.extend(page);
        if !full {
            return Ok(rows);
        }
    }
}

fn sets<K: store::KeyCodec>(
    ctx: &QueryCtx,
    table: &store::Set<K>,
    bound: u64,
) -> Result<Vec<K>, Error> {
    sets_after(ctx, table, bound, None)
}

fn sets_after<K: store::KeyCodec>(
    ctx: &QueryCtx,
    table: &store::Set<K>,
    bound: u64,
    mut after: Option<Vec<u8>>,
) -> Result<Vec<K>, Error> {
    let mut rows = Vec::new();
    loop {
        let mut range = Range::prefix(table.prefix());
        if let Some(after) = &after {
            range = range.after(after);
        }
        let page = table.rows_of(ctx, PROGRAM, range.limit(bound))?;
        let full = page.len() as u64 == bound;
        after = page.last().map(|key| table.key(key));
        rows.extend(page);
        if !full {
            return Ok(rows);
        }
    }
}

async fn submit(ctx: &Ctx, step: UnreachedStep) -> Result<(), Error> {
    let op = Op::Unreached { step };
    let asked = (PROGRAM.to_owned(), abi::encode(&op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}
