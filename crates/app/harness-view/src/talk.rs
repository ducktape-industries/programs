//! The conversation that is open: its transcript as far as the list draws it, what its results say
//! (`results`), the reply `forming`, and what stands beside it (`context`, `turns`). A draw notes the
//! rows it drew; what they lack is read once it is done.
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::rc::Rc;

use harness_contract::{BlobId, Body, Frame};
use view::ListScrollEvent;
use view::design::wanted::Wanted;
use view::prelude::*;

use crate::forming::Forming;
use crate::read::{self, Parts, Rooms, Transcript};
use crate::results::Results;
use crate::{context, log_refused, turns};

/// The first and the last of a run of frames.
type Span = (u64, u64);

/// What stands beside the transcript, and so what more of the conversation is read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Beside {
    pub(crate) context: bool,
    pub(crate) turns: bool,
    pub(crate) payload: Option<BlobId>,
}

pub(crate) struct Talk {
    pub(crate) id: u64,
    pub(crate) transcript: Loadable<Option<Transcript>>,
    pub(crate) rows: ListState,
    pub(crate) forming: Entity<Forming>,
    /// Why the frames its rows lack were not read.
    pub(crate) unread: Option<Error>,
    pub(crate) results: Results,
    pub(crate) context: context::State,
    pub(crate) turns: turns::State,
    pub(crate) beside: Beside,
    rooms: Rooms,
    noted: Wanted<Option<Span>>,
    drawn: Option<Span>,
    following: Option<Task<()>>,
    reading_waits: Option<Task<()>>,
    reading_frames: Option<Task<()>>,
    _heeding: Task<()>,
}

fn shown_mut(slot: &mut Loadable<Option<Transcript>>) -> Option<&mut Transcript> {
    match slot {
        Loadable::Ready(Some(shown)) | Loadable::Reloading(Some(shown), _) => Some(shown),
        _ => None,
    }
}

fn result_of(frame: &Rc<Frame>) -> Option<BlobId> {
    match &frame.body {
        Body::Read { blob, .. } => Some(*blob),
        _ => None,
    }
}

/// A row a frame, and one for the reply forming after them.
fn rows_of(frames: u64) -> usize {
    frames as usize + 1
}

impl Talk {
    pub(crate) fn of(id: u64, rooms: Rooms, cx: &mut Context<Self>) -> Self {
        let noted = Wanted::default();
        let heeding = cx.heed(&noted, |talk: &mut Self, drawn, cx| {
            talk.drawn = drawn;
            talk.read_missing(cx);
        });
        Self {
            id,
            transcript: Loadable::default(),
            rows: Self::list(0, cx),
            forming: cx.new(|_| Forming::of(id)),
            unread: None,
            results: Results::default(),
            context: context::State::default(),
            turns: turns::State::default(),
            beside: Beside::default(),
            rooms,
            noted,
            drawn: None,
            following: None,
            reading_waits: None,
            reading_frames: None,
            _heeding: heeding,
        }
    }

    fn list(frames: u64, cx: &mut Context<Self>) -> ListState {
        let rows = ListState::new(rows_of(frames), ListAlignment::Bottom, px(0.));
        rows.set_follow_mode(FollowMode::Tail);
        rows.set_scroll_handler(
            cx.listener(|talk: &mut Self, event: &ListScrollEvent, _, cx| talk.scrolled(event, cx)),
        );
        rows
    }

    pub(crate) fn shown(&self) -> Option<&Transcript> {
        self.transcript.ready()?.as_ref()
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        let (once, id, rooms) = (cx.host(), self.id, self.rooms.clone());
        let following = cx.keep(
            move |_: &mut Self, reading| {
                read::parts(reading.host(), once.clone(), id, rooms.clone())
            },
            Self::parts_landed,
        );
        self.transcript = Loadable::Loading(following);
        cx.notify();
    }

    pub(crate) fn follow(&mut self, beside: Beside, cx: &mut Context<Self>) {
        if self.beside != beside {
            self.beside = beside;
            self.read_beside(cx);
        }
    }

    /// Asks again for what was refused, and only that.
    pub(crate) fn read_refused(&mut self, cx: &mut Context<Self>) {
        if self.transcript.failed().is_some() {
            return self.read(cx);
        }
        self.context.forget_refused();
        self.turns.forget_refused();
        self.read_unread(cx);
        self.read_beside(cx);
    }

    fn read_beside(&mut self, cx: &mut Context<Self>) {
        self.follow_context(cx);
        self.follow_turns(cx);
        self.read_results(cx);
    }

    fn read_unread(&mut self, cx: &mut Context<Self>) {
        let was_unread = self.unread.take().is_some();
        let had_refused = self.results.forget_refused();
        if was_unread || had_refused {
            cx.notify();
        }
        self.read_missing(cx);
    }

    fn parts_landed(&mut self, parts: Result<Option<Parts>, Error>, cx: &mut Context<Self>) {
        self.transcript = match self.transcript.take() {
            Loadable::Loading(following) => {
                self.following = Some(following);
                Loadable::Idle
            }
            held => held,
        };
        match (parts, shown_mut(&mut self.transcript)) {
            (Ok(Some(parts)), Some(shown)) => {
                shown.moved(parts);
                self.lay_rows();
            }
            (Ok(Some(parts)), None) => {
                self.rows = Self::list(parts.thread.frames, cx);
                self.transcript = Loadable::Ready(Some(Transcript::of(parts)));
                self.forming.update(cx, Forming::read);
            }
            (Ok(None), _) => self.transcript = Loadable::Ready(None),
            (Err(refusal), Some(_)) => {
                return log_refused(&cx.host(), "the conversation's changes", &refusal);
            }
            (Err(refusal), None) => self.transcript = Loadable::Failed(refusal),
        }
        cx.notify();
        self.read_waits(cx);
        self.read_unread(cx);
        self.read_beside(cx);
    }

    fn lay_rows(&self) {
        let Some(count) = self.shown().map(|shown| rows_of(shown.thread.frames)) else {
            return;
        };
        let held = self.rows.item_count();
        match held.cmp(&count) {
            Ordering::Less => self.rows.splice(held - 1..held - 1, count - held),
            Ordering::Greater => self.rows.reset(count),
            Ordering::Equal => {}
        }
    }

    fn read_waits(&mut self, cx: &mut Context<Self>) {
        let Some(thread) = self.shown().map(|shown| shown.thread.clone()) else {
            return;
        };
        let waits = read::waits(cx.host(), thread);
        self.reading_waits = Some(cx.land(waits, |talk, waits, cx| {
            let Some(shown) = shown_mut(&mut talk.transcript) else {
                return;
            };
            match waits {
                Ok(waits) if shown.waits.as_ref() == Some(&waits) => {}
                Ok(waits) => {
                    shown.waits = Some(waits);
                    cx.notify();
                }
                Err(refusal) => {
                    log_refused(&cx.host(), "the conversation's open model calls", &refusal);
                }
            }
        }));
    }

    /// A draw drew this frame's row.
    pub(crate) fn drew(&self, seq: u64) {
        self.noted.note(|drawn| {
            let (first, last) = drawn.unwrap_or((seq, seq));
            let widened = Some((first.min(seq), last.max(seq)));
            std::mem::replace(drawn, widened) != widened
        });
    }

    fn read_missing(&mut self, cx: &mut Context<Self>) {
        self.read_frames(cx);
        self.read_results(cx);
    }

    /// The run of frames the drawn rows lack: those before the ones held, else those after.
    fn missing(&self) -> Option<Span> {
        let (first, last) = self.drawn?;
        let shown = self.shown()?;
        let (from, next) = (shown.from, shown.next());
        if first < from {
            return Some((first, last.min(from - 1)));
        }
        let last = last.min(shown.thread.frames);
        (last >= next).then_some((first.max(next), last))
    }

    fn read_frames(&mut self, cx: &mut Context<Self>) {
        let is_settled = self.reading_frames.is_some() || self.unread.is_some();
        let Some((first, last)) = self.missing().filter(|_| !is_settled) else {
            return;
        };
        let read = read::frames(cx.host(), self.id, first, last + 1 - first);
        self.reading_frames = Some(cx.land(read, |talk, read, cx| {
            talk.reading_frames = None;
            match read {
                Ok(frames) if frames.is_empty() => return,
                Ok(frames) => {
                    if let Some(shown) = shown_mut(&mut talk.transcript) {
                        shown.joined(frames);
                    }
                    talk.read_missing(cx);
                }
                Err(refusal) => talk.unread = Some(refusal),
            }
            cx.notify();
        }));
    }

    /// The results the drawn frames keep as blobs, and the one opened beside them.
    fn read_results(&mut self, cx: &mut Context<Self>) {
        let drawn = self.drawn.map(|(first, last)| first..=last);
        let frames = self.shown().into_iter().flat_map(|shown| &shown.frames);
        let of_the_drawn = frames
            .filter(|frame| drawn.as_ref().is_some_and(|rows| rows.contains(&frame.seq)))
            .filter_map(result_of);
        let blobs: BTreeSet<BlobId> = of_the_drawn.chain(self.beside.payload).collect();
        for blob in blobs {
            self.read_result(blob, cx);
        }
    }

    /// Holds the frames on screen, a page on each side of them, and what their results say.
    fn scrolled(&mut self, event: &ListScrollEvent, cx: &mut Context<Self>) {
        let visible = &event.visible_range;
        if visible.is_empty() {
            return;
        }
        let page = visible.len() as u64;
        let (first_visible, last_visible) = (visible.start as u64 + 1, visible.end as u64);
        let (first_drawn, last_drawn) = self.drawn.unwrap_or((first_visible, last_visible));
        let first = first_visible.saturating_sub(page).max(1).min(first_drawn);
        let last = (last_visible + page).max(last_drawn);
        let Some(shown) = shown_mut(&mut self.transcript) else {
            return;
        };
        let let_go = shown.keep(first..=last);
        let read = shown.frames.iter().filter_map(result_of);
        let kept: BTreeSet<BlobId> = read.chain(self.beside.payload).collect();
        self.results.keep(&kept);
        if let_go {
            cx.notify();
        }
    }
}
