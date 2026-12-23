//! Each page's history: runs of one author's edits over a set of blocks, planned from the blocks
//! as they stood before an edit and written once it lands, each block's runs and authors, and
//! versions frozen whole.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, Range, corrupt};
use store::{PageRequest, PageResponse};

use crate::rules::{editor, misfit};
use crate::state::{
    AUTHORS, Authored, BLOCK_RUNS, BLOCKS, FROZEN, FROZEN_BLOCKS, LATEST, OPEN, OPEN_BLOCK, ORDER,
    OpenRun, RUNS, RunRow, SEEN, SHAPES, WRITERS,
};
use crate::{
    After, Author, Before, BlockEdit, BlockId, BlockRun, Editor, FrozenBlock, Hash, KeptShape,
    Marked, PageId, Run, RunState, Shape, Version, notes, shape_hash, text,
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

/// The history writes one edit makes, read before the edit applies.
pub(crate) struct Plan {
    shapes: Vec<(Hash, Shape)>,
    closings: Vec<Closing>,
    next: Next,
}

impl Plan {
    fn shape_of(
        &mut self,
        ctx: &QueryCtx,
        page: PageId,
        block: BlockId,
    ) -> Result<Option<Hash>, Error> {
        let Some(row) = BLOCKS.get(ctx, &(page, block))? else {
            return Ok(None);
        };
        Ok(Some(self.keep(ctx, Shape::of(&row))))
    }

    fn keep(&mut self, ctx: &QueryCtx, shape: Shape) -> Hash {
        let hash = shape_hash(&shape);
        let planned = self.shapes.iter().any(|(kept, _)| *kept == hash);
        let new = !planned & !SHAPES.has(ctx, &hash);
        if new {
            self.shapes.push((hash, shape));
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

fn named(edit: &BlockEdit) -> BlockId {
    match edit {
        BlockEdit::Insert { block, .. }
        | BlockEdit::EditText { block, .. }
        | BlockEdit::Mark { block, .. }
        | BlockEdit::Move { block, .. }
        | BlockEdit::Remove { block }
        | BlockEdit::SetKind { block, .. }
        | BlockEdit::SetChecked { block, .. } => *block,
    }
}

fn descendants(ctx: &QueryCtx, page: PageId, block: BlockId) -> Result<Vec<BlockId>, Error> {
    let mut found = Vec::new();
    let mut under = vec![block];
    while let Some(id) = under.pop() {
        for (_, child) in ORDER.scan(ctx, ORDER.prefix_of(&(page, Some(id))))? {
            found.push(child);
            under.push(child);
        }
    }
    Ok(found)
}

pub(crate) fn touched(
    ctx: &QueryCtx,
    page: PageId,
    edits: &[BlockEdit],
) -> Result<Vec<BlockId>, Error> {
    let mut seen = BTreeSet::new();
    let mut touched = Vec::new();
    for edit in edits {
        let mut blocks = vec![named(edit)];
        if let BlockEdit::Remove { block } = edit {
            blocks.extend(descendants(ctx, page, *block)?);
        }
        for block in blocks {
            if seen.insert(block) {
                touched.push(block);
            }
        }
    }
    Ok(touched)
}

pub(crate) fn plan(
    ctx: &QueryCtx,
    page: PageId,
    by: AccountNumber,
    seq: u64,
    edits: &[BlockEdit],
) -> Result<Plan, Error> {
    let mut plan = Plan {
        shapes: Vec::new(),
        closings: Vec::new(),
        next: Next::Nothing,
    };
    let touched = touched(ctx, page, edits)?;
    if touched.is_empty() {
        return Ok(plan);
    }
    let mut held_by_others = BTreeSet::new();
    let mut all_held_by_the_author = true;
    for block in &touched {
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
                touched,
            };
            return Ok(plan);
        }
        plan.close(ctx, page, by)?;
    }
    plan.open(ctx, page, by, seq, &touched)?;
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
    let mut plan = Plan {
        shapes: Vec::new(),
        closings: Vec::new(),
        next: Next::Nothing,
    };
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
