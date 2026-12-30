//! The conversation whose record is read, as far as the list draws it, with the calls unfolded in it
//! (`results`), the reply `forming` and what stands beside it (`context`, `turns`). A draw notes the
//! rows it drew, and what those lack is read once it is done. Where the record is watched as it goes
//! on, a row is read before it is laid, and takes the place of the words it was written with in the
//! same draw (`Talk::goes_on`).
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::open::Open;
use harness_contract::{
    BlobId, Body, Frame, Gist, GistPart, GistTold, MomentKind, Serving, ServingOf,
};
use view::Paged;
use view::design::wanted::Wanted;
use view::prelude::*;
use view::{ListOffset, ListScrollEvent};

use crate::entries::{Call, Entry, of_a_frame, of_a_moment};
use crate::forming::{Forming, Silent};
use crate::moments::{self, REFUSED, SAID, noted, paged};
use crate::page::Pick;
use crate::read::{self, Parts, Rooms, Transcript, Unserved};
use crate::results::Results;
use crate::slot::Slot;
use crate::steps::gists;
use crate::told::tell;
use crate::unfolded::{Unfolded, unfolded};
use crate::words::{frame_meta, moment_meta};
use crate::{Agents, context, log_refused, turns};

const MOMENTS: u64 = 40;
/// As many new rows as a reader follows as they come. More came while nobody watched.
const NEWEST: u64 = 40;

/// The first and the last of a run of frames.
type Span = (u64, u64);

/// What stands of the conversation, and so what of it is read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Beside {
    pub(crate) pick: Option<Pick>,
    pub(crate) context: bool,
    pub(crate) turns: bool,
    pub(crate) payload: Option<BlobId>,
}

/// What one row of the record draws.
#[derive(Clone, PartialEq)]
pub(crate) struct Row {
    pub seq: u64,
    pub time: u64,
    pub starts_a_day: bool,
    pub entries: Rc<Vec<Entry>>,
    pub meta: String,
}

/// What is drawn of a frame that is held, and which calls that says were refused, with the parts of a
/// gather that were.
struct Told {
    entries: Rc<Vec<Entry>>,
    refused: Vec<(String, Vec<u32>)>,
}

impl Told {
    fn of(frame: &Frame, gist: Option<&Gist>) -> Told {
        let told = gist.into_iter().flat_map(|gist| &gist.told);
        let told: Vec<GistTold> = told.filter_map(Open::read).collect();
        let refused = told.iter().filter_map(|told| match told {
            GistTold::Refused { call, parts } => Some((call.clone(), parts.clone())),
            _ => None,
        });
        Told {
            refused: refused.collect(),
            entries: Rc::new(of_a_frame(frame, &told)),
        }
    }
}

/// What came of a conversation after the rows laid, and the first reply it does not tell the end of,
/// none where the frames are not all that came.
struct Newest {
    next_reply: Option<u64>,
    is_all: bool,
    frames: Vec<Frame>,
    gists: Vec<Gist>,
}

impl Newest {
    /// Asked for the reply forming first: whatever ended before the answer is in the frames asked
    /// for after it. `last` is the last reply that was read, over where none forms.
    async fn read(host: Host, thread: u64, laid: u64, last: Option<u64>) -> Result<Self, Error> {
        let forming = working_view::reply_forming(&host, thread).await?;
        let (frames, gists) = run(host, thread, (laid + 1, laid + NEWEST)).await?;
        let is_all = (frames.len() as u64) < NEWEST;
        let next = forming.or(last.map(|last| last + 1));
        Ok(Self {
            next_reply: next.filter(|_| is_all),
            is_all,
            frames,
            gists,
        })
    }
}

pub(crate) struct Talk {
    pub(crate) id: u64,
    pub(crate) transcript: Loadable<Option<Transcript>>,
    pub(crate) rows: ListState,
    pub(crate) forming: Entity<Forming>,
    told: BTreeMap<u64, Told>,
    pub(crate) moments: Option<Paged<moments::Told, Talk>>,
    laid: Vec<Row>,
    /// The frames whose words were read here as they were written.
    written: BTreeSet<u64>,
    open: BTreeSet<(String, u32)>,
    ends: BTreeMap<String, Slot<Unfolded>>,
    /// Why the frames its rows lack were not read.
    pub(crate) unread: Option<Error>,
    pub(crate) results: Results,
    pub(crate) context: context::State,
    pub(crate) turns: turns::State,
    /// Whether it would be answered if it were asked on, read while what it uses is shown.
    serving: Slot<Option<Serving>>,
    pub(crate) beside: Beside,
    rooms: Rooms,
    noted: Wanted<Option<Span>>,
    drawn: Option<Span>,
    following: Option<Task<()>>,
    reading_waits: Option<Task<()>>,
    reading_frames: Option<Task<()>>,
    reading_newest: Option<Task<()>>,
    /// Whether the conversation moved since that was asked.
    is_behind: bool,
    _heeding: Task<()>,
}

fn shown_mut(slot: &mut Loadable<Option<Transcript>>) -> Option<&mut Transcript> {
    match slot {
        Loadable::Ready(Some(shown)) | Loadable::Reloading(Some(shown), _) => Some(shown),
        _ => None,
    }
}

async fn run(
    host: Host,
    thread: u64,
    (first, last): Span,
) -> Result<(Vec<Frame>, Vec<Gist>), Error> {
    let frames = read::frames(host.clone(), thread, first, last + 1 - first);
    futures::try_join!(frames, gists(host, thread, (first, last)))
}

fn turns_the_day(above: Option<u64>, time: u64) -> bool {
    above.is_none_or(|above| design::day(above) != design::day(time))
}

fn is_a_reply(frame: &Frame) -> bool {
    matches!(frame.body, Body::Turn { .. })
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
        let forming = cx.new(|_| Forming::of(id));
        cx.subscribe(&forming, |talk: &mut Self, _, _: &Silent, cx| {
            talk.goes_on(cx)
        })
        .detach();
        Self {
            id,
            transcript: Loadable::default(),
            rows: ListState::new(0, ListAlignment::Bottom, px(0.)),
            forming,
            told: BTreeMap::new(),
            moments: None,
            laid: Vec::new(),
            written: BTreeSet::new(),
            open: BTreeSet::new(),
            ends: BTreeMap::new(),
            unread: None,
            results: Results::default(),
            context: context::State::default(),
            turns: turns::State::default(),
            serving: Slot::default(),
            beside: Beside::default(),
            rooms,
            noted,
            drawn: None,
            following: None,
            reading_waits: None,
            reading_frames: None,
            reading_newest: None,
            is_behind: false,
            _heeding: heeding,
        }
    }

    fn lay(&mut self, cx: &mut Context<Self>) {
        let pick = self.beside.pick;
        self.drawn = None;
        self.reading_newest = None;
        self.is_behind = false;
        self.forming.update(cx, Forming::lets_go);
        self.laid.clear();
        self.open.clear();
        self.ends.clear();
        self.moments = match pick {
            Some(Pick::Messages) => Some(self.read_moments(SAID, cx)),
            Some(Pick::Failed) => Some(self.read_moments(REFUSED, cx)),
            Some(Pick::All | Pick::Stretch(_)) | None => None,
        };
        self.rows = match pick {
            Some(Pick::Stretch(stretch)) => {
                let count = stretch.last() + 1 - stretch.first();
                ListState::new(count as usize, ListAlignment::Top, px(0.))
            }
            Some(Pick::All) => {
                let frames = self.shown().map_or(0, |shown| shown.thread.frames);
                ListState::new(rows_of(frames), ListAlignment::Bottom, px(0.))
            }
            Some(Pick::Messages | Pick::Failed) | None => {
                ListState::new(0, ListAlignment::Bottom, px(0.))
            }
        };
        if !matches!(pick, Some(Pick::Stretch(_))) {
            self.rows.set_follow_mode(FollowMode::Tail);
        }
        self.rows.set_scroll_handler(
            cx.listener(|talk: &mut Self, event: &ListScrollEvent, _, cx| talk.scrolled(event, cx)),
        );
        cx.notify();
    }

    fn read_moments(
        &self,
        kinds: &'static [MomentKind],
        cx: &mut Context<Self>,
    ) -> Paged<moments::Told, Self> {
        let moments = paged(
            self.id,
            kinds,
            MOMENTS,
            |talk: &mut Self| talk.moments.as_mut(),
            cx,
        );
        moments.on_moved(Self::lay_moments)
    }

    fn lay_moments(&mut self, cx: &mut Context<Self>) {
        let Some(moments) = &self.moments else {
            return;
        };
        let mut above = None;
        let laid = noted(moments.rows()).rev().map(|moment| Row {
            seq: moment.seq,
            time: moment.time,
            starts_a_day: turns_the_day(above.replace(moment.time), moment.time),
            entries: Rc::new(of_a_moment(moment)),
            meta: moment_meta(moment),
        });
        let laid: Vec<Row> = laid.collect();
        let seqs = |rows: &[Row]| rows.iter().map(|row| row.seq).collect::<Vec<u64>>();
        let (held, now) = (seqs(&self.laid), seqs(&laid));
        let first = held.first();
        let earlier = first.and_then(|first| now.iter().position(|seq| seq == first));
        match earlier.filter(|earlier| now[*earlier..].starts_with(&held)) {
            Some(earlier) => {
                let end = earlier + held.len();
                self.rows.splice(0..0, earlier);
                self.rows.splice(end..end, now.len() - end);
            }
            None => self.rows.reset(now.len()),
        }
        self.laid = laid;
        cx.notify();
    }

    pub(crate) fn row(&self, at: usize) -> Option<Row> {
        let Some(seq) = self.frame_of(at) else {
            let moments = self.moments.as_ref()?;
            if at == 0 {
                let held = moments.rows().len();
                moments.show(held..held + 1);
            }
            return self.laid.get(at).cloned();
        };
        self.drew(seq);
        let shown = self.shown()?;
        let frame = shown.frame(seq)?;
        let above = shown.frame(seq - 1).map(|above| above.time);
        let is_unread = above.is_none() && seq > 1;
        Some(Row {
            seq,
            time: frame.time,
            starts_a_day: at == 0 || !is_unread && turns_the_day(above, frame.time),
            entries: self.told.get(&seq)?.entries.clone(),
            meta: frame_meta(frame),
        })
    }

    pub(crate) fn is_forming(&self, at: usize) -> bool {
        self.frames_laid().is_some_and(|laid| at as u64 >= laid)
    }

    /// How many frames have a row, where each one has.
    fn frames_laid(&self) -> Option<u64> {
        let is_every = self.shown().is_some() && self.beside.pick == Some(Pick::All);
        let rows = is_every.then(|| self.rows.item_count() as u64)?;
        rows.checked_sub(1)
    }

    /// Whether the words of the frame `seq` were read here as they were written.
    pub(crate) fn saw_written(&self, seq: u64) -> bool {
        self.written.contains(&seq)
    }

    fn frame_of(&self, row: usize) -> Option<u64> {
        match self.beside.pick? {
            Pick::All => Some(row as u64 + 1),
            Pick::Stretch(stretch) => Some(stretch.first() + row as u64),
            Pick::Messages | Pick::Failed => None,
        }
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
        if self.beside == beside {
            return;
        }
        let is_laid_anew = self.beside.pick != beside.pick;
        self.beside = beside;
        if is_laid_anew {
            self.lay(cx);
        }
        self.read_beside(cx);
    }

    pub(crate) fn is_open(&self, call: &Call) -> bool {
        self.open.contains(&call.place())
    }

    pub(crate) fn ended(&self, call: &Call) -> Option<&Slot<Unfolded>> {
        self.ends.get(&call.part.call)
    }

    pub(crate) fn is_refused(&self, part: &GistPart) -> bool {
        let mut refused = self.told.values().flat_map(|told| &told.refused);
        refused.any(|(call, parts)| {
            let is_all = parts.is_empty();
            *call == part.call && (is_all || parts.contains(&part.nth))
        })
    }

    pub(crate) fn unfold(&mut self, call: &Call, cx: &mut Context<Self>) {
        let place = call.place();
        if !self.open.remove(&place) {
            self.open.insert(place);
        }
        self.read_ends(cx);
        cx.notify();
    }

    fn read_ends(&mut self, cx: &mut Context<Self>) {
        let open = &self.open;
        self.ends
            .retain(|call, _| open.iter().any(|(held, _)| held == call));
        for (call, _) in open {
            let end = self.ends.entry(call.clone()).or_default();
            if end.is_settled() {
                continue;
            }
            let (thread, asked, held) = (self.id, call.clone(), call.clone());
            end.follows = Some(cx.keep(
                move |_: &mut Self, reading| unfolded(reading.host(), thread, asked.clone()),
                move |talk, read, cx| talk.ended_anew(&held, read, cx),
            ));
        }
    }

    fn held_end(&self, call: &str) -> Option<Frame> {
        let shown = self.shown()?;
        let mut held = (shown.from..shown.next()).filter_map(|seq| shown.frame(seq));
        let said = held.find(|frame| frame.body.ends() == Some(call))?;
        Some(Frame::clone(said))
    }

    fn ended_anew(&mut self, call: &str, read: Result<Unfolded, Error>, cx: &mut Context<Self>) {
        let read = read.map(|read| read.or_as_held(|| self.held_end(call)));
        if self.ends.get_mut(call).is_some_and(|end| end.land(read)) {
            self.read_results(cx);
            cx.notify();
        }
    }

    /// Asks again for what was refused, and only that.
    pub(crate) fn read_refused(&mut self, cx: &mut Context<Self>) {
        if self.transcript.failed().is_some() {
            return self.read(cx);
        }
        self.context.forget_refused();
        self.turns.forget_refused();
        self.ends.retain(|_, end| end.refused.is_none());
        self.read_ends(cx);
        let moments = self.moments.as_mut();
        let is_short = |moments: &&mut Paged<moments::Told, Self>| {
            moments.failed().is_some() || moments.refused().is_some()
        };
        if let Some(moments) = moments.filter(is_short) {
            moments.reread(cx);
        }
        self.read_unread(cx);
        self.read_beside(cx);
    }

    fn read_beside(&mut self, cx: &mut Context<Self>) {
        self.follow_context(cx);
        self.follow_turns(cx);
        self.follow_serving(cx);
        self.read_results(cx);
    }

    fn follow_serving(&mut self, cx: &mut Context<Self>) {
        if !self.beside.turns {
            return self.serving.rest();
        }
        if self.serving.stands() {
            return;
        }
        let of = ServingOf::Conversation(self.id);
        self.serving.follows = Some(cx.keep(
            move |_: &mut Self, reading| read::serving(reading.host(), of),
            |talk, read, cx| {
                if talk.serving.land(read) {
                    cx.notify();
                }
            },
        ));
    }

    /// Why nobody would answer it if it were asked on.
    pub(crate) fn unserved(&self) -> Option<Unserved> {
        let setup = self.shown()?.setup.as_ref()?;
        Unserved::by(self.serving.read.as_ref()?.as_ref()?, setup.standing)
    }

    fn read_unread(&mut self, cx: &mut Context<Self>) {
        let was_unread = self.unread.take().is_some();
        let had_refused = self.results.forget_refused();
        if was_unread || had_refused {
            cx.notify();
        }
        self.read_missing(cx);
        self.goes_on(cx);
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
            (Ok(Some(parts)), Some(shown)) => shown.moved(parts),
            (Ok(Some(parts)), None) => {
                self.transcript = Loadable::Ready(Some(Transcript::of(parts)));
                self.forming.update(cx, Forming::read);
                if self.beside.pick == Some(Pick::All) {
                    self.lay(cx);
                }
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

    /// The conversation moved, and the record may have more than its rows show: a frame with no row
    /// yet, or the end of a reply the chain tells no more of. It is asked once each time.
    fn goes_on(&mut self, cx: &mut Context<Self>) {
        if self.reading_newest.is_some() {
            self.is_behind = true;
            return;
        }
        let Some(shown) = self.shown().filter(|_| self.unread.is_none()) else {
            return;
        };
        let frames = shown.thread.frames;
        let more = self
            .frames_laid()
            .map_or(0, |laid| frames.saturating_sub(laid));
        let forming = self
            .forming
            .read(|forming| (forming.awaits_the_record(), forming.last()));
        let (awaits, last) = forming;
        if more == 0 && !awaits {
            return;
        }
        let Some(laid) = self.watched().filter(|_| more <= NEWEST) else {
            self.lay_rows(frames);
            self.forming.update(cx, Forming::lets_go);
            return cx.notify();
        };
        let read = Newest::read(cx.host(), self.id, laid, last);
        self.reading_newest = Some(cx.land(read, Self::newest_landed));
    }

    /// How many frames have a row, where the reader has the last of them before them.
    fn watched(&self) -> Option<u64> {
        let next = self.shown()?.next();
        self.frames_laid().filter(|laid| next > *laid)
    }

    fn newest_landed(&mut self, read: Result<Newest, Error>, cx: &mut Context<Self>) {
        self.reading_newest = None;
        let is_behind = std::mem::take(&mut self.is_behind);
        let is_all = read.as_ref().is_ok_and(|newest| newest.is_all);
        match read {
            Ok(newest) => self.lay_newest(newest, cx),
            Err(refusal) => self.unread = Some(refusal),
        }
        cx.notify();
        if is_behind || !is_all {
            self.goes_on(cx);
        }
    }

    /// The new rows, with the words they were written with gone in the same draw. Whoever reads up in
    /// those words goes on reading them where they are now.
    fn lay_newest(&mut self, newest: Newest, cx: &mut Context<Self>) {
        let is_watched = self.watched().is_some();
        let Newest {
            next_reply,
            frames,
            gists,
            ..
        } = newest;
        let had_words = next_reply.is_some_and(|next| {
            let forming = &self.forming;
            forming.update(cx, |forming, cx| forming.recorded_before(next, cx))
        });
        let mut replies = frames.iter().filter(|frame| is_a_reply(frame));
        let written = replies.next().map(|frame| frame.seq);
        let written = written.filter(|_| had_words && is_watched);
        let top = self.rows.logical_scroll_top();
        let is_in_the_words = self.frames_laid() == Some(top.item_ix as u64);
        let reads_up = is_in_the_words && !self.rows.is_following_tail();
        if let Some(last) = frames.last() {
            self.lay_rows(last.seq);
        }
        if let Some(row) = written.filter(|_| reads_up) {
            self.rows.scroll_to(ListOffset {
                item_ix: row as usize - 1,
                ..top
            });
        }
        self.written.extend(written);
        if is_watched {
            self.holds(frames, gists);
        }
    }

    fn lay_rows(&self, frames: u64) {
        if let Some(laid) = self.frames_laid() {
            let more = frames.saturating_sub(laid) as usize;
            self.rows.splice(laid as usize..laid as usize, more);
        }
    }

    fn holds(&mut self, frames: Vec<Frame>, gists: Vec<Gist>) {
        let told = frames.iter().map(|frame| {
            let gist = gists.iter().find(|gist| gist.seq == frame.seq);
            (frame.seq, Told::of(frame, gist))
        });
        self.told.extend(told);
        if let Some(shown) = shown_mut(&mut self.transcript) {
            shown.joined(frames);
        }
        self.keep_told();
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

    fn drew(&self, seq: u64) {
        let before = seq.saturating_sub(1).max(1);
        self.noted.note(|drawn| {
            let (first, last) = drawn.unwrap_or((before, seq));
            let widened = Some((first.min(before), last.max(seq)));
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
        (last >= next).then_some((first.max(next), last))
    }

    fn read_frames(&mut self, cx: &mut Context<Self>) {
        let is_settled = self.reading_frames.is_some() || self.unread.is_some();
        let Some(span) = self.missing().filter(|_| !is_settled) else {
            return;
        };
        let read = run(cx.host(), self.id, span);
        self.reading_frames = Some(cx.land(read, |talk, read, cx| {
            talk.reading_frames = None;
            match read {
                Ok((frames, _)) if frames.is_empty() => return,
                Ok((frames, gists)) => {
                    talk.holds(frames, gists);
                    talk.read_missing(cx);
                }
                Err(refusal) => talk.unread = Some(refusal),
            }
            cx.notify();
        }));
    }

    fn keep_told(&mut self) {
        let Some(held) = self.shown().map(|shown| shown.from..shown.next()) else {
            return;
        };
        self.told.retain(|seq, _| held.contains(seq));
    }

    fn blobs(&self) -> BTreeSet<BlobId> {
        let ends = self.ends.values().filter_map(|end| end.read.as_ref());
        let results = ends.filter_map(Unfolded::result);
        results.chain(self.beside.payload).collect()
    }

    fn read_results(&mut self, cx: &mut Context<Self>) {
        for blob in self.blobs() {
            self.read_result(blob, cx);
        }
    }

    fn scrolled(&mut self, event: &ListScrollEvent, cx: &mut Context<Self>) {
        let visible = &event.visible_range;
        if visible.is_empty() {
            return;
        }
        let page = visible.len() as u64;
        let (first, last) = (self.frame_of(visible.start), self.frame_of(visible.end - 1));
        let (Some(first_visible), Some(last_visible)) = (first, last) else {
            return;
        };
        let (first_drawn, last_drawn) = self.drawn.unwrap_or((first_visible, last_visible));
        let first = first_visible.saturating_sub(page).max(1).min(first_drawn);
        let last = (last_visible + page).max(last_drawn);
        let Some(shown) = shown_mut(&mut self.transcript) else {
            return;
        };
        if shown.keep(first..=last) {
            self.keep_told();
            cx.notify();
        }
        let kept = self.blobs();
        self.results.keep(&kept);
    }
}

impl Agents {
    pub(crate) fn unfold_call(&mut self, call: &Call, cx: &mut Context<Self>) {
        tell(&self.talk, cx, |talk, cx| talk.unfold(call, cx));
    }
}
