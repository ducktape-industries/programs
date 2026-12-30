//! A conversation's frames: the newest each kept by itself, since a turn can still rewrite them,
//! the ones before them gathered into runs, each one blob of whole frames one after another. What a
//! read answered is held by the frame that names it, so it stays readable as long as the frame does.
use ::program::{BlobId, Error, ExecCtx, HashKind, Order, QueryCtx, Range, corrupt};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use std::collections::BTreeMap;
use store::{KeyCodec, Map, PageRequest, PageResponse};

use crate::payloads::{Payloads, Unread, listed};
use crate::state::{FRAMES, THREADS};
use crate::{Body, Frame, ThreadRow};

const GROUP: u64 = 32;
const RUN: usize = 64 * 1024;
const HOLDS: u64 = 32;

pub(crate) const READS_HELD: &str = "reads held by their frames";

type At = (u64, u64);

#[derive(Clone, Copy, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Run {
    last: u64,
    frames: BlobId,
}

pub(crate) struct Transcript {
    alone: Payloads<At, Frame>,
    runs: Map<At, Run>,
    reads: &'static str,
}

pub(crate) struct Back<'a> {
    transcript: &'a Transcript,
    at: At,
    run: Vec<Frame>,
}

impl Back<'_> {
    pub(crate) fn next(&mut self, ctx: &QueryCtx) -> Result<Option<Frame>, Error> {
        let at = self.at;
        self.at.1 = at.1.saturating_sub(1);
        let alone = self.transcript.alone.get(ctx, &at)?;
        if alone.is_none() && self.run.is_empty() {
            self.run = self.transcript.run_of(ctx, &at)?;
            self.run.retain(|frame| frame.seq <= at.1);
        }
        let gathered = self.run.pop_if(|frame| frame.seq == at.1);
        Ok(alone.or(gathered))
    }
}

impl Transcript {
    pub(crate) const fn new(
        blobs: &'static str,
        inline: &'static str,
        runs: &'static str,
        reads: &'static str,
    ) -> Transcript {
        Transcript {
            alone: Payloads::new(blobs, inline),
            runs: Map::new(runs),
            reads,
        }
    }

    pub(crate) const fn tables(&self) -> [::program::schema::Table; 3] {
        [
            self.alone.blob_ids_table(),
            self.alone.inline_table(),
            self.runs.table(),
        ]
    }

    pub(crate) fn key<H: KeyCodec>(&self, head: &H) -> Vec<u8> {
        self.alone.key(head)
    }

    pub(crate) fn prefix_of<H: KeyCodec>(&self, head: &H) -> Range {
        self.alone.prefix_of(head)
    }

    pub(crate) fn put(&self, ctx: &ExecCtx, at: &At, frame: &Frame) -> Result<(), Error> {
        self.alone.put(ctx, at, frame)?;
        self.hold_read(ctx, at, frame)?;
        Ok(())
    }

    fn hold_read(&self, ctx: &ExecCtx, at: &At, frame: &Frame) -> Result<bool, Error> {
        let Body::Read { blob, .. } = &frame.body else {
            return Ok(false);
        };
        if ctx.blob_stat(*blob).is_none() {
            return Ok(false);
        }
        ctx.blob_hold_on(*blob, self.read_line(at))?;
        Ok(true)
    }

    pub(crate) fn read_line(&self, at: &At) -> Vec<u8> {
        let every = self.alone.key(&());
        let key = self.alone.key(at);
        [self.reads.as_bytes(), &key[every.len()..]].concat()
    }

    pub(crate) fn append(
        &self,
        ctx: &ExecCtx,
        owner: &ThreadRow,
        frame: &Frame,
    ) -> Result<(), Error> {
        self.put(ctx, &(owner.id, frame.seq), frame)?;
        crate::moments::kept(ctx, owner, frame)?;
        crate::private_work::kept(ctx, owner, frame)?;
        if frame.seq.is_multiple_of(GROUP) {
            self.gather(ctx, owner.id, frame.seq)?;
        }
        Ok(())
    }

    pub(crate) fn settle(&self, ctx: &ExecCtx, thread: u64, frames: u64) -> Result<(), Error> {
        while self.gather(ctx, thread, frames)? > 0 {}
        Ok(())
    }

    pub(crate) fn get(&self, ctx: &QueryCtx, at: &At) -> Result<Option<Frame>, Error> {
        if let Some(frame) = self.alone.get(ctx, at)? {
            return Ok(Some(frame));
        }
        let mut frames = self.run_of(ctx, at)?.into_iter();
        Ok(frames.find(|frame| frame.seq == at.1))
    }

    pub(crate) fn after(
        &self,
        ctx: &QueryCtx,
        thread: u64,
        seq: u64,
        limit: u64,
    ) -> Result<Vec<Frame>, Error> {
        let next = Range::new(self.key(&(thread, seq + 1)), self.prefix_of(&thread).end);
        let frames = self.scan(ctx, next.limit(limit))?;
        Ok(frames.into_iter().map(|(_, frame)| frame).collect())
    }

    /// The frames of the run that holds this one, none where no run does.
    fn run_of(&self, ctx: &QueryCtx, at: &At) -> Result<Vec<Frame>, Error> {
        match self.run_from(ctx, self.runs.key(at))? {
            Some((first, run)) if first.0 == at.0 && at.1 <= run.last => {
                self.read(ctx, &first, &run)
            }
            _ => Ok(Vec::new()),
        }
    }

    /// The frames of `thread` from `newest` back, one at a time, each run opened once.
    pub(crate) fn back_from(&self, thread: u64, newest: u64) -> Back<'_> {
        Back {
            transcript: self,
            at: (thread, newest),
            run: Vec::new(),
        }
    }

    fn run_from(&self, ctx: &QueryCtx, key: Vec<u8>) -> Result<Option<(At, Run)>, Error> {
        let up_to = [key.as_slice(), &[0]].concat();
        let back = Range::new(self.runs.prefix(), Some(up_to));
        Ok(self.runs.scan(ctx, back.reverse().limit(1))?.pop())
    }

    fn read(&self, ctx: &QueryCtx, first: &At, run: &Run) -> Result<Vec<Frame>, Error> {
        let key = self.runs.key(first);
        let blob = ctx
            .blob_get(run.frames)
            .ok_or_else(|| corrupt("transcript", &key, "payload blob is missing"))?;
        let mut rest = &blob.body[..];
        let mut frames = Vec::new();
        while !rest.is_empty() {
            let frame = Frame::deserialize(&mut rest);
            frames.push(frame.map_err(|error| corrupt("transcript", &key, error.to_string()))?);
        }
        Ok(frames)
    }

    fn runs_over(&self, ctx: &QueryCtx, range: &Range) -> Result<Vec<(At, Run)>, Error> {
        let every = Range::prefix(self.runs.prefix());
        let among = |bound: &[u8]| {
            let tail = bound.strip_prefix(self.alone.key(&()).as_slice())?;
            Some([self.runs.prefix().as_bytes(), tail].concat())
        };
        let start = among(&range.start).unwrap_or_else(|| every.start.clone());
        let holding = self.run_from(ctx, start.clone())?;
        let after = Range {
            end: range.end.as_deref().and_then(among).or(every.end),
            order: range.order,
            limit: range.limit.map(|limit| limit.saturating_add(1)),
            ..Range::prefix(self.runs.prefix()).after(&start)
        };
        let after = self.runs.scan(ctx, after)?;
        Ok(match range.order {
            Order::Ascending => holding.into_iter().chain(after).collect(),
            Order::Descending => after.into_iter().chain(holding).collect(),
        })
    }

    pub(crate) fn scan(&self, ctx: &QueryCtx, range: Range) -> Result<Vec<(At, Frame)>, Error> {
        let limit = range.limit.unwrap_or(u64::MAX);
        let limit = usize::try_from(limit).unwrap_or(usize::MAX);
        if limit == 0 {
            return Ok(Vec::new());
        }
        let falls = range.order == Order::Descending;
        let alone = self.alone.unread(ctx, range.clone())?;
        let mut rows: BTreeMap<At, Unread<Frame>> = alone.into_iter().collect();
        for (first, run) in self.runs_over(ctx, &range)? {
            let last = (first.0, run.last);
            let is_further = rows.len() >= limit
                && match falls {
                    true => rows
                        .keys()
                        .rev()
                        .nth(limit - 1)
                        .is_some_and(|at| *at > last),
                    false => rows.keys().nth(limit - 1).is_some_and(|at| *at < first),
                };
            if is_further {
                break;
            }
            if self.key(&last) < range.start {
                continue;
            }
            for frame in self.read(ctx, &first, &run)? {
                let at = (first.0, frame.seq);
                if range.admits(&self.key(&at)) {
                    rows.entry(at).or_insert(Unread::Whole(frame));
                }
            }
        }
        let rows = match falls {
            true => rows.into_iter().rev().take(limit).collect(),
            false => rows.into_iter().take(limit).collect(),
        };
        self.alone.read_each(ctx, rows)
    }

    pub(crate) fn range_of<H: KeyCodec>(
        &self,
        ctx: &QueryCtx,
        head: &H,
        page: &PageRequest,
    ) -> Result<PageResponse<(At, Frame)>, Error> {
        let key = |at: &At| self.key(at);
        listed(ctx, self.key(head), page, key, |range| {
            self.scan(ctx, range)
        })
    }

    fn gather(&self, ctx: &ExecCtx, thread: u64, frames: u64) -> Result<u64, Error> {
        let newest = self.runs.prefix_of(&thread).reverse().limit(1);
        let newest = self.runs.scan(ctx, newest)?.pop();
        let from = newest.map_or(0, |(_, run)| run.last + 1);
        let to = frames.saturating_sub(GROUP) + 1;
        if to.saturating_sub(from) < GROUP {
            return Ok(0);
        }
        let next = Range::new(self.key(&(thread, from)), Some(self.key(&(thread, to))));
        let gathered = self.alone.scan(ctx, next.limit(GROUP))?;
        if (gathered.len() as u64) < GROUP {
            return Ok(0);
        }
        let mut runs: Vec<(u64, u64, Vec<u8>)> = Vec::new();
        for ((_, seq), frame) in &gathered {
            let frame = abi::encode(frame);
            match runs.last_mut() {
                Some((_, last, held)) if held.len() + frame.len() <= RUN => {
                    *last = *seq;
                    held.extend(frame);
                }
                _ => runs.push((*seq, *seq, frame)),
            }
        }
        for (first, last, held) in runs {
            let at = (thread, first);
            let line = self.runs.key(&at);
            let frames = ctx.blob_put_on(HashKind::Sha256, "transcript", held, line)?;
            self.runs.put(ctx, &at, &Run { last, frames });
        }
        for (at, _) in &gathered {
            self.alone.remove(ctx, at);
        }
        Ok(GROUP)
    }
}

/// A page of a walk that notes something of older frames, the newest conversation first: `unnoted`
/// answers the next frames of one to note, none once it is noted, and `note` takes them.
pub(crate) fn unnoted_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
    unnoted: impl Fn(&ThreadRow, u64) -> Result<Vec<Frame>, Error>,
    note: impl Fn(&ThreadRow, &[Frame]) -> Result<(), Error>,
) -> Result<Option<Vec<u8>>, Error> {
    let mut noted_from = after.unwrap_or_else(|| THREADS.before_all());
    let threads = THREADS.page(ctx, Some(&noted_from), Order::Descending, limit)?;
    let has_more = threads.len() as u64 == limit;
    let mut left = limit;
    for (id, row) in threads {
        loop {
            let frames = unnoted(&row, left)?;
            if frames.is_empty() {
                break;
            }
            note(&row, &frames)?;
            left -= frames.len() as u64;
            if left == 0 {
                return Ok(Some(noted_from));
            }
        }
        noted_from = THREADS.key(&id);
    }
    Ok(has_more.then_some(noted_from))
}

pub(crate) fn gather_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let batch = THREADS.batch(ctx, after.as_deref(), limit)?;
    let mut done = after.unwrap_or_else(|| THREADS.before_all());
    let mut left = limit;
    for (id, row) in batch.rows {
        loop {
            let gathered = FRAMES.gather(ctx, id, row.frames)?;
            if gathered == 0 {
                break;
            }
            left = left.saturating_sub(gathered);
            if left == 0 {
                return Ok(Some(done));
            }
        }
        done = THREADS.key(&id);
    }
    Ok(batch.next)
}

pub(crate) fn hold_reads_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let after: Option<At> = moves::cursor(after)?;
    let every = FRAMES.prefix_of(&());
    let next = match after {
        Some(at) => every.after(FRAMES.key(&at)),
        None => every,
    };
    let mut frames = FRAMES.scan(ctx, next.limit(limit))?;
    let mut held = 0;
    for (at, frame) in &frames {
        held += u64::from(FRAMES.hold_read(ctx, at, frame)?);
        if held == HOLDS {
            return Ok(Some(abi::encode(at)));
        }
    }
    let is_full = frames.len() as u64 == limit;
    let last = frames.pop().filter(|_| is_full);
    Ok(last.map(|(at, _)| abi::encode(&at)))
}
