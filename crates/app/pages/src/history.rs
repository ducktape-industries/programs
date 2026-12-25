//! Each page's history: runs of one author's edits over a set of blocks, told of each block as an
//! edit changes it and written of how it stood before; each block's runs and authors; and versions
//! frozen whole, with what the page says otherwise since.
use std::collections::{BTreeMap, BTreeSet};

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Range, corrupt, invalid, not_found};
use store::{Listing, PageRequest, PageResponse, PageRows};

use crate::rules::{editor, misfit};
use crate::state::{
    AUTHORS, Authored, BLOCK_RUNS, BLOCKS, FROZEN, FROZEN_BLOCKS, LATEST, OPEN, OPEN_BLOCK,
    OpenRun, RUNS, RunRow, SEEN, SHAPES, WRITERS,
};
use crate::{
    After, Author, Before, BlockId, BlockRun, ChangedBlock, Editor, FrozenBlock, Hash, KeptShape,
    Marked, PageBlock, PageId, Run, RunBlock, RunHead, RunState, Shape, Version, notes, shape_hash,
    text,
};

/// A run closing: its author, its number and its row with every after filled in.
struct Closing {
    by: AccountNumber,
    run: u64,
    row: RunRow,
}

/// What an edit does to its author's run once the closings are written.
enum Next {
    /// The edit touched no block.
    Nothing,
    /// The edit stayed in the author's open run.
    Extend {
        by: AccountNumber,
        open: OpenRun,
        seq: u64,
        touched: Vec<BlockId>,
    },
    /// The edit opens a run of its own.
    Open {
        by: AccountNumber,
        run: u64,
        seq: u64,
        row: RunRow,
        tells_the_page: bool,
    },
}

/// The history writes one edit makes, read of the blocks as they stood before it.
pub(crate) struct Plan<'a> {
    before: &'a BTreeMap<BlockId, Option<PageBlock>>,
    shapes: BTreeMap<Hash, Shape>,
    closings: Vec<Closing>,
    next: Next,
}

impl<'a> Plan<'a> {
    fn over(before: &'a BTreeMap<BlockId, Option<PageBlock>>) -> Self {
        Plan {
            before,
            shapes: BTreeMap::new(),
            closings: Vec::new(),
            next: Next::Nothing,
        }
    }

    fn shape_of(
        &mut self,
        ctx: &QueryCtx,
        page: PageId,
        block: BlockId,
    ) -> Result<Option<Hash>, Error> {
        let shape = match self.before.get(&block) {
            Some(before) => before.as_ref().map(Shape::of),
            None => (BLOCKS.get(ctx, &(page, block))?.as_ref()).map(Shape::of),
        };
        Ok(shape.map(|shape| self.keep(ctx, shape)))
    }

    fn keep(&mut self, ctx: &QueryCtx, shape: Shape) -> Hash {
        let hash = shape_hash(&shape);
        let is_planned = self.shapes.contains_key(&hash);
        let is_new = !is_planned && !SHAPES.has(ctx, &hash);
        if is_new {
            self.shapes.insert(hash, shape);
        }
        hash
    }

    fn close(&mut self, ctx: &QueryCtx, page: PageId, by: AccountNumber) -> Result<(), Error> {
        let Some(open) = OPEN.get(ctx, &(page, by))? else {
            return Ok(());
        };
        let mut row = RUNS
            .get(ctx, &(page, !open.run))?
            .ok_or_else(|| corrupt(OPEN.prefix(), &by.to_be_bytes(), "an open run with no row"))?;
        for (block, _, after) in &mut row.blocks {
            *after = match self.shape_of(ctx, page, *block)? {
                Some(hash) => After::Shape(hash),
                None => After::Removed,
            };
        }
        row.state = RunState::Closed;
        self.closings.push(Closing {
            by,
            run: open.run,
            row,
        });
        Ok(())
    }

    fn open(
        &mut self,
        ctx: &QueryCtx,
        page: PageId,
        by: AccountNumber,
        seq: u64,
        touched: &[BlockId],
    ) -> Result<(), Error> {
        let newest = RUNS.scan(ctx, RUNS.prefix_of(&page).limit(1))?;
        let newest = newest.first();
        let run = newest.map_or(1, |((_, newest), _)| !newest + 1);
        let tells_the_page = newest.is_none_or(|(_, row)| row.by != by);
        let mut blocks = Vec::new();
        for block in touched {
            let before = match self.shape_of(ctx, page, *block)? {
                Some(hash) => Before::Shape(hash),
                None => Before::New,
            };
            blocks.push((*block, before, After::Open));
        }
        let row = RunRow {
            by,
            from_seq: seq,
            height: ctx.env().height,
            state: RunState::Open,
            blocks,
        };
        self.next = Next::Open {
            by,
            run,
            seq,
            row,
            tells_the_page,
        };
        Ok(())
    }

    pub(crate) fn write(self, ctx: &ExecCtx, page: PageId) {
        for (hash, shape) in &self.shapes {
            SHAPES.put(ctx, hash, shape);
        }
        for Closing { by, run, row } in &self.closings {
            for (block, ..) in &row.blocks {
                OPEN_BLOCK.remove(ctx, &(page, *block));
            }
            RUNS.put(ctx, &(page, !run), row);
            OPEN.remove(ctx, &(page, *by));
        }
        match self.next {
            Next::Nothing => {}
            Next::Extend {
                by,
                open,
                seq,
                touched,
            } => {
                LATEST.remove(ctx, &(page, !open.to_seq, open.run));
                LATEST.insert(ctx, &(page, !seq, open.run));
                let extended = OpenRun {
                    run: open.run,
                    to_seq: seq,
                };
                OPEN.put(ctx, &(page, by), &extended);
                note_edits(ctx, page, by, open.run, seq, touched);
            }
            Next::Open {
                by,
                run,
                seq,
                row,
                tells_the_page,
            } => {
                for (block, ..) in &row.blocks {
                    OPEN_BLOCK.put(ctx, &(page, *block), &by);
                }
                RUNS.put(ctx, &(page, !run), &row);
                OPEN.put(ctx, &(page, by), &OpenRun { run, to_seq: seq });
                LATEST.insert(ctx, &(page, !seq, run));
                let blocks = row.blocks.iter().map(|(block, ..)| *block);
                note_edits(ctx, page, by, run, seq, blocks);
                if tells_the_page {
                    crate::discussed::tell_edited(ctx, page, by, run);
                }
            }
        }
    }
}

fn note_edits(
    ctx: &ExecCtx,
    page: PageId,
    by: AccountNumber,
    run: u64,
    seq: u64,
    blocks: impl IntoIterator<Item = BlockId>,
) {
    for block in blocks {
        BLOCK_RUNS.put(ctx, &(page, block, !run), &seq);
        let still_there = BLOCKS.has(ctx, &(page, block));
        if still_there {
            note_author(ctx, (page, block, by), &Authored { to_seq: seq, run });
        }
    }
}

pub(crate) fn editing(
    ctx: &QueryCtx,
    page: PageId,
    list: &PageRequest,
) -> Result<PageResponse<Editor>, Error> {
    Ok(OPEN_BLOCK
        .range_of(ctx, &page, list)?
        .map(|((_, block), by)| Editor { block, by }))
}

pub(crate) fn editing_of(
    ctx: &QueryCtx,
    page: PageId,
    blocks: &[BlockId],
    list: &PageRequest,
) -> Result<PageResponse<Editor>, Error> {
    let scope = PageRequest::scope_of(&(page, blocks.to_vec()));
    let asked = list.listing(ctx, scope)?.slice(blocks)?;
    let mut items = Vec::new();
    for block in asked.items {
        if let Some(by) = OPEN_BLOCK.get(ctx, &(page, block))? {
            items.push(Editor { block, by });
        }
    }
    Ok(PageResponse {
        height: asked.height,
        items,
        next: asked.next,
    })
}

/// The blocks an op changed, in the order it first did, each as it stood before the op.
#[derive(Default)]
pub(crate) struct Touched {
    blocks: Vec<BlockId>,
    before: BTreeMap<BlockId, Option<PageBlock>>,
}

impl Touched {
    /// `block` is about to change.
    pub(crate) fn touch(
        &mut self,
        ctx: &QueryCtx,
        page: PageId,
        block: BlockId,
    ) -> Result<(), Error> {
        if self.before.contains_key(&block) {
            return Ok(());
        }
        let stands = BLOCKS.get(ctx, &(page, block))?;
        self.before.insert(block, stands);
        self.blocks.push(block);
        Ok(())
    }

    pub(crate) fn each(&self) -> impl Iterator<Item = (BlockId, Option<&PageBlock>)> {
        let stood = |block: &BlockId| self.before.get(block).and_then(Option::as_ref);
        self.blocks.iter().map(move |block| (*block, stood(block)))
    }
}

pub(crate) fn plan<'a>(
    ctx: &QueryCtx,
    page: PageId,
    by: AccountNumber,
    seq: u64,
    touched: &'a Touched,
) -> Result<Plan<'a>, Error> {
    let mut plan = Plan::over(&touched.before);
    let touched = &touched.blocks;
    if touched.is_empty() {
        return Ok(plan);
    }
    let mut held_by_others = BTreeSet::new();
    let mut all_held_by_the_author = true;
    for block in touched {
        match OPEN_BLOCK.get(ctx, &(page, *block))? {
            Some(holder) if holder == by => {}
            Some(holder) => {
                held_by_others.insert(holder);
                all_held_by_the_author = false;
            }
            None => all_held_by_the_author = false,
        }
    }
    for other in held_by_others {
        plan.close(ctx, page, other)?;
    }
    if let Some(open) = OPEN.get(ctx, &(page, by))? {
        if all_held_by_the_author {
            plan.next = Next::Extend {
                by,
                open,
                seq,
                touched: touched.clone(),
            };
            return Ok(plan);
        }
        plan.close(ctx, page, by)?;
    }
    plan.open(ctx, page, by, seq, touched)?;
    Ok(plan)
}

pub(crate) fn freeze(
    ctx: &ExecCtx,
    page: PageId,
    note: String,
    marks: Vec<Marked>,
) -> Result<(), Error> {
    let (sender, row) = editor(ctx, page)?;
    text::marks_fit(&note, &marks).map_err(misfit)?;
    let nothing_changed = BTreeMap::new();
    let mut plan = Plan::over(&nothing_changed);
    for ((_, by), _) in OPEN.scan(ctx, OPEN.prefix_of(&page))? {
        plan.close(ctx, page, by)?;
    }
    let n = FROZEN
        .scan(ctx, FROZEN.prefix_of(&page).limit(1))?
        .first()
        .map_or(1, |((_, newest), _)| !newest + 1);
    let mut kept = Vec::new();
    for (_, block) in BLOCKS.scan(ctx, BLOCKS.prefix_of(&page))? {
        let hash = plan.keep(ctx, Shape::of(&block));
        kept.push((block.id, hash));
    }
    plan.write(ctx, page);
    for (block, hash) in kept {
        FROZEN_BLOCKS.put(ctx, &(page, n, block), &hash);
    }
    let version = Version {
        n,
        seq: row.seq,
        by: sender,
        height: ctx.env().height,
        note,
        marks,
    };
    FROZEN.put(ctx, &(page, !n), &version);
    notes::tell_mentioned(
        ctx,
        sender,
        notes::VERSION,
        format!("{page}.v{n}"),
        &version.marks,
    )?;
    ctx.set_return_data(abi::encode(&n));
    Ok(())
}

fn run_of(ctx: &QueryCtx, (page, newest_seq, run): (PageId, u64, u64)) -> Result<Run, Error> {
    let row = RUNS
        .get(ctx, &(page, !run))?
        .ok_or_else(|| corrupt(LATEST.prefix(), &run.to_be_bytes(), "a run with no row"))?;
    Ok(Run {
        run,
        by: row.by,
        from_seq: row.from_seq,
        to_seq: !newest_seq,
        height: row.height,
        state: row.state,
        blocks: row.blocks,
    })
}

pub(crate) fn runs(
    ctx: &QueryCtx,
    page: PageId,
    list: &PageRequest,
) -> Result<PageResponse<Run>, Error> {
    LATEST
        .range_of(ctx, &page, list)?
        .try_map(|key| run_of(ctx, key))
}

pub(crate) fn run_heads(
    ctx: &QueryCtx,
    page: PageId,
    list: &PageRequest,
) -> Result<PageRows<RunHead>, Error> {
    let heads = LATEST.range_of(ctx, &page, list)?.try_map(|key| {
        let run = run_of(ctx, key)?;
        Ok(RunHead {
            run: run.run,
            by: run.by,
            from_seq: run.from_seq,
            to_seq: run.to_seq,
            height: run.height,
            state: run.state,
            first: run.blocks.first().map(|(block, ..)| *block),
            blocks: run.blocks.len() as u64,
        })
    })?;
    Ok(heads.into())
}

pub(crate) fn run_blocks(
    ctx: &QueryCtx,
    page: PageId,
    run: u64,
    list: &PageRequest,
) -> Result<PageRows<RunBlock>, Error> {
    let listing = list.listing(ctx, PageRequest::scope_of(&(page, run)))?;
    let row = RUNS.get(ctx, &(page, !run))?;
    let blocks = row.map(|row| row.blocks).unwrap_or_default();
    let asked = listing.slice(&blocks)?;
    let blocks = asked.map(|(block, before, after)| RunBlock {
        block,
        before,
        after,
    });
    Ok(blocks.into())
}

pub(crate) fn unseen(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: PageId,
    list: &PageRequest,
) -> Result<PageResponse<Run>, Error> {
    let seen = SEEN.get(ctx, &(account, page))?.unwrap_or(0);
    let listing = list.listing(ctx, PageRequest::scope_of(&(account, page)))?;
    let mut scan = Range::new(LATEST.key(&page), Some(LATEST.key(&(page, !seen))));
    if let Some(after) = listing.after() {
        let start = scan.start.clone();
        scan = scan.after(after);
        scan.start = scan.start.max(start);
    }
    let scan = scan.limit(listing.limit().saturating_add(1));
    let rows = LATEST
        .scan(ctx, scan)?
        .into_iter()
        .map(|key| Ok((LATEST.key(&key), run_of(ctx, key)?)))
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(listing.reply(rows))
}

pub(crate) fn versions(
    ctx: &QueryCtx,
    page: PageId,
    list: &PageRequest,
) -> Result<PageResponse<Version>, Error> {
    Ok(FROZEN
        .range_of(ctx, &page, list)?
        .map(|(_, version)| version))
}

pub(crate) fn frozen(
    ctx: &QueryCtx,
    page: PageId,
    n: u64,
    list: &PageRequest,
) -> Result<PageResponse<FrozenBlock>, Error> {
    Ok(FROZEN_BLOCKS
        .range_of(ctx, &(page, n), list)?
        .map(|((_, _, block), hash)| FrozenBlock { block, hash }))
}

pub(crate) fn shapes(
    ctx: &QueryCtx,
    hashes: &[Hash],
    list: &PageRequest,
) -> Result<PageResponse<KeptShape>, Error> {
    let listing = list.listing(ctx, PageRequest::scope_of(&hashes.to_vec()))?;
    listing.slice(hashes)?.try_map(|hash| {
        Ok(KeptShape {
            hash,
            shape: SHAPES.get(ctx, &hash)?,
        })
    })
}

pub(crate) fn block_runs(
    ctx: &QueryCtx,
    page: PageId,
    block: BlockId,
    list: &PageRequest,
) -> Result<PageResponse<BlockRun>, Error> {
    BLOCK_RUNS
        .range_of(ctx, &(page, block), list)?
        .try_map(|((_, _, newest_first), to_seq)| {
            let run = !newest_first;
            let missing = || corrupt(BLOCK_RUNS.prefix(), &run.to_be_bytes(), "a block's run");
            let row = RUNS.get(ctx, &(page, newest_first))?.ok_or_else(missing)?;
            let (_, before, after) = (row.blocks.into_iter())
                .find(|(held, ..)| *held == block)
                .ok_or_else(missing)?;
            Ok(BlockRun {
                run,
                by: row.by,
                from_seq: row.from_seq,
                to_seq,
                height: row.height,
                state: row.state,
                before,
                after,
            })
        })
}

pub(crate) fn authors(
    ctx: &QueryCtx,
    page: PageId,
    list: &PageRequest,
) -> Result<PageResponse<Author>, Error> {
    Ok(AUTHORS
        .range_of(ctx, &page, list)?
        .map(|((_, block, by), authored)| Author {
            block,
            by,
            to_seq: authored.to_seq,
            run: authored.run,
        }))
}

/// The blocks that stand otherwise than version `n` kept them, each by who edited it last.
pub(crate) fn changed_since(
    ctx: &QueryCtx,
    page: PageId,
    n: u64,
    list: &PageRequest,
) -> Result<PageRows<ChangedBlock>, Error> {
    let version = FROZEN
        .get(ctx, &(page, !n))?
        .ok_or_else(|| not_found(format!("page {page} has no version {n}")))?;
    let listing = list.listing(ctx, PageRequest::scope_of(&(page, n)))?;
    let (edited, next) = edited_since(ctx, page, version.seq, &listing)?;
    let mut items = Vec::new();
    for Edited { block, by, run } in edited {
        if !is_its_last_run(ctx, page, block, run)? {
            continue;
        }
        let Some(row) = BLOCKS.get(ctx, &(page, block))? else {
            continue;
        };
        let stood = FROZEN_BLOCKS.get(ctx, &(page, n, block))?;
        if stood != Some(shape_hash(&Shape::of(&row))) {
            items.push(ChangedBlock { block, by });
        }
    }
    Ok(listing.page(items, next).into())
}

/// A block as a run holds it.
struct Edited {
    block: BlockId,
    by: AccountNumber,
    run: u64,
}

/// A page of the blocks of the runs opened after `seq`, the newest run first, and where the next
/// one goes on: in which run, by its key, and past how many of its blocks. A freeze closes every
/// open run, so what was edited since a version is in the runs opened after it.
fn edited_since(
    ctx: &QueryCtx,
    page: PageId,
    seq: u64,
    listing: &Listing,
) -> Result<(Vec<Edited>, Option<Vec<u8>>), Error> {
    let limit = listing.limit() as usize;
    let (mut at, mut past): (u64, u64) = match listing.after() {
        Some(after) => abi::decode(after).map_err(|_| invalid("a page cursor does not decode"))?,
        None => (0, 0),
    };
    let mut edited = Vec::new();
    while edited.len() < limit {
        let mut runs = RUNS.prefix_of(&page);
        runs.start = RUNS.key(&(page, at));
        let newest = RUNS.scan(ctx, runs.limit(1))?.pop();
        let Some(((_, key), row)) = newest.filter(|(_, row)| row.from_seq > seq) else {
            return Ok((edited, None));
        };
        let passed = if key == at { past as usize } else { 0 };
        let room = limit - edited.len();
        let read = row.blocks.iter().skip(passed).take(room);
        edited.extend(read.map(|(block, ..)| Edited {
            block: *block,
            by: row.by,
            run: !key,
        }));
        (at, past) = match row.blocks.len() > passed.saturating_add(room) {
            true => (key, (passed + room) as u64),
            false => (key + 1, 0),
        };
    }
    Ok((edited, Some(abi::encode(&(at, past)))))
}

/// A run on a block opens once every other that held it has closed, so the last is who edited it
/// last.
fn is_its_last_run(ctx: &QueryCtx, page: PageId, block: BlockId, run: u64) -> Result<bool, Error> {
    let last = BLOCK_RUNS.scan(ctx, BLOCK_RUNS.prefix_of(&(page, block)).limit(1))?;
    Ok(last.first().is_some_and(|((.., last), _)| !last == run))
}

pub(crate) fn index_history_page(
    ctx: &ExecCtx,
    list: PageRequest,
) -> Result<Option<Vec<u8>>, Error> {
    let listing = list.listing(ctx, PageRequest::scope_of(&LATEST.prefix()))?;
    let mut walk = Range::prefix(LATEST.prefix()).reverse();
    if let Some(before) = listing.after() {
        walk.end = Some(before.to_vec());
    }
    let limit = listing.limit();
    let mut runs = LATEST.scan(ctx, walk.limit(limit.saturating_add(1)))?;
    let goes_on = runs.len() as u64 > limit;
    runs.truncate(limit as usize);
    for (page, newest_seq, run) in &runs {
        index_run(ctx, *page, *run, !newest_seq)?;
    }
    let resume_before = runs.last().filter(|_| goes_on).map(|key| LATEST.key(key));
    let answered = listing.page(Vec::<()>::new(), resume_before);
    Ok(answered.next)
}

pub(crate) fn index_history(ctx: &ExecCtx, list: PageRequest) -> Result<(), Error> {
    let answered = index_history_page(ctx, list)?;
    ctx.set_return_data(abi::encode(&answered));
    Ok(())
}

fn note_author(
    ctx: &ExecCtx,
    (page, block, by): (PageId, BlockId, AccountNumber),
    authored: &Authored,
) {
    AUTHORS.put(ctx, &(page, block, by), authored);
    WRITERS.insert(ctx, &(page, by));
}

fn index_run(ctx: &ExecCtx, page: PageId, run: u64, to_seq: u64) -> Result<(), Error> {
    let row = RUNS
        .get(ctx, &(page, !run))?
        .ok_or_else(|| corrupt(LATEST.prefix(), &run.to_be_bytes(), "a run with no row"))?;
    for (block, ..) in &row.blocks {
        let noted_by_an_edit = BLOCK_RUNS.has(ctx, &(page, *block, !run));
        if noted_by_an_edit {
            continue;
        }
        BLOCK_RUNS.put(ctx, &(page, *block, !run), &to_seq);
        let still_there = BLOCKS.has(ctx, &(page, *block));
        let kept = AUTHORS.get(ctx, &(page, *block, row.by))?;
        let kept_is_later = kept.is_some_and(|kept| kept.to_seq >= to_seq);
        if still_there & !kept_is_later {
            note_author(ctx, (page, *block, row.by), &Authored { to_seq, run });
        }
    }
    Ok(())
}
