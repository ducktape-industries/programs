//! A conversation's frames: the newest each kept by itself, since a turn can still rewrite them,
//! the ones before them gathered into runs, each one blob of whole frames one after another. One may be
//! of any length, so they are read one at a time (`walk`) or a page bounded in bytes (`Walk::page`), and
//! a walk that notes something of each leaves the text of a long answer unread (`Walk::noting`).
use ::program::{BlobId, Error, ExecCtx, HashKind, Order, QueryCtx, Range, corrupt};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use std::iter::Peekable;
use std::vec::IntoIter;
use store::{KeyCodec, Map, PageRequest, PageResponse};

use crate::payloads::{Payloads, Unread};
use crate::state::{FRAMES, THREADS};
use crate::{Body, Frame, ThreadRow};

const GROUP: u64 = 32;
const RUN: usize = 64 * 1024;
const PAGE: usize = 8 * 1024 * 1024;
const HOLDS: u64 = 32;
const BEFORE_THE_TEXT: u64 = 4096;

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

/// The frames of a range in its order, with one run or one longer frame open at a time.
pub(crate) struct Walk<'a> {
    transcript: &'a Transcript,
    ctx: &'a QueryCtx,
    range: Range,
    left: u64,
    leaves_long_texts: bool,
    alone: Peekable<IntoIter<(At, Unread<Frame>)>>,
    runs: Peekable<IntoIter<(At, Run)>>,
    open: Peekable<IntoIter<(At, Frame)>>,
}

/// What a frame that keeps a tool's answer begins with: its seq, height and time, the kind of its body,
/// the call and the tool. Its text comes next, and then the byte that says whether it failed.
type AnswerBegins = ([u64; 3], u8, String, String);

/// The frame in a blob longer than a page, without its text and read from the blob's two ends, where it
/// is one answer. None for any other blob, which is to be read whole.
fn without_its_long_text(ctx: &QueryCtx, blob: BlobId) -> Option<Frame> {
    let len = ctx.blob_stat(blob)?.len;
    if len <= PAGE as u64 {
        return None;
    }
    let begins = ctx.blob_read(blob, 0, BEFORE_THE_TEXT)?;
    let failed = ctx.blob_read(blob, len - 1, 1)?;
    let mut rest = &begins[..];
    AnswerBegins::deserialize(&mut rest).ok()?;
    let before = &begins[..begins.len() - rest.len()];
    let text = u32::deserialize(&mut rest).ok()?;
    let no_text = abi::encode(&String::new());
    let around = before.len() + no_text.len() + failed.len();
    if around as u64 + u64::from(text) != len {
        return None;
    }
    let frame: Frame = abi::decode(&[before, &no_text, &failed].concat()).ok()?;
    let is_an_answer = matches!(frame.body, Body::Result { .. } | Body::Arrived { .. });
    is_an_answer.then_some(frame)
}

/// The frames of a range up to its limit, or fewer where they fill a page before.
pub(crate) struct Page {
    pub(crate) frames: Vec<(At, Frame)>,
    pub(crate) goes_on: bool,
}

impl Walk<'_> {
    /// For a walk that notes something of every old frame: an answer longer than a page comes with its
    /// text empty. Opened, one kept before its network gave runs a limit would hold more than a run may,
    /// and the walk would stand there for good. What a walk notes of a text, the links in it and how
    /// each of the calls gathered in it ended, is not noted of these.
    pub(crate) fn noting(self) -> Self {
        Walk {
            leaves_long_texts: true,
            ..self
        }
    }

    pub(crate) fn page(mut self) -> Result<Page, Error> {
        Ok(Page {
            frames: a_page_of(&mut self)?,
            goes_on: self.goes_on(),
        })
    }

    pub(crate) fn frames(self) -> impl Iterator<Item = Result<Frame, Error>> {
        self.map(|read| read.map(|(_, frame)| frame))
    }

    fn goes_on(&mut self) -> bool {
        let has_rows = self.alone.peek().is_some() || self.runs.peek().is_some();
        let has_frames = has_rows || self.open.peek().is_some();
        has_frames && self.left > 0
    }

    fn left_unread(&self, blob: BlobId) -> Option<Frame> {
        let leaves = self.leaves_long_texts;
        leaves
            .then(|| without_its_long_text(self.ctx, blob))
            .flatten()
    }

    fn open_the_next_run(&mut self) -> Result<bool, Error> {
        let order = self.range.order;
        let alone = self.alone.peek().map(|(at, _)| *at);
        let comes_next = |(first, run): &(At, Run)| {
            let begins = match order {
                Order::Ascending => *first,
                Order::Descending => (first.0, run.last),
            };
            alone.is_none_or(|at| !comes_before(order, &at, &begins))
        };
        let Some((first, run)) = self.runs.next_if(comes_next) else {
            return Ok(false);
        };
        let frames = match self.left_unread(run.frames) {
            Some(frame) => vec![frame],
            None => self.transcript.read(self.ctx, &first, &run)?,
        };
        let mut frames: Vec<(At, Frame)> = frames
            .into_iter()
            .map(|frame| ((first.0, frame.seq), frame))
            .filter(|(at, _)| self.range.admits(&self.transcript.key(at)))
            .collect();
        if order == Order::Descending {
            frames.reverse();
        }
        self.open = frames.into_iter().peekable();
        Ok(true)
    }

    fn read_next(&mut self) -> Result<Option<(At, Frame)>, Error> {
        while self.open.peek().is_none() {
            if !self.open_the_next_run()? {
                break;
            }
        }
        let order = self.range.order;
        let alone = self.alone.peek().map(|(at, _)| *at);
        let comes_next =
            |(at, _): &(At, Frame)| alone.is_none_or(|one| comes_before(order, at, &one));
        if let Some(gathered) = self.open.next_if(comes_next) {
            return Ok(Some(gathered));
        }
        self.open.next_if(|(at, _)| Some(*at) == alone);
        let Some((at, payload)) = self.alone.next() else {
            return Ok(None);
        };
        let unread = match &payload {
            Unread::Blob(id) => self.left_unread(*id),
            Unread::Whole(_) => None,
        };
        let frame = match unread {
            Some(frame) => frame,
            None => self.transcript.alone.whole(self.ctx, &at, payload)?,
        };
        Ok(Some((at, frame)))
    }
}

impl Iterator for Walk<'_> {
    type Item = Result<(At, Frame), Error>;

    fn next(&mut self) -> Option<Self::Item> {
        self.left = self.left.checked_sub(1)?;
        self.read_next().transpose()
    }
}

fn comes_before(order: Order, one: &At, other: &At) -> bool {
    match order {
        Order::Ascending => one < other,
        Order::Descending => one > other,
    }
}

pub(crate) fn a_page_of(
    frames: &mut impl Iterator<Item = Result<(At, Frame), Error>>,
) -> Result<Vec<(At, Frame)>, Error> {
    let mut page = Vec::new();
    let mut bytes = 0;
    while bytes < PAGE {
        let Some(read) = frames.next().transpose()? else {
            break;
        };
        bytes += borsh::object_length(&read.1).unwrap_or(PAGE);
        page.push(read);
    }
    Ok(page)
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

    /// The next frames of a conversation for a walk that notes something of each (`Walk::noting`).
    pub(crate) fn after(
        &self,
        ctx: &QueryCtx,
        thread: u64,
        seq: u64,
        limit: u64,
    ) -> Result<Vec<Frame>, Error> {
        let next = Range::new(self.key(&(thread, seq + 1)), self.prefix_of(&thread).end);
        let page = self.walk(ctx, next.limit(limit))?.noting().page()?;
        Ok(page.frames.into_iter().map(|(_, frame)| frame).collect())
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

    pub(crate) fn walk<'a>(&'a self, ctx: &'a QueryCtx, range: Range) -> Result<Walk<'a>, Error> {
        let alone = self.alone.unread(ctx, range.clone())?;
        let mut runs = self.runs_over(ctx, &range)?;
        runs.retain(|(first, run)| self.key(&(first.0, run.last)) >= range.start);
        Ok(Walk {
            transcript: self,
            ctx,
            left: range.limit.unwrap_or(u64::MAX),
            range,
            leaves_long_texts: false,
            alone: alone.into_iter().peekable(),
            runs: runs.into_iter().peekable(),
            open: Vec::new().into_iter().peekable(),
        })
    }

    pub(crate) fn range_of<H: KeyCodec>(
        &self,
        ctx: &QueryCtx,
        head: &H,
        page: &PageRequest,
    ) -> Result<PageResponse<(At, Frame)>, Error> {
        self.range_from(ctx, head, head, page)
    }

    pub(crate) fn range_from<H: KeyCodec>(
        &self,
        ctx: &QueryCtx,
        head: &H,
        from: &impl KeyCodec,
        page: &PageRequest,
    ) -> Result<PageResponse<(At, Frame)>, Error> {
        let head = self.key(head);
        let listing = page.listing(ctx, head.clone())?;
        let mut ahead = listing.scan_ahead(&head);
        ahead.start = ahead.start.max(self.key(from));
        let Page { frames, goes_on } = self.walk(ctx, ahead)?.page()?;
        let last = frames.last().filter(|_| goes_on);
        Ok(match last.map(|(at, _)| self.key(at)) {
            Some(last) => listing.page(frames, Some(last)),
            None => listing.reply(frames.into_iter().map(|row| (self.key(&row.0), row))),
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
        let gathered = self.alone.unread(ctx, next.limit(GROUP))?;
        if (gathered.len() as u64) < GROUP {
            return Ok(0);
        }
        let mut run: Option<(u64, u64, Vec<u8>)> = None;
        for (at, payload) in &gathered {
            if let Some(frames) = payload.blob_longer_than(ctx, RUN as u64) {
                self.keep_run(ctx, thread, run.take())?;
                ctx.blob_hold_on(frames, self.runs.key(at))?;
                self.runs.put(ctx, at, &Run { last: at.1, frames });
                continue;
            }
            let frame = self.alone.encoded(ctx, at, payload)?;
            let is_full = |(_, _, held): &mut (u64, u64, Vec<u8>)| held.len() + frame.len() > RUN;
            self.keep_run(ctx, thread, run.take_if(is_full))?;
            let (_, last, held) = run.get_or_insert_with(|| (at.1, at.1, Vec::new()));
            *last = at.1;
            held.extend(frame);
        }
        self.keep_run(ctx, thread, run)?;
        for (at, _) in &gathered {
            self.alone.remove(ctx, at);
        }
        Ok(GROUP)
    }

    fn keep_run(
        &self,
        ctx: &ExecCtx,
        thread: u64,
        run: Option<(u64, u64, Vec<u8>)>,
    ) -> Result<(), Error> {
        let Some((first, last, held)) = run else {
            return Ok(());
        };
        let at = (thread, first);
        let line = self.runs.key(&at);
        let frames = ctx.blob_put_on(HashKind::Sha256, "transcript", held, line)?;
        self.runs.put(ctx, &at, &Run { last, frames });
        Ok(())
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
    let page = FRAMES.walk(ctx, next.limit(limit))?.noting().page()?;
    let mut held = 0;
    for (at, frame) in &page.frames {
        held += u64::from(FRAMES.hold_read(ctx, at, frame)?);
        if held == HOLDS {
            return Ok(Some(abi::encode(at)));
        }
    }
    let goes_on = page.goes_on || page.frames.len() as u64 == limit;
    let last = page.frames.last().filter(|_| goes_on);
    Ok(last.map(|(at, _)| abi::encode(at)))
}
