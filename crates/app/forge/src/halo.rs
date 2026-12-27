//! forge's placed code: on a node forge is placed on, it opens a collection once a root went, walks
//! off chain what is not settled yet, has forge settle what stays and let go of what no root reaches,
//! and closes it. While what stays is in doubt, a collection walks all forge holds to tell it.
use std::collections::{BTreeMap, BTreeSet};

use abi::role::halo::{Event, FollowAsk, HOLD, Heads, LAND, QUERY, QueryAsk};
use gitcore::Oid;
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx, Range, code};

use crate::collect::{change_roots, hex_roots, oid_from, review_roots};
use crate::reach::Reach;
use crate::state::{
    BOUNDS, CHANGES, CHANGES_BY_STATE, MERGE_TESTED, OBJECTS, PLACES, PLACING, REFS, REPOS,
    REVIEWS, ROOTS_GONE, SORTED, STAGED, STAGED_BY, STAYING, TO_PLACE, UNREACHED, UNSETTLED,
    storage,
};
use crate::{ChangeState, Op, Query, Reply, UnreachedStep};

const PROGRAM: &str = forge_contract::PROGRAM;
const FOLLOWED: u32 = 1;
// Everyone waits for the block that commits the rows of a step (`moves`' README, how to size a page).
const OBJECTS_A_STEP: u64 = 100;
// This node is not the vote's, a step is more than this network lets a run spend, or this node cannot
// read an object forge holds.
const NO_NEW_READ_MENDS: [&str; 4] = [
    code::UNAUTHORIZED,
    code::TRAP,
    code::CAPACITY,
    code::CORRUPT,
];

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
        prefixes: vec![
            UNREACHED.key(),
            ROOTS_GONE.prefix().as_bytes().to_vec(),
            SORTED.key(),
        ],
    }
}

async fn acted(ctx: &Ctx) -> Result<(), Error> {
    ctx.call_raw(HOLD, Vec::new()).await?;
    match collects(ctx).await {
        Err(refused) if NO_NEW_READ_MENDS.contains(&refused.code.as_str()) => Ok(()),
        ended => ended,
    }
}

async fn collects(ctx: &Ctx) -> Result<(), Error> {
    let Some(sorted) = SORTED.row_of(ctx, PROGRAM)? else {
        return Ok(());
    };
    let bound = BOUNDS
        .row_of(ctx, PROGRAM)?
        .map(|bounds| bounds.push_walk)
        .ok_or_else(|| storage("forge holds no bounds"))?;
    let state = UNREACHED.row_of(ctx, PROGRAM)?.unwrap_or_default();
    let Some(open) = state.open else {
        let gone = maps(ctx, &ROOTS_GONE, bound)?;
        let gone = state.gone + gone.iter().map(|(_, gone)| gone).sum::<u64>();
        return match gone > state.done {
            true => land(ctx, UnreachedStep::Open).await,
            false => Ok(()),
        };
    };
    let pass = Pass {
        ctx,
        base: open.at,
        bound,
    };
    let opened_after_the_doubt = open.at >= sorted.doubted;
    match (sorted.is_whole(), opened_after_the_doubt) {
        (true, _) => pass.lets_go().await,
        (false, true) => pass.sorts().await,
        (false, false) => pass.closes(ctx.env().height).await,
    }
}

struct Pass<'c> {
    ctx: &'c Ctx,
    base: u64,
    bound: u64,
}

type Ref = ((String, Vec<u8>), Vec<u8>);

struct Roots {
    staying: Vec<Oid>,
    others: Vec<Oid>,
    staged: Vec<Vec<u8>>,
}

impl Pass<'_> {
    async fn lets_go(&self) -> Result<(), Error> {
        let read = self.ctx.env().height;
        let mut roots = self.roots()?;
        self.open_changes(&mut roots)?;
        let unsettled = oids(&self.keys(&UNSETTLED)?);
        let staged_before = self.keys(&STAGED)?;

        let mut reach = Reach::over(self.names(unsettled).await?);
        self.settles(&reach.from(roots.staying)).await?;
        reach.from(roots.others);
        let landed = (roots.staged.iter())
            .filter(|key| oid_from(key).is_none_or(|staged| reach.has_landed(&staged)));
        let landed: Vec<Vec<u8>> = landed.cloned().chain(staged_before).collect();
        reach.from(oids(&roots.staged));
        let mut unreached = reach.the_rest();
        unreached.reverse();

        for page in unreached.chunks(self.page()) {
            self.lets(read, keys(page), Vec::new()).await?;
        }
        for page in landed.chunks(self.page()) {
            self.lets(read, Vec::new(), page.to_vec()).await?;
        }
        self.closes(read).await
    }

    async fn sorts(&self) -> Result<(), Error> {
        let read = self.ctx.env().height;
        let mut roots = self.roots()?;
        self.every_change(&mut roots)?;
        let packed = oids(&self.keys(&PLACES)?);
        let listed: BTreeSet<Oid> = oids(&sets(self.ctx, &OBJECTS, self.bound)?)
            .into_iter()
            .collect();
        let unsettled: BTreeSet<Oid> = oids(&self.keys(&UNSETTLED)?).into_iter().collect();
        let told_to_stay = oids(&sets(self.ctx, &STAYING, self.bound)?);
        let may_settle: BTreeSet<Oid> = unsettled.iter().chain(&told_to_stay).copied().collect();
        let held: BTreeSet<Oid> = listed.iter().chain(&packed).copied().collect();

        let mut to_settle = BTreeMap::new();
        let from: Vec<Oid> = roots.staying.into_iter().chain(packed).collect();
        let nothing_before = BTreeSet::new();
        let stays = self.walked(from, &nothing_before, |oid, named| {
            let lacks_one = named.iter().any(|named| !held.contains(named));
            let is_to_settle = held.contains(&oid) && (lacks_one || may_settle.contains(&oid));
            if is_to_settle {
                to_settle.insert(oid, named.to_vec());
            }
        });
        let stays = stays.await?;
        let others = roots.others.into_iter().chain(oids(&roots.staged));
        let from: Vec<Oid> = others.chain(listed).collect();
        let others = self.walked(from, &stays, |_, _| {}).await?;

        let not_staying: Vec<Oid> = (others.iter().chain(stays.difference(&held)))
            .filter(|oid| !unsettled.contains(oid))
            .copied()
            .collect();
        for page in not_staying.chunks(self.page()) {
            let (base, oids) = (self.base, keys(page));
            land(self.ctx, UnreachedStep::Unsettle { base, oids }).await?;
        }
        self.settles(&Reach::over(to_settle).the_rest()).await?;
        self.closes(read).await
    }

    fn page(&self) -> usize {
        usize::try_from(self.bound.min(OBJECTS_A_STEP)).unwrap_or(usize::MAX)
    }

    async fn settles(&self, settled: &[Oid]) -> Result<(), Error> {
        for page in settled.chunks(self.page()) {
            let (base, oids) = (self.base, keys(page));
            land(self.ctx, UnreachedStep::Settle { base, oids }).await?;
        }
        Ok(())
    }

    async fn lets(
        &self,
        read: u64,
        oids: Vec<Vec<u8>>,
        unstaged: Vec<Vec<u8>>,
    ) -> Result<(), Error> {
        let step = UnreachedStep::Let {
            base: self.base,
            read,
            oids,
            unstaged,
        };
        land(self.ctx, step).await
    }

    async fn closes(&self, read: u64) -> Result<(), Error> {
        let base = self.base;
        land(self.ctx, UnreachedStep::Close { base, read }).await
    }

    fn roots(&self) -> Result<Roots, Error> {
        let heads: BTreeSet<(String, Vec<u8>)> = maps(self.ctx, &REPOS, self.bound)?
            .into_iter()
            .map(|(name, repo)| (name, repo.settings.head))
            .collect();
        let (at_heads, elsewhere): (Vec<_>, Vec<_>) = maps(self.ctx, &REFS, self.bound)?
            .into_iter()
            .partition(|(reference, _)| heads.contains(reference));
        let targets = |refs: Vec<Ref>| -> Vec<Oid> {
            refs.iter().filter_map(|(_, oid)| oid_from(oid)).collect()
        };
        let mut staying = targets(at_heads);
        staying.extend(oids(&sets(self.ctx, &STAYING, self.bound)?));
        let mut others = targets(elsewhere);
        for (_, tested) in maps(self.ctx, &MERGE_TESTED, self.bound)? {
            let staged = tested.staged().map(|staged| staged.commit.clone());
            others.extend(hex_roots([&staged]));
        }
        for (_, waits) in sets(self.ctx, &TO_PLACE, self.bound)? {
            others.extend(oid_from(&waits));
        }
        for (_, waits) in maps(self.ctx, &PLACING, self.bound)? {
            others.extend(oid_from(&waits));
        }
        let mut staged: Vec<Vec<u8>> = sets(self.ctx, &STAGED_BY, self.bound)?
            .into_iter()
            .map(|(oid, _, _)| oid)
            .collect();
        staged.dedup();
        Ok(Roots {
            staying,
            others,
            staged,
        })
    }

    fn open_changes(&self, roots: &mut Roots) -> Result<(), Error> {
        for (repo, _) in maps(self.ctx, &REPOS, self.bound)? {
            let open = CHANGES_BY_STATE.key(&(repo, ChangeState::Open as u8));
            for (repo, _, n) in sets_under(self.ctx, &CHANGES_BY_STATE, open, self.bound)? {
                let change = CHANGES.row_of(self.ctx, PROGRAM, &(repo.clone(), n))?;
                roots.others.extend(change.iter().flat_map(change_roots));
                self.reviews(roots, &(repo, n))?;
            }
        }
        Ok(())
    }

    fn every_change(&self, roots: &mut Roots) -> Result<(), Error> {
        for (key, change) in maps(self.ctx, &CHANGES, self.bound)? {
            match change.state {
                ChangeState::Merged => roots.staying.extend(change_roots(&change)),
                ChangeState::Open => {
                    roots.others.extend(change_roots(&change));
                    self.reviews(roots, &key)?;
                }
                ChangeState::Closed => {}
            }
        }
        Ok(())
    }

    fn reviews(&self, roots: &mut Roots, change: &(String, u64)) -> Result<(), Error> {
        let of_it = REVIEWS.key(change);
        for (_, review) in maps_under(self.ctx, &REVIEWS, of_it, self.bound)? {
            roots.others.extend(review_roots(&review));
        }
        Ok(())
    }

    fn keys<V: store::Row>(&self, table: &store::Map<Vec<u8>, V>) -> Result<Vec<Vec<u8>>, Error> {
        let rows = maps(self.ctx, table, self.bound)?;
        Ok(rows.into_iter().map(|(key, _)| key).collect())
    }

    async fn names(&self, unsettled: Vec<Oid>) -> Result<BTreeMap<Oid, Vec<Oid>>, Error> {
        let mut names = BTreeMap::new();
        let mut rest = unsettled;
        while !rest.is_empty() {
            let later = rest.split_off(rest.len().min(self.batch()));
            let children = self.asked(&rest).await?;
            let unanswered = rest.split_off(children.len());
            names.extend(rest.into_iter().zip(children));
            rest = unanswered.into_iter().chain(later).collect();
        }
        Ok(names)
    }

    async fn walked(
        &self,
        from: Vec<Oid>,
        before: &BTreeSet<Oid>,
        mut found: impl FnMut(Oid, &[Oid]),
    ) -> Result<BTreeSet<Oid>, Error> {
        let mut reached = BTreeSet::new();
        let mut pending = from;
        pending.retain(|oid| !before.contains(oid) && reached.insert(*oid));
        while !pending.is_empty() {
            let mut batch = pending.split_off(pending.len().saturating_sub(self.batch()));
            let children = self.asked(&batch).await?;
            pending.extend(batch.split_off(children.len()));
            for (oid, mut named) in batch.into_iter().zip(children) {
                found(oid, &named);
                named.retain(|oid| !before.contains(oid) && reached.insert(*oid));
                pending.extend(named);
            }
        }
        Ok(reached)
    }

    fn batch(&self) -> usize {
        usize::try_from(self.bound).unwrap_or(usize::MAX)
    }

    async fn asked(&self, batch: &[Oid]) -> Result<Vec<Vec<Oid>>, Error> {
        let query = Query::Reaches { oids: keys(batch) };
        let query = QueryAsk {
            program: PROGRAM.to_owned(),
            query: abi::encode(&query),
        };
        let answer = self.ctx.call_raw(QUERY, abi::encode(&query)).await?;
        let reply: Reply = abi::decode(&answer)
            .map_err(|fault| storage(format!("forge's Reaches answer: {}", fault.sentence)))?;
        let Reply::Reaches { children, .. } = reply else {
            return Err(storage("forge answered Reaches with another reply"));
        };
        let some_of_the_batch = (1..=batch.len()).contains(&children.len());
        if !some_of_the_batch {
            return Err(storage(format!(
                "forge answered what {} objects name, of {} asked",
                children.len(),
                batch.len()
            )));
        }
        Ok(children.iter().map(|named| oids(named)).collect())
    }
}

fn oids(keys: &[Vec<u8>]) -> Vec<Oid> {
    keys.iter().filter_map(|key| oid_from(key)).collect()
}

fn keys(oids: &[Oid]) -> Vec<Vec<u8>> {
    oids.iter().map(|oid| oid.as_bytes().to_vec()).collect()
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
    maps_under(ctx, table, table.prefix().as_bytes().to_vec(), bound)
}

fn maps_under<K, V>(
    ctx: &QueryCtx,
    table: &store::Map<K, V>,
    under: Vec<u8>,
    bound: u64,
) -> Result<Vec<(K, V::Value)>, Error>
where
    K: store::KeyCodec,
    V: store::Row,
{
    paged(under, bound, |range| {
        let page = table.rows_of(ctx, PROGRAM, range)?;
        let last = page.last().map(|(key, _)| table.key(key));
        Ok((page, last))
    })
}

fn sets<K: store::KeyCodec>(
    ctx: &QueryCtx,
    table: &store::Set<K>,
    bound: u64,
) -> Result<Vec<K>, Error> {
    sets_under(ctx, table, table.prefix().as_bytes().to_vec(), bound)
}

fn sets_under<K: store::KeyCodec>(
    ctx: &QueryCtx,
    table: &store::Set<K>,
    under: Vec<u8>,
    bound: u64,
) -> Result<Vec<K>, Error> {
    paged(under, bound, |range| {
        let page = table.rows_of(ctx, PROGRAM, range)?;
        let last = page.last().map(|key| table.key(key));
        Ok((page, last))
    })
}

fn paged<T>(
    under: Vec<u8>,
    bound: u64,
    page_of: impl Fn(Range) -> Result<(Vec<T>, Option<Vec<u8>>), Error>,
) -> Result<Vec<T>, Error> {
    let mut rows = Vec::new();
    let mut after: Option<Vec<u8>> = None;
    loop {
        let mut range = Range::prefix(under.clone());
        if let Some(after) = &after {
            range = range.after(after);
        }
        let (page, last) = page_of(range.limit(bound))?;
        let is_full = page.len() as u64 == bound;
        rows.extend(page);
        after = last;
        if !is_full {
            return Ok(rows);
        }
    }
}

async fn land(ctx: &Ctx, step: UnreachedStep) -> Result<(), Error> {
    let op = Op::Unreached { step };
    let asked = (PROGRAM.to_owned(), abi::encode(&op));
    ctx.call_raw(LAND, abi::encode(&asked)).await.map(drop)
}
