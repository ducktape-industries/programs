//! forge's placed code: on a node forge is placed on, it follows `UNREACHED` and `NEWEST_NAMED`,
//! opens a collection once a root went, walks every root off chain keeping its walk in its own
//! folder, has forge let go of the objects no root reaches, then closes the collection.
use abi::role::halo::{
    Contents, Event, FollowAsk, HOLD, Heads, QUERY, QueryAsk, SUBMIT, WORKDIR, WorkdirAsk,
};
use gitcore::Oid;
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx, Range, code};

use crate::collect::{LET_A_RUN, change_roots, hex_roots, oid_from, review_roots};
use crate::placing::children_first;
use crate::reach::{Next, Reach, Round};
use crate::state::{
    BOUNDS, CHANGES, MERGE_TESTED, NAMED, NEWEST_NAMED, OBJECTS, PLACING, REFS, REVIEWS, SPINES,
    STAGED, STAGED_BY, TO_PLACE, UNREACHED, storage,
};
use crate::{ChangeState, Op, Query, Reply, UnreachedStep};

const PROGRAM: &str = forge_contract::PROGRAM;
const FOLLOWED: u32 = 1;
const KEPT: &str = "collect/walk";
const LANDED: &str = "collect/landed";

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

impl Placed for ForgeHalo {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for ForgeHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => {
                halo_queue::placed_follow(&ctx, &following()).await?;
                acted(&ctx).await
            }
            Event::Seeded { id: FOLLOWED, .. }
            | Event::Changed { id: FOLLOWED, .. }
            | Event::Unanswered { id: FOLLOWED, .. } => acted(&ctx).await,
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

struct Pass {
    base: u64,
    reach: Reach,
    folded: Option<Vec<u8>>,
    batches: u64,
}

async fn collected(ctx: &Ctx, base: u64) -> Result<(), Error> {
    let bound = BOUNDS
        .row_of(ctx, PROGRAM)?
        .map(|bounds| bounds.push_walk)
        .ok_or_else(|| storage("forge holds no bounds"))?;
    let mut pass = resumed(ctx, base).await?;
    roots(ctx, bound, &mut pass.reach)?;
    walked(ctx, &mut pass, bound).await?;
    let mut landed = stages(ctx, &mut pass, bound).await?;
    walked(ctx, &mut pass, bound).await?;
    let held = children_first(maps(ctx, &SPINES, bound)?, sets(ctx, &OBJECTS, bound)?);
    loop {
        let named_before = first_named(ctx)?;
        let (stepped, read) = steps(ctx, &mut pass, &held, &mut landed, bound).await?;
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

async fn steps(
    ctx: &Ctx,
    pass: &mut Pass,
    held: &[Oid],
    landed: &mut Vec<Vec<u8>>,
    bound: u64,
) -> Result<(Result<(), Error>, u64), Error> {
    let page = usize::try_from(bound.min(LET_A_RUN)).unwrap_or(usize::MAX);
    let unreached = still_held(ctx, pass.reach.unreached(held))?;
    *landed = still_staged(ctx, std::mem::take(landed))?;
    for oids in unreached.chunks(page) {
        let read = caught_up(ctx, pass, bound).await?;
        let oids = (oids.iter())
            .filter(|oid| !pass.reach.reaches(oid))
            .map(|oid| oid.as_bytes().to_vec())
            .collect();
        let step = UnreachedStep::Let {
            base: pass.base,
            read,
            oids,
            unstaged: Vec::new(),
        };
        if let Err(refused) = submit(ctx, step).await {
            return Ok((Err(refused), read));
        }
    }
    for unstaged in landed.chunks(page) {
        let read = caught_up(ctx, pass, bound).await?;
        let step = UnreachedStep::Let {
            base: pass.base,
            read,
            oids: Vec::new(),
            unstaged: unstaged.to_vec(),
        };
        if let Err(refused) = submit(ctx, step).await {
            return Ok((Err(refused), read));
        }
    }
    let read = caught_up(ctx, pass, bound).await?;
    let base = pass.base;
    let closed = submit(ctx, UnreachedStep::Close { base, read }).await;
    Ok((closed, read))
}

async fn caught_up(ctx: &Ctx, pass: &mut Pass, bound: u64) -> Result<u64, Error> {
    let named = sets_after(ctx, &NAMED, bound, pass.folded.clone())?;
    let read = ctx.env().height;
    if let Some(last) = named.last() {
        pass.folded = Some(NAMED.key(last));
    }
    pass.reach
        .found(named.iter().filter_map(|(_, oid)| oid_from(oid)));
    walked(ctx, pass, bound).await?;
    Ok(read)
}

async fn resumed(ctx: &Ctx, base: u64) -> Result<Pass, Error> {
    let mut pass = Pass {
        base,
        reach: Reach::default(),
        folded: None,
        batches: 0,
    };
    let Some(bytes) = read(ctx, KEPT).await? else {
        return Ok(pass);
    };
    let (kept_base, batches): (u64, u64) = decoded(KEPT, &bytes)?;
    if kept_base != base {
        return Ok(pass);
    }
    let mut walks = Vec::new();
    for n in 0..batches {
        let path = batch_path(n);
        let bytes = (read(ctx, &path).await?).ok_or_else(|| {
            storage(format!(
                "forge's folder holds no {path}, which {KEPT} names"
            ))
        })?;
        let (asked, children): (Vec<Vec<u8>>, Vec<Vec<u8>>) = decoded(&path, &bytes)?;
        walks.push((oids(&asked), oids(&children)));
    }
    pass.reach = Reach::resumed(walks);
    pass.batches = batches;
    Ok(pass)
}

async fn kept(
    ctx: &Ctx,
    pass: &mut Pass,
    asked: Vec<Vec<u8>>,
    children: Vec<Vec<u8>>,
) -> Result<(), Error> {
    write(
        ctx,
        batch_path(pass.batches),
        abi::encode(&(asked, children)),
    )
    .await?;
    pass.batches += 1;
    write(
        ctx,
        KEPT.to_owned(),
        abi::encode(&(pass.base, pass.batches)),
    )
    .await
}

fn batch_path(n: u64) -> String {
    format!("collect/{n}")
}

fn oids(bytes: &[Vec<u8>]) -> Vec<Oid> {
    bytes.iter().filter_map(|oid| oid_from(oid)).collect()
}

fn decoded<T: borsh::BorshDeserialize>(path: &str, bytes: &[u8]) -> Result<T, Error> {
    abi::decode(bytes)
        .map_err(|fault| storage(format!("forge's folder file {path}: {}", fault.sentence)))
}

async fn read(ctx: &Ctx, path: &str) -> Result<Option<Vec<u8>>, Error> {
    let ask = WorkdirAsk::Read {
        path: path.to_owned(),
    };
    match ctx.call_raw(WORKDIR, abi::encode(&ask)).await {
        Ok(answer) => {
            let contents: Contents = decoded(path, &answer)?;
            Ok(Some(contents.bytes))
        }
        Err(error) if error.code == code::NOT_FOUND => Ok(None),
        Err(error) => Err(error),
    }
}

async fn write(ctx: &Ctx, path: String, bytes: Vec<u8>) -> Result<(), Error> {
    let ask = WorkdirAsk::Write { path, bytes };
    ctx.call_raw(WORKDIR, abi::encode(&ask)).await.map(drop)
}

fn still_held(ctx: &QueryCtx, oids: Vec<Oid>) -> Result<Vec<Oid>, Error> {
    let mut held = Vec::new();
    for oid in oids {
        let bytes = oid.as_bytes().to_vec();
        let is_held = OBJECTS.row_of(ctx, PROGRAM, &bytes)?;
        let has_a_place = SPINES.row_of(ctx, PROGRAM, &bytes)?.is_some();
        let is_left = is_held || has_a_place;
        if is_left {
            held.push(oid);
        }
    }
    Ok(held)
}

fn still_staged(ctx: &QueryCtx, stages: Vec<Vec<u8>>) -> Result<Vec<Vec<u8>>, Error> {
    let mut staged = Vec::new();
    for stage in stages {
        let before = STAGED.row_of(ctx, PROGRAM, &stage)?.is_some();
        let theirs = STAGED_BY.prefix_of(&stage).limit(1);
        let by = STAGED_BY.rows_of(ctx, PROGRAM, theirs)?;
        if before || !by.is_empty() {
            staged.push(stage);
        }
    }
    Ok(staged)
}

fn first_named(ctx: &QueryCtx) -> Result<Option<(u64, Vec<u8>)>, Error> {
    let first = NAMED.rows_of(ctx, PROGRAM, Range::prefix(NAMED.prefix()).limit(1))?;
    Ok(first.into_iter().next())
}

fn roots(ctx: &QueryCtx, bound: u64, reach: &mut Reach) -> Result<(), Error> {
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
    for (_, tested) in maps(ctx, &MERGE_TESTED, bound)? {
        let staged = tested.staged().map(|staged| staged.commit.clone());
        reach.found(hex_roots([&staged]));
    }
    for (_, waits) in sets(ctx, &TO_PLACE, bound)? {
        reach.found(oid_from(&waits));
    }
    for (_, waits) in maps(ctx, &PLACING, bound)? {
        reach.found(oid_from(&waits));
    }
    Ok(())
}

async fn stages(ctx: &Ctx, pass: &mut Pass, bound: u64) -> Result<Vec<Vec<u8>>, Error> {
    let staged = sets(ctx, &STAGED_BY, bound)?;
    let landed = match landed(ctx, pass.base).await? {
        Some(landed) => landed,
        None => {
            let before = maps(ctx, &STAGED, bound)?.into_iter().map(|(oid, _)| oid);
            let reached = (staged.iter().map(|(oid, ..)| oid))
                .filter(|bytes| oid_from(bytes).is_some_and(|oid| pass.reach.reaches(&oid)));
            let landed: Vec<Vec<u8>> = before.chain(reached.cloned()).collect();
            let kept = abi::encode(&(pass.base, &landed));
            write(ctx, LANDED.to_owned(), kept).await?;
            landed
        }
    };
    (pass.reach).found(staged.iter().filter_map(|(oid, ..)| oid_from(oid)));
    Ok(landed)
}

async fn landed(ctx: &Ctx, base: u64) -> Result<Option<Vec<Vec<u8>>>, Error> {
    let Some(bytes) = read(ctx, LANDED).await? else {
        return Ok(None);
    };
    let (of, landed): (u64, Vec<Vec<u8>>) = decoded(LANDED, &bytes)?;
    Ok((of == base).then_some(landed))
}

async fn walked(ctx: &Ctx, pass: &mut Pass, bound: u64) -> Result<(), Error> {
    let batch = usize::try_from(bound).unwrap_or(usize::MAX);
    while !pass.reach.walked() {
        let mut asked: Vec<Vec<u8>> = (pass.reach.next(batch).iter())
            .map(|oid| oid.as_bytes().to_vec())
            .collect();
        let query = QueryAsk {
            program: PROGRAM.to_owned(),
            query: abi::encode(&Query::Reaches {
                oids: asked.clone(),
            }),
        };
        let answer = ctx.call_raw(QUERY, abi::encode(&query)).await?;
        let reply: Reply = abi::decode(&answer)
            .map_err(|fault| storage(format!("forge's Reaches answer: {}", fault.sentence)))?;
        let Reply::Reaches { children, .. } = reply else {
            return Err(storage("forge answered Reaches with another reply"));
        };
        let walked = children.len();
        let some_of_the_batch = (1..=asked.len()).contains(&walked);
        if !some_of_the_batch {
            return Err(storage(format!(
                "forge answered what {walked} objects name, of {} asked",
                asked.len()
            )));
        }
        let rest = asked.split_off(walked);
        pass.reach
            .again(rest.iter().filter_map(|bytes| oid_from(bytes)));
        let children: Vec<Vec<u8>> = children.into_iter().flatten().collect();
        pass.reach
            .found(children.iter().filter_map(|bytes| oid_from(bytes)));
        kept(ctx, pass, asked, children).await?;
    }
    Ok(())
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
