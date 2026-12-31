//! The conversation whose record is read, as far as the list draws it: the moments harness tells, in
//! groups (`groups`), the frames of what stands open between them (`frames`), the calls unfolded in it
//! (`results`), the reply `forming` and what stands beside it (`holds`, `context`, `turns`). A draw
//! notes the frames it drew, and what those lack is read once it is done. Where the record is watched
//! as it goes on, a frame is read before it is laid, and takes the place of the words it was written
//! with in the same draw (`Talk::goes_on`).
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use harness_contract::{Asking, BlobId, Body, Frame, Gist, MomentKind, Serving, ServingOf};
use view::Paged;
use view::design::wanted::Wanted;
use view::labels::Labels;
use view::prelude::*;
use view::renamed::Renames;
use view::{ListOffset, ListScrollEvent};

use crate::entries::{Call, CameBack, Entry, Share};
use crate::forming::{Forming, Silent};
use crate::frames::{Frames, Span};
use crate::groups::{Group, Laid, Line, grouped};
use crate::holds::Holds;
use crate::moments::{self, EVERY, REFUSED, SAID, noted, paged_as};
use crate::page::Pick;
use crate::read::{self, Parts, Rooms, Transcript, Unserved};
use crate::results::Results;
use crate::slot::Slot;
use crate::steps::gists;
use crate::told::tell;
use crate::unfolded::{Unfolded, unfolded};
use crate::{Agents, context, holds, log_refused, turns};

const MOMENTS: u64 = 20;
/// As many new rows as a reader follows as they come. More came while nobody watched.
const NEWEST: u64 = 40;

/// What stands of the conversation, and so what of it is read.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Beside {
    pub(crate) pick: Option<Pick>,
    pub(crate) context: bool,
    pub(crate) turns: bool,
    pub(crate) payload: Option<BlobId>,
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
        let forming = harness_contract::ask::ReplyForming { thread };
        let forming = host.query(forming).await?;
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
    pub(crate) frames: Frames,
    pub(crate) moments: Option<Paged<moments::Told<Group>, Talk>>,
    pub(crate) groups: Vec<Group>,
    pub(crate) lines: Vec<Line>,
    /// How many frames the record is laid through: what came after is not drawn yet.
    through: u64,
    /// The groups whose work a reader opened or folded away.
    folds: BTreeMap<u64, bool>,
    /// The frames whose words were read here as they were written.
    written: BTreeSet<u64>,
    open: BTreeSet<(String, u32)>,
    ends: BTreeMap<String, Slot<Unfolded>>,
    /// Why the frames its rows lack were not read.
    pub(crate) unread: Option<Error>,
    pub(crate) results: Results,
    pub(crate) holds: holds::Held,
    pub(crate) context: context::State,
    pub(crate) turns: turns::State,
    /// Whether it would be answered if it were asked on, read while what it uses is shown.
    serving: Slot<Option<Serving>>,
    pub(crate) beside: Beside,
    pub(crate) rooms: Rooms,
    /// What the links it tells of are called.
    pub(crate) labels: Labels,
    chain: String,
    pub(crate) renames: Rc<Renames>,
    noted: Wanted<BTreeSet<u64>>,
    following: Option<Task<()>>,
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

fn is_a_reply(frame: &Frame) -> bool {
    matches!(frame.body, Body::Turn { .. })
}

/// How many of the first rows stand as they were, and how many of the last.
fn alike(held: &[Line], now: &[Line]) -> (usize, usize) {
    let same = |(held, now): &(&Line, &Line)| held == now;
    let above = held.iter().zip(now).take_while(same).count();
    let (held, now) = (&held[above..], &now[above..]);
    let below = held.iter().rev().zip(now.iter().rev());
    (above, below.take_while(same).count())
}

impl Talk {
    pub(crate) fn of(
        id: u64,
        rooms: Rooms,
        chain: String,
        renames: Rc<Renames>,
        cx: &mut Context<Self>,
    ) -> Self {
        let noted = Wanted::default();
        let heeding = cx.heed(&noted, |talk: &mut Self, drawn, cx| {
            talk.frames.drew(drawn);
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
            frames: Frames::default(),
            moments: None,
            groups: Vec::new(),
            lines: Vec::new(),
            through: 0,
            folds: BTreeMap::new(),
            written: BTreeSet::new(),
            open: BTreeSet::new(),
            ends: BTreeMap::new(),
            unread: None,
            results: Results::default(),
            holds: Slot::default(),
            context: context::State::default(),
            turns: turns::State::default(),
            serving: Slot::default(),
            beside: Beside::default(),
            rooms,
            labels: Labels::default(),
            chain,
            renames,
            noted,
            following: None,
            reading_frames: None,
            reading_newest: None,
            is_behind: false,
            _heeding: heeding,
        }
    }

    /// Which program a place names is read anew, and with it who tells and what is one row.
    pub(crate) fn renamed(&mut self, renames: Rc<Renames>, cx: &mut Context<Self>) {
        if self.renames == renames {
            return;
        }
        self.renames = renames;
        self.lay(cx);
        cx.notify();
    }

    /// Another part of the record is read, from its end.
    fn lay_anew(&mut self, cx: &mut Context<Self>) {
        let pick = self.beside.pick;
        self.reading_frames = None;
        self.frames.clear();
        self.reading_newest = None;
        self.is_behind = false;
        self.forming.update(cx, Forming::lets_go);
        self.groups.clear();
        self.lines.clear();
        self.folds.clear();
        self.open.clear();
        self.ends.clear();
        self.through = self.count();
        self.moments = match pick {
            Some(Pick::All) => Some(self.read_moments(EVERY, cx)),
            Some(Pick::Messages) => Some(self.read_moments(SAID, cx)),
            Some(Pick::Failed) => Some(self.read_moments(REFUSED, cx)),
            Some(Pick::Stretch(_)) | None => None,
        };
        let is_a_stretch = matches!(pick, Some(Pick::Stretch(_)));
        self.rows = match is_a_stretch {
            true => ListState::new(0, ListAlignment::Top, px(0.)),
            false => ListState::new(0, ListAlignment::Bottom, px(0.)),
        };
        if !is_a_stretch {
            self.rows.set_follow_mode(FollowMode::Tail);
        }
        self.rows.set_scroll_handler(
            cx.listener(|talk: &mut Self, event: &ListScrollEvent, _, _| talk.scrolled(event)),
        );
        self.lay(cx);
    }

    /// How many frames there are.
    fn count(&self) -> u64 {
        self.shown().map_or(0, |shown| shown.thread.frames)
    }

    fn read_moments(
        &self,
        kinds: &'static [MomentKind],
        cx: &mut Context<Self>,
    ) -> Paged<moments::Told<Group>, Self> {
        let moments = paged_as(
            self.id,
            kinds,
            MOMENTS,
            |moment| Group::of(&moment),
            |talk: &mut Self| talk.moments.as_mut(),
            cx,
        );
        moments.on_moved(Self::lay)
    }

    fn regroup(&mut self) {
        let Some(moments) = &self.moments else {
            return;
        };
        let through = self.frames_laid().unwrap_or(u64::MAX);
        let groups = noted(moments.rows())
            .rev()
            .filter(|group| group.seq() <= through);
        self.groups = grouped(&self.chain, &self.renames, groups.cloned());
    }

    /// Whether what is drawn first is the first there is to draw.
    fn is_from_the_first(&self) -> bool {
        let Some(moments) = self.moments.as_ref() else {
            return false;
        };
        let was_refused = moments.failed().or(moments.refused()).is_some();
        let is_to_come = moments.rows().is_empty() && (was_refused || moments.is_loading());
        !(is_to_come || moments.goes_on())
    }

    fn lines_now(&self) -> Vec<Line> {
        let every = |seq: u64| Line::Did(seq, Share::All);
        let told = || self.groups.iter().map(|group| Line::Told(group.seq()));
        let is_open = |group: &Group| self.is_unfolded(group);
        let tells = |after| match self.beside.pick {
            Some(Pick::All) => self.frames.told_after(after, self.through),
            _ => Vec::new(),
        };
        let laid = |is_from_the_first: bool| Laid {
            groups: &self.groups,
            is_from_the_first,
            through: self.through,
            is_open: &is_open,
            tells: &tells,
        };
        match self.beside.pick {
            _ if self.shown().is_none() => Vec::new(),
            None => Vec::new(),
            Some(Pick::Stretch(stretch)) => (stretch.first()..=stretch.last()).map(every).collect(),
            Some(Pick::Failed) => told().collect(),
            Some(Pick::Messages) => laid(false).lines(),
            Some(Pick::All) => {
                let mut lines = laid(self.is_from_the_first()).lines();
                let has_some = !lines.is_empty() || self.is_asking();
                lines.extend(has_some.then_some(Line::Forming));
                lines
            }
        }
    }

    /// The rows by what is held now, those that stand left where they are.
    fn lay(&mut self, cx: &mut Context<Self>) {
        self.regroup();
        let now = self.lines_now();
        let (above, below) = alike(&self.lines, &now);
        if self.lines != now {
            let (held, laid) = (self.lines.len() - below, now.len() - below);
            self.rows.splice(above..held, laid - above);
            self.lines = now;
        }
        self.name_links(cx);
        cx.notify();
    }

    pub(crate) fn name_links(&mut self, cx: &mut Context<Self>) {
        let entries = self.groups.iter().flat_map(Group::entries);
        let said = entries.flat_map(Entry::links);
        let holds = self.holds.read.iter().flat_map(Holds::links);
        let links: BTreeSet<String> = said.chain(holds).cloned().collect();
        let limit = links.len() as u64;
        let labels: fn(&mut Self) -> &mut Labels = |talk| &mut talk.labels;
        self.labels.show(&self.chain, links, limit, cx, labels);
    }

    /// The row at `at`, which a draw asks for: what it lacks is read once the draw is done.
    pub(crate) fn drawn(&self, at: usize) -> Option<Line> {
        let line = *self.lines.get(at)?;
        if let Some(moments) = self.moments.as_ref().filter(|_| at == 0) {
            let held = moments.rows().len();
            moments.show(held..held + 1);
        }
        if let Some(seq) = self.frame_of(line) {
            self.noted.note(|drawn| drawn.insert(seq));
        }
        Some(line)
    }

    /// A folded notice needs nothing from its frame until opened.
    pub(crate) fn details(&self, seq: u64) -> Option<&crate::spoken::Words> {
        self.noted.note(|drawn| drawn.insert(seq));
        Some(self.frames.get(seq)?.details())
    }

    pub(crate) fn group(&self, seq: u64) -> Option<(usize, &Group)> {
        let at = self.groups.binary_search_by_key(&seq, Group::seq).ok()?;
        Some((at, &self.groups[at]))
    }

    /// How many frames are laid, where each one is told of.
    fn frames_laid(&self) -> Option<u64> {
        let is_every = self.shown().is_some() && self.beside.pick == Some(Pick::All);
        is_every.then_some(self.through)
    }

    /// Whether the words of the frame `seq` were read here as they were written.
    pub(crate) fn saw_written(&self, seq: u64) -> bool {
        self.written.contains(&seq)
    }

    /// The frame a row is drawn from. A group is drawn from what its moments tell.
    fn frame_of(&self, line: Line) -> Option<u64> {
        match line {
            Line::Told(_) => None,
            Line::Did(seq, _) => Some(seq),
            Line::Forming => Some(self.through).filter(|through| *through > 0),
        }
    }

    pub(crate) fn is_asking(&self) -> bool {
        self.shown()
            .is_some_and(|shown| shown.thread.asking != Asking::Idle)
    }

    /// Whether what followed this is still being done.
    pub(crate) fn goes_on_from(&self, group: &Group) -> bool {
        let newest = self.groups.last().map(Group::seq);
        self.is_asking() && newest == Some(group.seq())
    }

    /// Whether what was done after this stands under it, step by step.
    pub(crate) fn is_unfolded(&self, group: &Group) -> bool {
        let by_hand = self.folds.get(&group.seq()).copied();
        by_hand.unwrap_or_else(|| {
            let is_every = self.beside.pick == Some(Pick::All);
            is_every && self.goes_on_from(group)
        })
    }

    pub(crate) fn fold(&mut self, seq: u64, cx: &mut Context<Self>) {
        let Some((_, group)) = self.group(seq) else {
            return;
        };
        let is_open = self.is_unfolded(group);
        self.folds.insert(seq, !is_open);
        self.lay(cx);
    }

    /// Whether the call that ended so was made in the same stretch of work as the frame `seq`, where
    /// it says itself how it ended.
    pub(crate) fn made_near(&self, came: &CameBack, seq: u64) -> bool {
        let Some((made, before)) = self.frames.made(&came.call) else {
            return false;
        };
        let stretch = |seq: u64| self.groups.partition_point(|group| group.seq() <= seq);
        let at = if before { made.saturating_sub(1) } else { made };
        stretch(at) == stretch(seq)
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
            self.lay_anew(cx);
        }
        self.read_beside(cx);
    }

    pub(crate) fn is_open(&self, call: &Call) -> bool {
        self.open.contains(&call.place())
    }

    pub(crate) fn came_back(&self, call: &Call) -> Option<&CameBack> {
        self.frames
            .came_back(&call.part.call)
            .or_else(|| self.ended(call)?.read.as_ref()?.came_back.as_ref())
    }

    pub(crate) fn why<'a>(&'a self, call: &'a Call) -> Option<&'a String> {
        call.why
            .as_ref()
            .or_else(|| self.came_back(call)?.why(call.part.nth))
    }

    pub(crate) fn ended(&self, call: &Call) -> Option<&Slot<Unfolded>> {
        self.ends.get(&call.part.call)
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
        Some(Frame::clone(self.frames.end_of(call)?))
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
        let is_short = |moments: &&mut Paged<moments::Told<Group>, Self>| {
            moments.failed().is_some() || moments.refused().is_some()
        };
        if let Some(moments) = moments.filter(is_short) {
            moments.reread(cx);
        }
        self.read_unread(cx);
        self.read_beside(cx);
    }

    fn read_beside(&mut self, cx: &mut Context<Self>) {
        self.follow_holds(cx);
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
                self.through = self.count();
                self.forming.update(cx, Forming::read);
            }
            (Ok(None), _) => self.transcript = Loadable::Ready(None),
            (Err(refusal), Some(_)) => {
                return log_refused(&cx.host(), "the conversation's changes", &refusal);
            }
            (Err(refusal), None) => self.transcript = Loadable::Failed(refusal),
        }
        if self.frames_laid().is_none() {
            self.through = self.count();
        }
        self.lay(cx);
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
        if self.shown().is_none() || self.unread.is_some() {
            return;
        }
        let frames = self.count();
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
            self.through = frames;
            self.forming.update(cx, Forming::lets_go);
            return self.lay(cx);
        };
        let read = Newest::read(cx.host(), self.id, laid, last);
        self.reading_newest = Some(cx.land(read, Self::newest_landed));
    }

    /// How many frames are laid, where the reader has the last of them before them.
    fn watched(&self) -> Option<u64> {
        let laid = self.frames_laid()?;
        let is_read = laid == 0 || self.frames.get(laid).is_some();
        is_read.then_some(laid)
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
        let is_in_the_words = self.lines.get(top.item_ix) == Some(&Line::Forming);
        let reads_up = is_in_the_words && !self.rows.is_following_tail();
        self.written.extend(written);
        let last = frames.last().map(|last| last.seq);
        if is_watched {
            self.hold(frames, &gists, cx);
        }
        if let Some(last) = last {
            self.through = last;
            self.lay(cx);
        }
        let row = written.filter(|_| reads_up);
        if let Some(row) = row.and_then(|seq| self.row_of(seq)) {
            self.rows.scroll_to(ListOffset {
                item_ix: row,
                ..top
            });
        }
    }

    fn row_of(&self, seq: u64) -> Option<usize> {
        self.lines.iter().position(|line| match line {
            Line::Told(first) => {
                let group = self.group(*first);
                group.is_some_and(|(_, group)| group.holds(seq))
            }
            Line::Did(did, share) => *did == seq && *share == Share::All,
            Line::Forming => false,
        })
    }

    /// A turn cannot change, but what reached somebody can: a post or a reaction may yet be
    /// refused. Keep just that frame's gist current while holding it, even where the frame that
    /// says what came of it lies outside the stretch being read.
    fn hold(&mut self, frames: Vec<Frame>, read: &[Gist], cx: &mut Context<Self>) {
        let thread = self.id;
        self.frames.hold(frames, read, |seq| {
            cx.keep(
                move |_, reading| gists(reading.host(), thread, (seq, seq)),
                move |talk, read, cx| match read {
                    Ok(gists) => {
                        if gists.first().is_some_and(|gist| talk.frames.retell(gist)) {
                            talk.lay(cx);
                        }
                    }
                    Err(refusal) => {
                        talk.frames.forget(seq);
                        talk.unread = Some(refusal);
                        cx.notify();
                    }
                },
            )
        });
    }

    fn read_missing(&mut self, cx: &mut Context<Self>) {
        self.read_frames(cx);
        self.read_results(cx);
    }

    fn read_frames(&mut self, cx: &mut Context<Self>) {
        let is_settled = self.reading_frames.is_some() || self.unread.is_some();
        let missing = self.frames.missing(self.count());
        let Some(span) = missing.filter(|_| !is_settled) else {
            return;
        };
        let read = run(cx.host(), self.id, span);
        self.reading_frames = Some(cx.land(read, move |talk, read, cx| {
            talk.reading_frames = None;
            match read {
                Ok((frames, gists)) => {
                    talk.hold(frames, &gists, cx);
                    if talk.frames.get(span.0).is_some() {
                        talk.read_missing(cx);
                    }
                }
                Err(refusal) => talk.unread = Some(refusal),
            }
            cx.notify();
        }));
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

    fn scrolled(&mut self, event: &ListScrollEvent) {
        let visible = &event.visible_range;
        if visible.is_empty() {
            return;
        }
        let page = visible.len();
        let last = (visible.end + page).min(self.lines.len());
        let near = &self.lines[visible.start.saturating_sub(page).min(last)..last];
        let near = near.iter().filter_map(|line| self.frame_of(*line));
        let near: BTreeSet<u64> = near.collect();
        self.frames.keep(&near);
        let kept = self.blobs();
        self.results.keep(&kept);
    }
}

impl Agents {
    /// Opens the work that followed a group step by step, or folds it away.
    pub(crate) fn fold_work(&mut self, seq: u64, cx: &mut Context<Self>) {
        tell(&self.talk, cx, |talk, cx| talk.fold(seq, cx));
    }

    pub(crate) fn unfold_call(&mut self, call: &Call, cx: &mut Context<Self>) {
        tell(&self.talk, cx, |talk, cx| talk.unfold(call, cx));
    }
}
