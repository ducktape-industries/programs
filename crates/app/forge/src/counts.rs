//! How often what may still go is named, and how it goes once nothing names it. An object forge stores waits
//! in `NAMED` until it lands, with how many held objects and roots (`roots.rs`, `stages.rs`) name it, and which
//! objects it counts in itself. At none it goes, and each object it counted in loses one. No git object names
//! itself, however long the way round, so what nothing reaches comes to none. What lands moves to `OBJECTS`,
//! with all beneath it, and is never let go of. What forge lacks has a row while something names it, and takes
//! the count over when it comes. A rebased commit names the head it was rebased from until it lands: from then on
//! it stands on its target alone, as a squash does.
//!
//! An act counts a root at once, and leaves the rest to forge's own runs in two queues: what the objects it
//! brought name (`TO_COUNT`), and what lost a name or landed (`TO_SETTLE`). A run settles only once every name
//! is counted, and ends by the rows it wrote and the names it read of them.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{BlobId, Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use gitcore::{Kind, Oid};
use store::Map;

use crate::Op;
use crate::held::{linked, names_of_held, oid_from};
use crate::objects::{ObjectStore, blob_id_of, oid_of, stored};
use crate::state::{
    COUNTED, HeldLink, LINKS, MADE_FROM, MadeFrom, NAMED, Named, OBJECTS, Queue, Stager, TO_COUNT,
    TO_SETTLE, ToCount, ToSettle, UNREACHED, WAITING, Waiting, place_of,
};

// `crates/sdk/moves/README.md`, rule 5.
const ROWS_A_RUN: u64 = 100;
const ROWS_OF_A_HOLD: u64 = 3;
const ROWS_OF_A_COMMIT: u64 = 2;
const NAMES_A_ROW: usize = 1_000;
const NAMES_READ_AS_A_ROW: usize = 200;

/// Objects of a run, and what each names, but for what is known to stay.
pub(crate) type Brought = BTreeMap<Oid, BTreeSet<Oid>>;

fn key_of(oid: &Oid) -> Vec<u8> {
    oid.as_bytes().to_vec()
}

pub(crate) fn may_go(ctx: &QueryCtx, oid: &Oid) -> Result<bool, Error> {
    let named = NAMED.get(ctx, &key_of(oid))?;
    Ok(named.is_some_and(|named| named.is_held()))
}

pub(crate) fn stays(ctx: &QueryCtx, oid: &Oid) -> Result<bool, Error> {
    Ok(OBJECTS.has(ctx, &key_of(oid)) || place_of(ctx, oid)?.is_some())
}

/// The row as it then stands. What stays has none.
fn up(ctx: &ExecCtx, oid: &Oid, times: u64) -> Result<Option<Named>, Error> {
    let key = key_of(oid);
    let mut named = match NAMED.get(ctx, &key)? {
        Some(named) => named,
        None if stays(ctx, oid)? => return Ok(None),
        None => Named::default(),
    };
    named.times += times;
    NAMED.put(ctx, &key, &named);
    Ok(Some(named))
}

/// The row as it then stands, which is no more where nothing names it.
fn down(ctx: &ExecCtx, oid: &Oid) -> Result<Option<Named>, Error> {
    let key = key_of(oid);
    let Some(mut named) = NAMED.get(ctx, &key)? else {
        return Ok(None);
    };
    named.times = named.times.saturating_sub(1);
    match named.times {
        0 => NAMED.remove(ctx, &key),
        _ => NAMED.put(ctx, &key, &named),
    }
    Ok(Some(named))
}

struct Queues<'a> {
    ctx: &'a ExecCtx,
    waiting: Waiting,
}

impl<'a> Queues<'a> {
    fn of(ctx: &'a ExecCtx) -> Result<Queues<'a>, Error> {
        let waiting = WAITING.get(ctx)?.unwrap_or_default();
        Ok(Queues { ctx, waiting })
    }

    fn add_to_count(&mut self, by: &Option<Stager>, names: &[(BlobId, u64)]) {
        for names in names.chunks(NAMES_A_ROW) {
            let row = ToCount {
                by: by.clone(),
                names: names.to_vec(),
            };
            TO_COUNT.put(self.ctx, &self.waiting.to_count.end, &row);
            self.waiting.to_count.end += 1;
        }
    }

    fn add_to_settle(&mut self, lands: bool, names: &[BlobId]) {
        for names in names.chunks(NAMES_A_ROW) {
            let names = names.to_vec();
            let row = ToSettle { lands, names };
            TO_SETTLE.put(self.ctx, &self.waiting.to_settle.end, &row);
            self.waiting.to_settle.end += 1;
        }
    }

    fn kept(self) -> Result<(), Error> {
        WAITING.put(self.ctx, &self.waiting);
        moves::book_apart(self.ctx, &Op::CarryOn)
    }
}

// A row may be missing where an upgrade cleared the queue.
fn taken<T: BorshSerialize + BorshDeserialize + BorshSchema>(
    ctx: &ExecCtx,
    rows: &Map<u64, T>,
    queue: &mut Queue,
) -> Result<Option<T>, Error> {
    while queue.first < queue.end {
        let at = queue.first;
        queue.first += 1;
        if let Some(row) = rows.get(ctx, &at)? {
            rows.remove(ctx, &at);
            return Ok(Some(row));
        }
    }
    Ok(None)
}

/// Keeps the row of each object a run brought. Those no other names are answered, each named once by the run
/// itself: a stage takes that name over, or it is taken away again.
pub(crate) fn brought(
    ctx: &ExecCtx,
    brought: &Brought,
    held_already: &Brought,
    stager: Option<Stager>,
) -> Result<Vec<Oid>, Error> {
    let mut times: BTreeMap<Oid, u64> = BTreeMap::new();
    for named in brought.values().flatten() {
        *times.entry(*named).or_default() += 1;
    }
    let is_counted = COUNTED.get(ctx)?.is_some();
    let mut alone = Vec::new();
    for (oid, names) in brought {
        let by_the_run = || {
            alone.push(*oid);
            1
        };
        let times = times.remove(oid).unwrap_or_else(by_the_run);
        match is_counted {
            true => may_go_from_now(ctx, oid, times, names)?,
            false => stays_from_now(ctx, oid),
        }
    }
    if stager.is_some() {
        for named in held_already.values().flatten() {
            times.entry(*named).or_default();
        }
    }
    let of_others: Vec<(BlobId, u64)> = (times.iter())
        .map(|(oid, times)| (blob_id_of(oid), *times))
        .collect();
    if !of_others.is_empty() {
        let mut queues = Queues::of(ctx)?;
        queues.add_to_count(&stager, &of_others);
        queues.kept()?;
    }
    Ok(alone)
}

fn may_go_from_now(
    ctx: &ExecCtx,
    oid: &Oid,
    times: u64,
    names: &BTreeSet<Oid>,
) -> Result<(), Error> {
    let key = key_of(oid);
    let awaited = NAMED.get(ctx, &key)?.unwrap_or_default();
    let times = awaited.times + times;
    let names = Some(names.iter().map(blob_id_of).collect());
    NAMED.put(ctx, &key, &Named { times, names });
    Ok(())
}

fn stays_from_now(ctx: &ExecCtx, oid: &Oid) {
    NAMED.remove(ctx, &key_of(oid));
    OBJECTS.insert(ctx, &key_of(oid));
}

pub(crate) fn named(ctx: &ExecCtx, oid: &Oid) -> Result<bool, Error> {
    listed(ctx, [oid])?;
    Ok(up(ctx, oid, 1)?.is_some())
}

pub(crate) fn unnamed(ctx: &ExecCtx, oids: impl IntoIterator<Item = Oid>) -> Result<(), Error> {
    let may_go = |oid: &Oid| NAMED.has(ctx, &key_of(oid));
    let once_less = oids.into_iter().filter(may_go);
    let once_less: Vec<BlobId> = once_less.map(|oid| blob_id_of(&oid)).collect();
    if once_less.is_empty() {
        return Ok(());
    }
    let mut queues = Queues::of(ctx)?;
    queues.add_to_settle(false, &once_less);
    queues.kept()
}

/// It stays for good, with all beneath it. The name it gets here is never taken away.
pub(crate) fn landed(ctx: &ExecCtx, oid: &Oid) -> Result<(), Error> {
    let no_longer_named = stands_on_its_target_alone(ctx, oid)?;
    let stays_already = !named(ctx, oid)?;
    if stays_already {
        return Ok(());
    }
    let mut queues = Queues::of(ctx)?;
    queues.add_to_settle(false, no_longer_named.as_slice());
    queues.add_to_settle(true, &[blob_id_of(oid)]);
    queues.kept()
}

/// What a rebased commit was rebased from, for one whose change has ended.
pub(crate) fn let_its_old_head_go(ctx: &ExecCtx, oid: &Oid) -> Result<(), Error> {
    let Some(no_longer_named) = stands_on_its_target_alone(ctx, oid)? else {
        return Ok(());
    };
    let mut queues = Queues::of(ctx)?;
    queues.add_to_settle(false, &[no_longer_named]);
    queues.kept()
}

/// Lets a rebased commit's old head go from its row. The head, where the commit counted in it until now.
fn stands_on_its_target_alone(ctx: &ExecCtx, oid: &Oid) -> Result<Option<BlobId>, Error> {
    let key = key_of(oid);
    let Some(made) = MADE_FROM.get(ctx, &key)? else {
        return Ok(None);
    };
    let Some(rebased) = made.rebased.as_deref().and_then(oid_from) else {
        return Ok(None);
    };
    let squashed = MadeFrom {
        rebased: None,
        ..made
    };
    MADE_FROM.put(ctx, &key, &squashed);
    let Some(mut named) = NAMED.get(ctx, &key)? else {
        return Ok(None);
    };
    let rebased = blob_id_of(&rebased);
    let counted_in = named.names.as_mut().and_then(|names| {
        let at = names.iter().position(|name| *name == rebased)?;
        Some(names.remove(at))
    });
    NAMED.put(ctx, &key, &named);
    Ok(counted_in)
}

/// What something that stays names: it stays too, with all beneath it. The name each gets here is never taken away.
pub(crate) fn stay(ctx: &ExecCtx, oids: &BTreeSet<Oid>) -> Result<(), Error> {
    if oids.is_empty() {
        return Ok(());
    }
    let ids: Vec<BlobId> = oids.iter().map(blob_id_of).collect();
    let once_each: Vec<(BlobId, u64)> = ids.iter().map(|id| (*id, 1)).collect();
    let mut queues = Queues::of(ctx)?;
    queues.add_to_count(&None, &once_each);
    queues.add_to_settle(true, &ids);
    queues.kept()
}

/// Lists each of `oids` that stands by its blob alone, with a hold of forge's own.
pub(crate) fn listed<'o>(
    ctx: &ExecCtx,
    oids: impl IntoIterator<Item = &'o Oid>,
) -> Result<(), Error> {
    for oid in oids {
        if !stored(ctx, oid)? {
            listed_late(ctx, oid)?;
        }
    }
    Ok(())
}

fn listed_late(ctx: &ExecCtx, oid: &Oid) -> Result<(), Error> {
    let header = ctx.blob_stat(blob_id_of(oid));
    let is_an_object = header.is_some_and(|header| Kind::parse(header.kind.as_bytes()).is_ok());
    if !is_an_object {
        return Ok(());
    }
    ctx.blob_hold_on(blob_id_of(oid), OBJECTS.key(&key_of(oid)))?;
    stays_from_now(ctx, oid);
    let store = ObjectStore::new(ctx);
    linked(ctx, &store, oid);
    stay(ctx, &names_of_held(&store, oid).unwrap_or_default())
}

pub(crate) fn has_more(ctx: &QueryCtx) -> Result<bool, Error> {
    let waiting = WAITING.get(ctx)?.unwrap_or_default();
    let [to_count, to_settle] =
        [waiting.to_count, waiting.to_settle].map(|queue| queue.first < queue.end);
    Ok(COUNTED.get(ctx)?.is_some() && (to_count || to_settle))
}

/// Goes on with what waits, in the rows that the places a run gave leave of it.
pub(crate) fn page(ctx: &ExecCtx, placed: u64) -> Result<(), Error> {
    let left = ROWS_A_RUN.saturating_sub(placed);
    let has_work = left > 0 && has_more(ctx)?;
    if !has_work {
        return Ok(());
    }
    let mut run = Run {
        ctx,
        queues: Queues::of(ctx)?,
        left,
        gone: 0,
        gone_bytes: 0,
    };
    run.counts()?;
    run.settles()?;
    run.ends()
}

struct Run<'a> {
    ctx: &'a ExecCtx,
    queues: Queues<'a>,
    left: u64,
    gone: u64,
    gone_bytes: u64,
}

impl Run<'_> {
    fn writes(&mut self, rows: u64) {
        self.left = self.left.saturating_sub(rows);
    }

    fn reads(&mut self, named: &Option<Named>) {
        let names = named.as_ref().and_then(|named| named.names.as_ref());
        let names = names.map_or(0, Vec::len);
        self.writes((names / NAMES_READ_AS_A_ROW) as u64);
    }

    fn counts(&mut self) -> Result<(), Error> {
        while self.left > 0 {
            let queue = &mut self.queues.waiting.to_count;
            let Some(ToCount { by, mut names }) = taken(self.ctx, &TO_COUNT, queue)? else {
                return Ok(());
            };
            self.writes(1);
            while self.left > 0 {
                let Some((name, times)) = names.pop() else {
                    break;
                };
                self.count(&by, &name, times)?;
            }
            self.queues.add_to_count(&by, &names);
        }
        Ok(())
    }

    fn count(&mut self, by: &Option<Stager>, name: &BlobId, times: u64) -> Result<(), Error> {
        self.writes(1);
        let oid = oid_of(name);
        let ended = |by: &Stager| crate::stages::ended(self.ctx, by, &oid);
        let of_the_stage = u64::from(by.as_ref().is_some_and(ended));
        match times.checked_sub(of_the_stage) {
            Some(0) => {}
            Some(times) => {
                let named = up(self.ctx, &oid, times)?;
                self.reads(&named);
            }
            None => self.queues.add_to_settle(false, &[*name]),
        }
        Ok(())
    }

    fn settles(&mut self) -> Result<(), Error> {
        while self.left > 0 {
            let queue = &mut self.queues.waiting.to_settle;
            let Some(ToSettle { lands, mut names }) = taken(self.ctx, &TO_SETTLE, queue)? else {
                return Ok(());
            };
            self.writes(1);
            while self.left > 0 {
                let Some(name) = names.pop() else {
                    break;
                };
                let beneath = match lands {
                    true => self.lands(&oid_of(&name))?,
                    false => self.unnamed(&oid_of(&name))?,
                };
                names.extend(beneath);
            }
            self.queues.add_to_settle(lands, &names);
        }
        Ok(())
    }

    /// What it counted in, if it goes.
    fn unnamed(&mut self, oid: &Oid) -> Result<Vec<BlobId>, Error> {
        self.writes(1);
        let named = down(self.ctx, oid)?;
        self.reads(&named);
        let gone = named.filter(|named| named.times == 0);
        let Some(names) = gone.and_then(|named| named.names) else {
            return Ok(Vec::new());
        };
        self.lets_go(oid)?;
        Ok(names)
    }

    fn lands(&mut self, oid: &Oid) -> Result<Vec<BlobId>, Error> {
        self.writes(2);
        let no_longer_named = stands_on_its_target_alone(self.ctx, oid)?;
        self.queues.add_to_settle(false, no_longer_named.as_slice());
        let named = NAMED.get(self.ctx, &key_of(oid))?;
        self.reads(&named);
        let Some(names) = named.and_then(|named| named.names) else {
            return Ok(Vec::new());
        };
        stays_from_now(self.ctx, oid);
        Ok(names)
    }

    fn lets_go(&mut self, oid: &Oid) -> Result<(), Error> {
        let (blob, key) = (blob_id_of(oid), key_of(oid));
        let header = self.ctx.blob_stat(blob);
        self.gone += 1;
        self.gone_bytes += header.as_ref().map_or(0, |header| header.len);
        self.writes(ROWS_OF_A_HOLD);
        self.ctx.blob_release(blob);
        let has_rows_of_its_own =
            header.is_none_or(|header| matches!(header.kind.as_str(), "commit" | "tag"));
        if has_rows_of_its_own {
            let of_its_place = crate::placing::let_go(self.ctx, &key)?;
            self.writes(ROWS_OF_A_COMMIT + of_its_place);
            LINKS.remove(self.ctx, &key);
            MADE_FROM.remove(self.ctx, &key);
        }
        Ok(())
    }

    fn ends(self) -> Result<(), Error> {
        WAITING.put(self.ctx, &self.queues.waiting);
        if self.gone > 0 {
            let mut unreached = UNREACHED.get(self.ctx)?.unwrap_or_default();
            unreached.released += self.gone;
            unreached.released_bytes += self.gone_bytes;
            unreached.open = None;
            UNREACHED.put(self.ctx, &unreached);
        }
        Ok(())
    }
}

pub(crate) fn awaited_page(
    ctx: &ExecCtx,
    after: Option<&[u8]>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let page = LINKS.batch(ctx, after, limit)?;
    for (key, link) in page.rows {
        let Some(oid) = oid_from(&key) else {
            continue;
        };
        listed(ctx, [&oid])?;
        if !stored(ctx, &oid)? {
            continue;
        }
        let made = MADE_FROM.get(ctx, &key)?;
        let rebased = made.and_then(|made| oid_from(&made.rebased?));
        let names: BTreeSet<Oid> = match link {
            HeldLink::Commit { tree, parents, .. } => {
                let named = parents.iter().chain([&tree]).map(oid_of);
                named.chain(rebased).collect()
            }
            HeldLink::Tag(object) => [oid_of(&object)].into(),
        };
        for named in &names {
            up(ctx, named, 1)?;
        }
    }
    Ok(page.next)
}

#[cfg(test)]
mod tests;
