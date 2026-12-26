use crate::kept_rows::{KeptRows, RowsMoved, SentRows, Stood};
use crate::scopes::{Path, ScopeId};
use crate::{AnyElement, App, Element, IntoElement, Lowering, Window, slots, wire};
use gpui::{ElementId, Pixels, Size, StyleRefinement, Styled, px};
use std::any::Any;
use std::sync::atomic::{AtomicU64, Ordering};
use std::{cell::RefCell, ops::Range, rc::Rc};

use gpui::{FollowMode, ListAlignment, ListOffset, ListScrollEvent, ListSizingBehavior};
type ScrollHandler = dyn FnMut(&ListScrollEvent, &mut Window, &mut App) + 'static;
type ItemRenderer = Box<dyn FnMut(usize, &mut Window, &mut App) -> AnyElement>;

#[derive(Clone)]
pub struct ListState(Rc<State>);
struct State {
    inner: RefCell<Inner>,
    scroll_handler: RefCell<Option<Box<ScrollHandler>>>,
}
struct Inner {
    item_count: usize,
    alignment: ListAlignment,
    overdraw: Pixels,
    requested: Range<usize>,
    anchor: Option<ListOffset>,
    asked_to_show: Option<wire::ListCommand>,
    tail_mode: bool,
    following_tail: bool,
    revision: u64,
    commands: Vec<wire::ListCommand>,
    every_row: bool,
    drawn: Option<Drawn>,
    seen: Option<Range<usize>>,
    kept: KeptRows,
}

/// Where a list is drawn and by which scope, and whether the host said since how it stands there.
struct Drawn {
    path: Path,
    by: ScopeId,
    is_answered: bool,
}

/// The lists in the last tree: the host drops the state of one that leaves it. And of the frame
/// being drawn, the lists a scope drew that another had drawn, and what it says of those whose rows
/// stand.
#[derive(Default)]
pub(crate) struct Lists {
    drawn: RefCell<Vec<ListState>>,
    taken_over: RefCell<Vec<TakenOver>>,
    sent: RefCell<Vec<SentRows>>,
}

struct TakenOver {
    by: ScopeId,
    at: Path,
    now_at: Path,
}

fn is_drawn_twice(first: &Path, second: &Path) -> ! {
    panic!(
        "one ListState drawn by two lists: {first:?} and {second:?}; each list takes a state \
         of its own"
    )
}

impl Lists {
    /// The scope `by` draws `state` at `path`: what the host is told of it there.
    pub(crate) fn draws(
        &self,
        state: &ListState,
        path: &Path,
        by: ScopeId,
    ) -> Vec<wire::ListCommand> {
        if let Some(drawn) = &state.0.inner.borrow().drawn {
            if (drawn.by == by) & (by != 0) {
                is_drawn_twice(&drawn.path, path);
            }
            self.taken_over.borrow_mut().push(TakenOver {
                by: drawn.by,
                at: drawn.path.clone(),
                now_at: path.clone(),
            });
        }
        let mut drawn = self.drawn.borrow_mut();
        if !drawn.iter().any(|held| held.is(state)) {
            drawn.push(state.clone());
        }
        state.commands_drawing_it_at(path, by)
    }

    /// The scope `by` is in the tree no more, and with it those of `lists` nothing else drew since.
    pub(crate) fn let_go(&self, lists: &[ListState], by: ScopeId, slots: &slots::Context) {
        for state in lists {
            let is_its_own = |drawn: &Drawn| drawn.by == by;
            if state
                .0
                .inner
                .borrow()
                .drawn
                .as_ref()
                .is_some_and(is_its_own)
            {
                self.drawn.borrow_mut().retain(|held| !held.is(state));
                state.is_dropped_by_the_host(slots);
            }
        }
    }

    /// Every list of the frame has a state of its own, `stands` telling the scopes in its tree.
    pub(crate) fn are_each_drawn_once(&self, stands: impl Fn(ScopeId) -> bool) {
        for TakenOver { by, at, now_at } in self.taken_over.take() {
            if stands(by) {
                is_drawn_twice(&at, &now_at);
            }
        }
    }

    pub(crate) fn frame_lost(&self) {
        for state in self.drawn.borrow().iter() {
            state.0.inner.borrow_mut().drawn = None;
            state.rows_are_unsent();
        }
    }

    pub(crate) fn are_unsent(&self) {
        (self.drawn.borrow().iter()).for_each(ListState::rows_are_unsent);
    }

    pub(crate) fn all_are_due(&self) {
        for state in self.drawn.borrow().iter() {
            state.0.inner.borrow_mut().kept.all_are_due();
        }
    }

    pub(crate) fn stand_at(&self, size: Size<Pixels>) -> bool {
        let drawn = self.drawn.borrow();
        (drawn.iter()).all(|state| state.0.inner.borrow().kept.stand_at(size))
    }

    /// The scopes that draw a list some of whose rows are due at `size`.
    pub(crate) fn resized(&self, size: Size<Pixels>) -> Vec<ScopeId> {
        let lists = self.drawn.borrow();
        let due = lists.iter().filter_map(|state| {
            let mut inner = state.0.inner.borrow_mut();
            let is_due = inner.kept.resized(size);
            inner
                .drawn
                .as_ref()
                .filter(|_| is_due)
                .map(|drawn| drawn.by)
        });
        due.collect()
    }

    pub(crate) fn take_sent(&self) -> Vec<SentRows> {
        self.sent.take()
    }
}

impl std::fmt::Debug for ListState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ListState")
    }
}
impl Default for ListState {
    fn default() -> Self {
        Self::new(0, ListAlignment::Top, px(0.))
    }
}

impl ListState {
    pub fn new(item_count: usize, alignment: ListAlignment, overdraw: Pixels) -> Self {
        let state = Self(Rc::new(State {
            inner: RefCell::new(Inner {
                item_count,
                alignment,
                overdraw,
                requested: initial_range(item_count, alignment),
                anchor: None,
                asked_to_show: None,
                tail_mode: false,
                following_tail: false,
                revision: 0,
                commands: Vec::new(),
                every_row: false,
                drawn: None,
                seen: None,
                kept: KeptRows::default(),
            }),
            scroll_handler: RefCell::new(None),
        }));
        state
            .0
            .inner
            .borrow_mut()
            .push(wire::ListCommand::Reset { count: item_count });
        state
    }
    /// The host is to hold every row, so its reach is what they all measure: those it opens on in
    /// the first frame and all the others in the next. The list says what its rows read
    /// ([`List::rows_read`]).
    pub fn lower_every_row(self) -> Self {
        self.0.inner.borrow_mut().every_row = true;
        self
    }
    pub fn reset(&self, count: usize) {
        let mut inner = self.0.inner.borrow_mut();
        inner.item_count = count;
        inner.requested = initial_range(count, inner.alignment);
        inner.anchor = None;
        inner.asked_to_show = None;
        inner.seen = None;
        inner.kept.take_all();
        inner.push(wire::ListCommand::Reset { count });
    }
    pub fn remeasure(&self) {
        self.remeasure_items(0..self.item_count());
    }
    pub fn remeasure_items(&self, range: Range<usize>) {
        let mut inner = self.0.inner.borrow_mut();
        let range = bounded_range(range, inner.item_count);
        if !range.is_empty() {
            inner.push(wire::ListCommand::Remeasure {
                start: range.start,
                end: range.end,
            });
        }
    }
    pub fn item_count(&self) -> usize {
        self.0.inner.borrow().item_count
    }
    /// Rows `old_range` become `count` rows. The window the host shows
    /// follows the edit: one that ends before its first row shifts the
    /// window by the rows added or removed, one that ends at its first row
    /// shifts it and takes in the new rows the overdraw above it shows (a
    /// page of history lands drawn, never as stand-ins measured first at a
    /// stand-in's height), one inside it or at its
    /// end grows the window over the new rows, and one after it leaves the
    /// window alone. So the rows on screen stay on screen through an
    /// arrival at the tail or a page of history above, a reader at the
    /// first loaded row included. An edit that takes every row the window
    /// held, or finds it empty, leaves nothing to follow: the window is
    /// the new list's first screenful, as [`reset`](Self::reset) makes it.
    pub fn splice(&self, old_range: Range<usize>, count: usize) {
        let mut inner = self.0.inner.borrow_mut();
        let old_range = bounded_range(old_range, inner.item_count);
        inner.item_count = inner
            .item_count
            .saturating_sub(old_range.len())
            .saturating_add(count);
        let held = inner.requested.clone();
        let delta = count as isize - old_range.len() as isize;
        let shifted = |at: usize| at.saturating_add_signed(delta);
        let edited = if !held.is_empty() && old_range.end <= held.start {
            let above = match old_range.end == held.start {
                true => margin_rows(inner.overdraw),
                false => 0,
            };
            let start = shifted(held.start).saturating_sub(above);
            start.max(old_range.start)..shifted(held.end)
        } else if old_range.start > held.end {
            held
        } else if old_range.start <= held.start && held.end <= old_range.end {
            initial_range(inner.item_count, inner.alignment)
        } else {
            let grown = held.start.min(old_range.start)..shifted(held.end.max(old_range.end));
            let screenful_past_held = match inner.every_row {
                true => usize::MAX,
                false => held.len() + INITIAL_ROWS,
            };
            match (grown.len() > screenful_past_held, inner.following_tail) {
                (false, _) => grown,
                (true, true) => grown.end - screenful_past_held..grown.end,
                (true, false) => grown.start..grown.start + screenful_past_held,
            }
        };
        inner.requested = bounded_range(edited, inner.item_count);
        inner.kept.splice(old_range.clone(), count);
        inner.seen = inner.seen.take().map(|seen| {
            let after = |at: usize| match (at >= old_range.end, at > old_range.start) {
                (true, _) => shifted(at),
                (false, true) => old_range.start + count,
                (false, false) => at,
            };
            after(seen.start)..after(seen.end)
        });
        let index_after = |at: usize| match (old_range.contains(&at), old_range.end <= at) {
            (true, _) => None,
            (false, true) => Some(shifted(at)),
            (false, false) => Some(at),
        };
        inner.anchor = inner
            .anchor
            .map(|anchor| match index_after(anchor.item_ix) {
                Some(item_ix) => ListOffset { item_ix, ..anchor },
                None => ListOffset {
                    item_ix: old_range.start,
                    offset_in_item: px(0.),
                },
            });
        if let Some(wire::ListCommand::ScrollToRevealItem(at)) = &mut inner.asked_to_show {
            *at = index_after(*at).unwrap_or(old_range.start);
        }
        inner.push(wire::ListCommand::Splice {
            start: old_range.start,
            end: old_range.end,
            count,
        });
    }
    pub fn set_scroll_handler(
        &self,
        handler: impl FnMut(&ListScrollEvent, &mut Window, &mut App) + 'static,
    ) {
        *self.0.scroll_handler.borrow_mut() = Some(Box::new(handler));
    }
    pub fn logical_scroll_top(&self) -> ListOffset {
        self.0.inner.borrow().top()
    }
    pub fn scroll_to(&self, scroll_top: ListOffset) {
        let mut inner = self.0.inner.borrow_mut();
        let offset = ListOffset {
            item_ix: scroll_top.item_ix.min(inner.item_count),
            offset_in_item: px(f32::from(scroll_top.offset_in_item).max(0.)),
        };
        inner.goes_to(offset);
        inner.push(wire::ListCommand::ScrollTo(to_wire_offset(offset)));
    }
    pub fn scroll_to_end(&self) {
        let mut inner = self.0.inner.borrow_mut();
        inner.goes_to_its_end();
        inner.ask_to_show(wire::ListCommand::ScrollToEnd);
    }
    pub fn scroll_to_reveal_item(&self, ix: usize) {
        let mut inner = self.0.inner.borrow_mut();
        let ix = ix.min(inner.item_count.saturating_sub(1));
        inner.ask_to_show(wire::ListCommand::ScrollToRevealItem(ix));
    }
    pub fn set_follow_mode(&self, mode: FollowMode) {
        let tail = mode == FollowMode::Tail;
        let mut inner = self.0.inner.borrow_mut();
        if inner.tail_mode != tail {
            inner.tail_mode = tail;
            inner.following_tail = tail;
            if tail {
                inner.goes_to_its_end();
            }
            inner.push(wire::ListCommand::SetFollowMode { tail });
        }
    }
    pub fn pause_following_tail(&self) {
        let mut inner = self.0.inner.borrow_mut();
        if inner.following_tail {
            inner.following_tail = false;
            inner.push(wire::ListCommand::PauseFollowingTail);
        }
    }
    pub fn is_following_tail(&self) -> bool {
        self.0.inner.borrow().following_tail
    }
    pub(crate) fn stands_as_drawn(
        &self,
    ) -> impl Fn(&crate::context::AppState) -> bool + 'static + use<> {
        let state = self.clone();
        let drawn = |state: &Self| {
            let inner = state.0.inner.borrow();
            (inner.revision, inner.requested.clone())
        };
        let kept = drawn(self);
        move |_| (drawn(&state) == kept) & !state.0.inner.borrow().some_rows_wait()
    }
    pub(crate) fn is(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
    fn is_dropped_by_the_host(&self, slots: &slots::Context) {
        self.rows_are_unsent();
        let mut inner = self.0.inner.borrow_mut();
        inner.drawn = None;
        inner.kept.lets_go(slots);
    }
    fn rows_are_unsent(&self) {
        self.0.inner.borrow_mut().rows_are_unsent();
    }
    /// The row it is in stands, in the view as `by` lowered it.
    pub(crate) fn goes_on_in(&self, by: ScopeId) {
        if let Some(drawn) = &mut self.0.inner.borrow_mut().drawn {
            drawn.by = by;
        }
    }
    fn commands_drawing_it_at(&self, path: &Path, by: ScopeId) -> Vec<wire::ListCommand> {
        let mut inner = self.0.inner.borrow_mut();
        let drawn = inner.drawn.take().filter(|drawn| drawn.path == *path);
        if drawn.is_none() {
            inner.rows_are_unsent();
        }
        let is_made_anew_there = match &drawn {
            None => true,
            Some(drawn) if drawn.is_answered => false,
            Some(_) => !inner.commands.is_empty(),
        };
        if is_made_anew_there {
            inner.say_all_of_how_it_stands();
        }
        inner.drawn = Some(Drawn {
            path: path.clone(),
            by,
            is_answered: drawn.is_some_and(|drawn| drawn.is_answered),
        });
        std::mem::take(&mut inner.commands)
    }
    fn request(&self, request: &wire::ListRequest) -> bool {
        let mut inner = self.0.inner.borrow_mut();
        let held = inner.requested.clone();
        inner.hold(request.start..request.end);
        inner.requested != held
    }
    fn observe(
        &self,
        path: &[wire::ElementIdWire],
        event: &wire::ListScroll,
        window: &mut Window,
        app: &mut App,
    ) {
        self.0.inner.borrow_mut().stands_as_told(path, event);
        let mut handler = self.0.scroll_handler.borrow_mut().take();
        if let Some(callback) = handler.as_mut() {
            callback(
                &ListScrollEvent {
                    visible_range: event.visible_start..event.visible_end,
                    count: event.count,
                    is_scrolled: event.is_scrolled,
                    is_following_tail: event.is_following_tail,
                },
                window,
                app,
            );
        }
        *self.0.scroll_handler.borrow_mut() = handler;
    }
}
impl ListState {
    fn lower_rows(
        &self,
        render_item: &mut ItemRenderer,
        lowering: &mut Lowering<'_>,
    ) -> Vec<wire::Node> {
        let range = {
            let inner = self.0.inner.borrow();
            assert!(
                !inner.every_row,
                "a list that lowers every row says what its rows read (`rows_read`)"
            );
            inner.requested.clone()
        };
        let row = |index| {
            let (window, app) = lowering.parts();
            let row = render_item(index, window, app);
            lowering.lower_row(index, row)
        };
        range.map(row).collect()
    }
    fn lower_rows_that_stand(
        &self,
        path: &[wire::ElementIdWire],
        reads: RowsRead,
        render_item: &mut ItemRenderer,
        lowering: &mut Lowering<'_>,
    ) -> Vec<wire::Node> {
        assert!(
            lowering.is_in_no_memo(),
            "the rows of {path:?} stand in the view's own tree: draw the list in no memo, part or \
             tooltip"
        );
        let RowsRead { now, moved } = reads;
        let app = lowering.parts().1.inner.clone();
        let is_checked = app.scopes.borrow().is_checked();
        let (held, due, waits) = match is_checked {
            true => (self.0.inner.borrow().requested.clone(), Vec::new(), false),
            false => {
                let was = self.0.inner.borrow().kept.reads.clone();
                let (window, cx) = lowering.parts();
                let moved = was.map_or(RowsMoved::All, |was| moved(was, window, cx));
                self.0.inner.borrow_mut().rows_due(moved, now, &app)
            }
        };
        let mut row = |index, since, lowering: &mut Lowering<'_>| {
            let build = |window: &mut Window, app: &mut App| render_item(index, window, app);
            lowering.lower_row_to_stand(index, since, build)
        };
        let mut rows = wire::Rows::default();
        let mut children = Vec::with_capacity(due.len());
        for index in due.iter().copied() {
            let stood = self.0.inner.borrow_mut().kept.lowers(index);
            let since = stood.as_ref().map(|stood| stood.render);
            let (node, stands) = row(index, since, lowering);
            if let Some(stood) = &stood {
                slots::let_go(&app.slots, &stood.journal);
            }
            self.0.inner.borrow_mut().kept.stands(index, stands);
            children.push(node);
            rows.carried.push(wire::RowAt {
                index: index - held.start,
                is_new: stood.is_none(),
            });
        }
        let mut looked_again = Vec::new();
        let stands = held
            .clone()
            .filter(|index| due.binary_search(index).is_err());
        for index in stands.filter(|_| app.drawing.checks()) {
            if self.0.inner.borrow().kept.is_due(index) {
                continue;
            }
            let stood = {
                let mut inner = self.0.inner.borrow_mut();
                inner.kept.lowers(index).expect("a row that stands")
            };
            let render = stood.render;
            let (node, stands) = row(index, Some(render), lowering);
            slots::let_go(&app.slots, &stood.journal);
            let stands = Stood { render, ..stands };
            self.0.inner.borrow_mut().kept.stands(index, stands);
            looked_again.push((index - held.start, node));
        }
        let mut inner = self.0.inner.borrow_mut();
        inner.kept.lets_go(&app.slots);
        rows.gone = inner.kept.take_gone();
        for index in held.clone() {
            lowering.row_stands_with(inner.kept.at(index).expect("a row just lowered or held"));
        }
        if children.len() < held.len() {
            let path = path.to_vec();
            app.lists.sent.borrow_mut().push(SentRows {
                path,
                rows,
                looked_again,
            });
        }
        if waits {
            app.dirty.set(true);
        }
        children
    }
}
impl Inner {
    fn rows_due(
        &mut self,
        moved: RowsMoved,
        reads: Rc<dyn Any>,
        app: &crate::context::AppState,
    ) -> (Range<usize>, Vec<usize>, bool) {
        let opens = self.kept.is_empty();
        if self.every_row & !opens {
            self.requested = 0..self.item_count;
        }
        self.kept.hold(self.requested.clone());
        self.kept.moved(moved, app);
        self.kept.reads = Some(reads);
        let beside = match self.every_row {
            true => INITIAL_ROWS,
            false => usize::MAX,
        };
        let on_screen = self.on_screen();
        let (due, waits) = self.kept.due(&on_screen, beside);
        (self.requested.clone(), due, waits | self.lacks_rows())
    }
    fn lacks_rows(&self) -> bool {
        self.every_row & (self.requested.len() != self.item_count)
    }
    /// Rows were left for the next frame.
    fn some_rows_wait(&self) -> bool {
        self.kept.some_wait() | self.lacks_rows()
    }
    fn top(&self) -> ListOffset {
        self.anchor.unwrap_or_else(|| ListOffset {
            item_ix: match self.alignment {
                ListAlignment::Top => 0,
                ListAlignment::Bottom => self.item_count,
            },
            offset_in_item: px(0.),
        })
    }
    fn stands_as_told(&mut self, path: &[wire::ElementIdWire], event: &wire::ListScroll) {
        self.following_tail = event.is_following_tail;
        let is_from_before_the_last_edit = event.count != self.item_count;
        if is_from_before_the_last_edit {
            return;
        }
        let top = from_wire_offset(event.offset);
        if top != self.top() {
            let rests_at_its_end = match self.alignment {
                ListAlignment::Top => false,
                ListAlignment::Bottom => top.item_ix >= self.item_count,
            };
            self.anchor = (!rests_at_its_end).then_some(top);
        }
        if let Some(drawn) = self.drawn.as_mut().filter(|drawn| drawn.path == path) {
            drawn.is_answered = true;
            self.asked_to_show = None;
        }
        let margin = margin_rows(self.overdraw);
        let keep =
            event.visible_start.saturating_sub(margin)..event.visible_end.saturating_add(margin);
        let held = self.requested.clone();
        let trimmed = held.start.max(keep.start)..held.end.min(keep.end);
        let shows_rows = event.visible_start < event.visible_end;
        if shows_rows {
            self.seen = Some(event.visible_start..event.visible_end);
        }
        if shows_rows & !trimmed.is_empty() & !self.every_row {
            self.requested = trimmed;
        }
    }
    fn say_all_of_how_it_stands(&mut self) {
        self.commands.clear();
        self.push(wire::ListCommand::Reset {
            count: self.item_count,
        });
        self.push(wire::ListCommand::SetFollowMode {
            tail: self.tail_mode,
        });
        if self.tail_mode & !self.following_tail {
            self.push(wire::ListCommand::PauseFollowingTail);
        }
        if let Some(anchor) = self.anchor.filter(|_| !self.following_tail) {
            self.push(wire::ListCommand::ScrollTo(to_wire_offset(anchor)));
        }
        if let Some(asked) = self.asked_to_show.clone() {
            self.push(asked);
        }
    }
    fn ask_to_show(&mut self, command: wire::ListCommand) {
        self.asked_to_show = Some(command.clone());
        self.push(command);
    }
    fn goes_to(&mut self, offset: ListOffset) {
        let last_screenful = self.item_count.saturating_sub(INITIAL_ROWS);
        let start = offset.item_ix.min(last_screenful);
        self.hold(start..offset.item_ix.saturating_add(INITIAL_ROWS));
        self.seen = None;
        self.following_tail &= offset.item_ix >= self.item_count;
        self.anchor = Some(offset);
        self.asked_to_show = None;
    }
    fn goes_to_its_end(&mut self) {
        let end = self.item_count;
        self.hold(end.saturating_sub(INITIAL_ROWS)..end);
        self.seen = None;
        self.anchor = Some(ListOffset {
            item_ix: end,
            offset_in_item: px(0.),
        });
    }
    /// The window takes in the row a reveal asked for since the last frame. In a list that scrolls
    /// itself a far row is gone to instead, and the reveal crosses as that scroll.
    fn holds_the_row_to_reveal(&mut self, scrolls_itself: bool) {
        let is_new = |command: &wire::ListCommand| {
            matches!(command, wire::ListCommand::ScrollToRevealItem(_))
        };
        let row = match self.asked_to_show {
            Some(wire::ListCommand::ScrollToRevealItem(row)) => row,
            _ => return,
        };
        if !self.commands.iter().any(is_new) {
            return;
        }
        let asked = row..row.saturating_add(1);
        if !(scrolls_itself & self.is_a_jump(&asked)) {
            let held = self.requested.clone();
            let grown = held.start.min(asked.start)..held.end.max(asked.end);
            self.requested = bounded_range(grown, self.item_count);
            return;
        }
        self.goes_to(ListOffset {
            item_ix: row,
            offset_in_item: px(0.),
        });
        for command in &mut self.commands {
            if let wire::ListCommand::ScrollToRevealItem(item_ix) = *command {
                *command = wire::ListCommand::ScrollTo(wire::ListOffset {
                    item_ix,
                    offset_in_item: 0.,
                });
            }
        }
    }
    fn rows_are_unsent(&mut self) {
        if !self.kept.is_empty() {
            self.requested = self.on_screen();
        }
        self.kept.is_unsent();
    }
    fn on_screen(&self) -> Range<usize> {
        let (from, to) = match (&self.seen, &self.asked_to_show) {
            (Some(seen), _) => {
                let margin = margin_rows(self.overdraw);
                (seen.start.saturating_sub(margin), seen.end + margin)
            }
            (None, Some(wire::ListCommand::ScrollToRevealItem(at))) => {
                (at.saturating_sub(INITIAL_ROWS), at + INITIAL_ROWS)
            }
            (None, _) => {
                let top = self.top().item_ix;
                (top.saturating_sub(INITIAL_ROWS), top + INITIAL_ROWS)
            }
        };
        bounded_range(from..to, self.item_count)
    }
    fn hold(&mut self, asked: Range<usize>) {
        let count = self.item_count;
        let asked = bounded_range(asked, count);
        if asked.is_empty() {
            return;
        }
        let held = self.requested.clone();
        self.requested = match self.is_a_jump(&asked) {
            true => asked,
            false => held.start.min(asked.start)..held.end.max(asked.end),
        };
    }
    fn is_a_jump(&self, asked: &Range<usize>) -> bool {
        let held = &self.requested;
        let apart = held.start.saturating_sub(asked.end) + asked.start.saturating_sub(held.end);
        apart > self.most_rows_at_rest()
    }
    fn most_rows_at_rest(&self) -> usize {
        INITIAL_ROWS + 2 * margin_rows(self.overdraw)
    }
    fn push(&mut self, command: wire::ListCommand) {
        static REVISIONS: AtomicU64 = AtomicU64::new(0);
        self.revision = REVISIONS.fetch_add(1, Ordering::Relaxed) + 1;
        self.commands.push(command);
    }
}

/// gpui's list, but for the id it is born with ([`list`]): an element with
/// a style and nothing to press or focus, so `.id()`, `.hover()` and
/// `.on_click()` are no methods of it. What a list's rows share goes on a
/// box around it.
///
/// ```
/// # use view::prelude::*;
/// let rows = list("rows", ListState::default(), |_, _, _| div().into_any_element()).flex_1();
/// ```
///
/// ```compile_fail,E0599
/// # use view::prelude::*;
/// let rows = list("rows", ListState::default(), |_, _, _| div().into_any_element()).id("other");
/// ```
///
/// ```compile_fail,E0599
/// # use view::prelude::*;
/// let rows = list("rows", ListState::default(), |_, _, _| div().into_any_element()).hover(|s| s);
/// ```
pub struct List {
    id: ElementId,
    state: ListState,
    rows: Box<Rows>,
    style: Box<StyleRefinement>,
    sizing_behavior: ListSizingBehavior,
}
struct Rows {
    render_item: ItemRenderer,
    read: Option<RowsRead>,
}
struct RowsRead {
    now: Rc<dyn Any>,
    moved: MovedSince,
}
type MovedSince = Box<dyn FnOnce(Rc<dyn Any>, &mut Window, &mut App) -> RowsMoved>;
/// A variable-height list of `state`'s items, each row built by
/// `render_item`.
///
/// It takes an `id` where gpui's `list(state, ..)` takes none, as
/// [`uniform_list`](crate::uniform_list) does: the host files a list's
/// state (its scroll, its measured rows) and everything in its rows (a
/// field's text and selection, focus) by path, so a list is one segment of
/// that path, and its author names it. A new instance of the view then
/// files the same paths, and `Window::focus_path` names a row's field
/// through its list (`["thread", "rows", key, "edit"]`). Two lists under
/// one parent are told apart by their ids; one id on two of them is
/// refused, as any id written twice in a scope is.
///
/// The list and each of its rows are scopes of their own: a row is filed
/// under the id of its root element, else under its index, and the ids
/// inside a row never meet another row's or another list's. Give a row
/// that can move (history landing above it) its item's key as its id, and
/// its listeners stay its own wherever it goes. Two rows named by one key
/// are refused, naming the id and its scope. A row is as wide as the list,
/// however its root lays out what is in it, unless that names a width.
///
/// A `state` is one list's: it holds that list's window of rows and the
/// commands waiting for it, so two lists drawn with one state in a frame
/// are refused, naming both. Two lists of the same items take two states.
pub fn list(
    id: impl Into<ElementId>,
    state: ListState,
    render_item: impl FnMut(usize, &mut Window, &mut App) -> AnyElement + 'static,
) -> List {
    List {
        id: id.into(),
        state,
        rows: Box::new(Rows {
            render_item: Box::new(render_item),
            read: None,
        }),
        style: Box::default(),
        sizing_behavior: ListSizingBehavior::default(),
    }
}
impl List {
    pub fn with_sizing_behavior(mut self, behavior: ListSizingBehavior) -> Self {
        self.sizing_behavior = behavior;
        self
    }
    /// Its rows stand: each is lowered once and again only when it moved, so a frame costs what
    /// moved and not what the list holds. `reads` is all that `render_item` draws a row from but
    /// what the view kit hears itself (the theme, the size a row measured, an entity it read), and
    /// `moved` names the rows that differ between what they were last drawn from and `reads`. Where
    /// more than a screenful of them are off the screen, those are lowered in the next frame and
    /// stand as they were till then. A row's root has an id, and the list is drawn by the view
    /// itself, in no memo and no part. In a debug build each row that stands is lowered again and
    /// held to what was sent.
    pub fn rows_read<D: 'static>(
        mut self,
        reads: D,
        moved: impl FnOnce((Rc<D>, Rc<D>), &mut Window, &mut App) -> RowsMoved + 'static,
    ) -> Self {
        let now = Rc::new(reads);
        let held: Rc<dyn Any> = now.clone();
        self.rows.read = Some(RowsRead {
            now: held,
            moved: Box::new(move |was, window, app| match was.downcast::<D>() {
                Ok(was) => moved((was, now), window, app),
                Err(_) => RowsMoved::All,
            }),
        });
        self
    }
}
impl Styled for List {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}
impl Element for List {
    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn lower(self: Box<Self>, lowering: &mut Lowering<'_>) -> wire::Node {
        let Self {
            id: _,
            state,
            rows,
            style,
            sizing_behavior,
        } = *self;
        let Rows {
            mut render_item,
            read,
        } = *rows;
        let path = lowering.current_path().to_vec();
        let scrolls_itself = matches!(sizing_behavior, ListSizingBehavior::Auto);
        state
            .0
            .inner
            .borrow_mut()
            .holds_the_row_to_reveal(scrolls_itself);
        let commands = lowering.draws_list(&state);
        let request_state = state.clone();
        let request_handler = lowering.route(
            crate::slots::Kind::ListRequest,
            move |request: &wire::ListRequest, _, app| {
                if request_state.request(request) {
                    app.notify();
                }
            },
        );
        let (scroll_state, scrolled_at) = (state.clone(), path.clone());
        let scroll_handler = lowering.route(
            crate::slots::Kind::ListScroll,
            move |event: &wire::ListScroll, window, app| {
                scroll_state.observe(&scrolled_at, event, window, app)
            },
        );
        let children = match read {
            Some(reads) => state.lower_rows_that_stand(&path, reads, &mut render_item, lowering),
            None => state.lower_rows(&mut render_item, lowering),
        };
        lowering.shows(state.stands_as_drawn());
        let (item_count, alignment, overdraw, following_tail, revision, range_start) = {
            let inner = state.0.inner.borrow();
            (
                inner.item_count,
                inner.alignment,
                inner.overdraw,
                inner.tail_mode,
                inner.revision,
                inner.requested.start,
            )
        };
        let id = path
            .last()
            .cloned()
            .expect("a list lowers inside its authored scope");
        wire::Node::List {
            id,
            path,
            item_count,
            alignment: wire_alignment(alignment),
            overdraw: laid_past(overdraw),
            sizing: wire_sizing(sizing_behavior),
            following_tail,
            revision,
            commands,
            request_handler,
            scroll_handler: Some(scroll_handler),
            range_start,
            style: lowering.style(&style),
            interactivity: Default::default(),
            children,
        }
    }
}
impl IntoElement for List {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}
impl gpui::prelude::FluentBuilder for List {}

const INITIAL_ROWS: usize = 24;
/// How many rows a `uniform_list` sends past each end of its screen.
pub(crate) const MARGIN_ROWS: usize = 12;
const SHORTEST_ROW: f32 = 24.;

/// How far a fast wheel or a fling goes before the rows it comes to are sent.
const AHEAD_OF_THE_WHEEL: f32 = 600.;

fn margin_rows(overdraw: Pixels) -> usize {
    let past = f32::from(overdraw).max(AHEAD_OF_THE_WHEEL);
    (past / SHORTEST_ROW).ceil() as usize
}

fn laid_past(overdraw: Pixels) -> f32 {
    margin_rows(overdraw) as f32 * SHORTEST_ROW
}

fn initial_range(count: usize, alignment: ListAlignment) -> Range<usize> {
    match alignment {
        ListAlignment::Top => 0..count.min(INITIAL_ROWS),
        ListAlignment::Bottom => count.saturating_sub(INITIAL_ROWS)..count,
    }
}
fn bounded_range(range: Range<usize>, count: usize) -> Range<usize> {
    let start = range.start.min(count);
    start..range.end.clamp(start, count)
}
fn wire_alignment(v: ListAlignment) -> wire::ListAlignment {
    match v {
        ListAlignment::Top => wire::ListAlignment::Top,
        ListAlignment::Bottom => wire::ListAlignment::Bottom,
    }
}
fn wire_sizing(v: ListSizingBehavior) -> wire::ListSizingBehavior {
    match v {
        ListSizingBehavior::Infer => wire::ListSizingBehavior::Infer,
        ListSizingBehavior::Auto => wire::ListSizingBehavior::Auto,
    }
}
fn to_wire_offset(v: ListOffset) -> wire::ListOffset {
    wire::ListOffset {
        item_ix: v.item_ix,
        offset_in_item: f32::from(v.offset_in_item),
    }
}
fn from_wire_offset(v: wire::ListOffset) -> ListOffset {
    ListOffset {
        item_ix: v.item_ix,
        offset_in_item: px(v.offset_in_item.max(0.)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestAppContext;
    use crate::{
        Context, Entity, InteractiveElement, ParentElement, Render, Role,
        StatefulInteractiveElement, View, div,
    };
    use serde::{Deserialize, Serialize};

    #[derive(Default, Serialize, Deserialize)]
    struct ListView {
        #[serde(skip)]
        state: ListState,
        #[serde(skip)]
        rendered: Vec<usize>,
        scrolls: usize,
    }

    impl View for ListView {
        const NAME: &'static str = "ListView";
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Self {
                state: ListState::new(2_000, ListAlignment::Bottom, px(160.)),
                rendered: Vec::new(),
                scrolls: 0,
            }
        }
    }

    impl Render for ListView {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.state.set_scroll_handler(cx.listener(|view, _, _, cx| {
                view.scrolls += 1;
                cx.notify();
            }));
            list(
                "rows",
                self.state.clone(),
                cx.processor(|view, index, _, _| {
                    view.rendered.push(index);
                    div()
                        .id(format!("row-{index}"))
                        .role(Role::Button)
                        .focusable()
                        .on_click(|_, _, _| {})
                        .child(index.to_string())
                        .into_any_element()
                }),
            )
        }
    }

    fn opened() -> (TestAppContext, Entity<ListView>) {
        let mut cx = TestAppContext::new();
        let view = cx.open::<ListView>();
        (cx, view)
    }

    #[test]
    fn a_row_scrolled_in_leaves_the_other_rows_routes_alone() {
        let (mut cx, _) = opened();
        let wire::Node::List {
            request_handler,
            range_start,
            ..
        } = *cx.root()
        else {
            panic!("expected list")
        };
        let (handler, start) = (request_handler, range_start);
        cx.tick(vec![wire::Event::ListRequest {
            handler,
            request: wire::ListRequest {
                start: start - 1,
                end: start,
            },
        }]);
        let frame = cx.last_frame();
        let props = frame
            .patches
            .iter()
            .filter(|patch| matches!(patch, wire::Patch::Props { path, .. } if !path.is_empty()))
            .count();
        let inserts = frame
            .patches
            .iter()
            .filter(|patch| matches!(patch, wire::Patch::Insert { .. }))
            .count();
        assert_eq!((props, inserts), (0, 1), "{:?}", frame.patches);
    }

    #[test]
    fn a_request_inside_the_window_renders_nothing() {
        let (mut cx, _) = opened();
        let wire::Node::List {
            request_handler,
            range_start,
            ..
        } = *cx.root()
        else {
            panic!("expected list")
        };
        let (handler, start) = (request_handler, range_start);
        let ask = |start, end| wire::Event::ListRequest {
            handler,
            request: wire::ListRequest { start, end },
        };
        let renders = cx.renders();
        cx.tick(vec![ask(start, start + 2)]);
        assert!(cx.last_frame().unchanged);
        assert_eq!(cx.renders(), renders, "rows it holds render nothing");
        cx.tick(vec![ask(start - 1, start)]);
        assert_eq!(cx.renders(), renders + 1, "a row it lacks renders once");
    }

    #[test]
    fn two_thousand_items_only_evaluate_a_bounded_requested_window() {
        let (mut cx, view) = opened();
        let (handler, scroll_handler) = match cx.root() {
            wire::Node::List {
                item_count,
                range_start,
                children,
                request_handler,
                scroll_handler,
                ..
            } => {
                assert_eq!(*item_count, 2_000);
                assert_eq!(*range_start, 2_000 - INITIAL_ROWS);
                assert_eq!(children.len(), INITIAL_ROWS);
                (
                    *request_handler,
                    scroll_handler.expect("settled scroll route"),
                )
            }
            other => panic!("expected list, got {other:?}"),
        };
        view.read(|view| assert_eq!(view.rendered.len(), INITIAL_ROWS));

        cx.tick(vec![wire::Event::ListRequest {
            handler,
            request: wire::ListRequest {
                start: 0,
                end: usize::MAX,
            },
        }]);
        match cx.root() {
            wire::Node::List {
                range_start,
                children,
                ..
            } => {
                assert_eq!(*range_start, 0);
                assert_eq!(children.len(), 2_000);
            }
            other => panic!("expected list, got {other:?}"),
        }
        view.read(|view| assert_eq!(view.rendered.len(), INITIAL_ROWS + 2_000));

        cx.tick(vec![wire::Event::ListScroll {
            handler: scroll_handler,
            event: wire::ListScroll {
                visible_start: 1_990,
                visible_end: 2_000,
                count: 2_000,
                is_scrolled: true,
                is_following_tail: false,
                offset: wire::ListOffset {
                    item_ix: 1_990,
                    offset_in_item: 7.,
                },
            },
        }]);
        view.read(|view| {
            assert_eq!(view.scrolls, 1);
            assert_eq!(view.state.logical_scroll_top().item_ix, 1_990);
            assert!(!view.state.is_following_tail());
        });
    }

    #[test]
    fn what_a_fast_wheel_comes_to_is_laid_out_past_the_screen_whatever_overdraw_a_view_names() {
        let told = |overdraw: f32| {
            let (mut cx, view) = opened();
            cx.update(&view, |view, _, cx| {
                view.state = ListState::new(2_000, ListAlignment::Bottom, px(overdraw));
                cx.notify();
            });
            cx.run_until_parked();
            let wire::Node::List { overdraw, .. } = cx.root() else {
                panic!("the view draws a list");
            };
            *overdraw
        };
        assert_eq!(
            told(0.),
            600.,
            "with nothing laid out above it, a row at the very top is as far up as a person gets"
        );
        assert_eq!(told(400.), 600., "a view's own only widens it");
        assert_eq!(told(960.), 960.);
    }

    #[test]
    fn revealing_a_row_near_the_window_grows_it_and_keeps_the_rows_on_screen() {
        let (mut cx, view) = opened();
        let state = view.read(|view| view.state.clone());
        let window = |cx: &TestAppContext| match cx.root() {
            wire::Node::List {
                range_start,
                children,
                ..
            } => *range_start..*range_start + children.len(),
            other => panic!("expected list, got {other:?}"),
        };
        assert_eq!(window(&cx), 2_000 - INITIAL_ROWS..2_000);
        state.scroll_to_reveal_item(2_000 - INITIAL_ROWS - 1);
        cx.app_mut().notify();
        cx.tick(vec![]);
        assert_eq!(window(&cx), 2_000 - INITIAL_ROWS - 1..2_000);
    }

    #[test]
    fn revealing_a_row_far_from_the_window_goes_there_and_draws_no_row_between() {
        let (mut cx, view, state) = placed();
        let mut from = 0;
        for row in [400, 100, 499] {
            scrolled(&mut cx, 500, from, 0.);
            let said = told((&mut cx, &view), |_| state.scroll_to_reveal_item(row));
            assert_eq!(said, [to(row, 0.)], "from {from}");
            let start = row.min(500 - INITIAL_ROWS);
            assert_eq!(sent(&cx), start..start + INITIAL_ROWS, "from {from}");
            from = row;
        }
    }

    #[test]
    fn a_list_as_tall_as_its_rows_reveals_a_far_row_and_lets_none_it_holds_go() {
        let (mut cx, view, state) = placed();
        let said = told((&mut cx, &view), |view| {
            view.is_whole = true;
            state.splice(10..10, 150);
            state.scroll_to_reveal_item(130);
        });
        let shown = wire::ListCommand::ScrollToRevealItem(130);
        assert_eq!(said.last(), Some(&shown), "the host scrolls the page to it");
        assert_eq!(sent(&cx), 0..131);
    }

    #[test]
    fn a_scroll_to_a_row_brings_its_rows_in_the_frame_that_carries_it() {
        let (mut cx, view) = opened();
        let state = view.read(|view| view.state.clone());
        let window = |cx: &TestAppContext| match cx.root() {
            wire::Node::List {
                range_start,
                children,
                ..
            } => *range_start..*range_start + children.len(),
            other => panic!("expected list, got {other:?}"),
        };
        let to = |cx: &mut TestAppContext, item_ix: usize| {
            state.scroll_to(ListOffset {
                item_ix,
                offset_in_item: px(0.),
            });
            cx.app_mut().notify();
            cx.tick(vec![]);
            window(cx)
        };
        assert_eq!(to(&mut cx, 100), 100..100 + INITIAL_ROWS);
        assert_eq!(to(&mut cx, 110), 100..110 + INITIAL_ROWS);
        assert_eq!(to(&mut cx, 1_999), 2_000 - INITIAL_ROWS..2_000);
    }

    #[test]
    fn a_list_sent_to_its_end_brings_its_last_rows_in_the_frame_that_carries_it() {
        let ways: [fn(&ListState); 2] = [ListState::scroll_to_end, |state| {
            state.set_follow_mode(FollowMode::Tail)
        }];
        for goes in ways {
            let (mut cx, view, state) = placed();
            scrolled(&mut cx, 500, 120, 7.);
            let said = told((&mut cx, &view), |_| goes(&state));
            assert_eq!(said.len(), 1, "{said:?}");
            assert_eq!(sent(&cx), 500 - INITIAL_ROWS..500, "{said:?}");
        }
    }

    #[test]
    fn a_scroll_keeps_every_row_the_host_lays_out_past_the_screen() {
        let (mut cx, view) = opened();
        cx.update(&view, |view, _, cx| {
            view.state = ListState::new(2_000, ListAlignment::Bottom, px(600.));
            cx.notify();
        });
        cx.run_until_parked();
        let wire::Node::List {
            request_handler,
            scroll_handler: Some(scroll_handler),
            ..
        } = *cx.root()
        else {
            panic!("expected list")
        };
        cx.tick(vec![wire::Event::ListRequest {
            handler: request_handler,
            request: wire::ListRequest {
                start: 1_936,
                end: 2_000,
            },
        }]);
        cx.tick(vec![wire::Event::ListScroll {
            handler: scroll_handler,
            event: wire::ListScroll {
                visible_start: 1_970,
                visible_end: 1_990,
                count: 2_000,
                is_scrolled: true,
                is_following_tail: false,
                offset: wire::ListOffset {
                    item_ix: 1_970,
                    offset_in_item: 0.,
                },
            },
        }]);
        let kept = view.read(|view| view.state.0.inner.borrow().requested.clone());
        assert_eq!(kept, 1_970 - 25..2_000, "600px of one-line rows each way");
    }

    #[test]
    fn revealing_a_row_of_an_empty_list_renders_no_row() {
        let (mut cx, view) = opened();
        let state = view.read(|view| view.state.clone());
        let rendered = view.read(|view| view.rendered.len());
        state.reset(0);
        state.scroll_to_reveal_item(0);
        cx.app_mut().notify();
        cx.tick(vec![]);
        match cx.root() {
            wire::Node::List {
                item_count,
                children,
                ..
            } => assert_eq!((*item_count, children.len()), (0, 0)),
            other => panic!("expected list, got {other:?}"),
        }
        view.read(|view| assert_eq!(view.rendered.len(), rendered));
    }

    #[test]
    fn a_splice_shifts_or_grows_the_window_and_never_blanks_the_rows_on_screen() {
        let (mut cx, view) = opened();
        let state = view.read(|view| view.state.clone());
        let wire::Node::List {
            request_handler, ..
        } = *cx.root()
        else {
            panic!("expected list")
        };
        let window = |cx: &TestAppContext| match cx.root() {
            wire::Node::List {
                range_start,
                children,
                ..
            } => *range_start..*range_start + children.len(),
            other => panic!("expected list, got {other:?}"),
        };
        cx.tick(vec![wire::Event::ListRequest {
            handler: request_handler,
            request: wire::ListRequest {
                start: 1_880,
                end: 1_892,
            },
        }]);
        assert_eq!(window(&cx), 1_880..1_892);
        let edited = |cx: &mut TestAppContext, old: Range<usize>, count: usize| {
            state.splice(old, count);
            cx.app_mut().notify();
            cx.tick(vec![]);
            window(cx)
        };
        assert_eq!(
            edited(&mut cx, 0..0, 50),
            1_930..1_942,
            "history above shifts"
        );
        assert_eq!(
            edited(&mut cx, 1_942..1_942, 3),
            1_930..1_945,
            "an arrival grows"
        );
        assert_eq!(
            edited(&mut cx, 2_053..2_053, 5),
            1_930..1_945,
            "past it, nothing"
        );
        assert_eq!(
            edited(&mut cx, 1_940..1_950, 2),
            1_930..1_942,
            "rows at its end edited: kept to the edit's end"
        );
        assert_eq!(
            edited(&mut cx, 0..2_030, 300),
            320 - INITIAL_ROWS..320,
            "every row gone: a new list's first screenful"
        );
    }

    #[test]
    fn a_page_of_history_above_a_reader_at_the_top_keeps_the_rows_on_screen() {
        let (mut cx, view) = opened();
        let state = view.read(|view| view.state.clone());
        let wire::Node::List {
            request_handler, ..
        } = *cx.root()
        else {
            panic!("expected list")
        };
        let window = |cx: &TestAppContext| match cx.root() {
            wire::Node::List {
                range_start,
                children,
                ..
            } => *range_start..*range_start + children.len(),
            other => panic!("expected list, got {other:?}"),
        };
        cx.tick(vec![wire::Event::ListRequest {
            handler: request_handler,
            request: wire::ListRequest { start: 0, end: 12 },
        }]);
        assert_eq!(window(&cx), 0..12);
        state.splice(0..0, 64);
        cx.app_mut().notify();
        cx.tick(vec![]);
        let above = margin_rows(state.0.inner.borrow().overdraw);
        assert_eq!(
            window(&cx),
            64 - above..76,
            "the rows on screen, where they are now, and the new rows the overdraw above them shows"
        );

        let empty = ListState::new(0, ListAlignment::Bottom, px(0.));
        empty.splice(0..0, 100);
        assert_eq!(empty.0.inner.borrow().requested, 100 - INITIAL_ROWS..100);
    }

    #[test]
    fn a_page_arriving_at_the_windows_end_grows_it_by_a_screenful_at_most() {
        let reading = ListState::new(1, ListAlignment::Top, px(0.));
        reading.splice(1..1, 2_000);
        assert_eq!(
            reading.0.inner.borrow().requested,
            0..1 + INITIAL_ROWS,
            "a reader at the top keeps the top"
        );

        let following = ListState::new(1, ListAlignment::Top, px(0.));
        following.set_follow_mode(FollowMode::Tail);
        following.splice(1..1, 2_000);
        assert_eq!(
            following.0.inner.borrow().requested,
            2_001 - 1 - INITIAL_ROWS..2_001,
            "a list following its end keeps the newest"
        );
    }

    const UNSENT: f32 = 44.;
    const OVERDRAW: f32 = 600.;

    /// The app's own list at its foot, as gpui lays it out: what it draws, measures and lacks.
    struct Laid {
        tall: f32,
        screen: f32,
        measured: Vec<Option<f32>>,
        sent: Range<usize>,
    }

    impl Laid {
        fn takes(&mut self, sent: Range<usize>) {
            let new = sent.clone().filter(|row| !self.sent.contains(row));
            new.for_each(|row| self.measured[row] = None);
            self.sent = sent;
        }

        fn rows_land_above(&mut self, rows: usize) {
            self.measured.splice(0..0, vec![None; rows]);
            self.sent = self.sent.start + rows..self.sent.end + rows;
        }

        fn asks(&mut self) -> Option<Range<usize>> {
            let (mut at, mut laid) = (self.measured.len(), 0.);
            let mut lacks: Option<Range<usize>> = None;
            while (laid < self.screen + OVERDRAW) & (at > 0) {
                at -= 1;
                let measured = self.measured[at].filter(|_| laid >= self.screen);
                let height = match (measured, self.sent.contains(&at)) {
                    (Some(height), _) => height,
                    (None, true) => self.tall,
                    (None, false) => {
                        lacks = Some(at..lacks.map_or(at + 1, |lacks| lacks.end));
                        UNSENT
                    }
                };
                self.measured[at] = Some(height);
                laid += height;
            }
            lacks
        }
    }

    fn sent(cx: &TestAppContext) -> Range<usize> {
        match list_in(cx.root()) {
            Some(wire::Node::List {
                range_start,
                children,
                ..
            }) => *range_start..*range_start + children.len(),
            other => panic!("expected list, got {other:?}"),
        }
    }

    fn asked(cx: &mut TestAppContext, rows: Range<usize>) {
        let Some(wire::Node::List {
            request_handler, ..
        }) = list_in(cx.root())
        else {
            panic!("expected list")
        };
        let handler = *request_handler;
        let request = wire::ListRequest {
            start: rows.start,
            end: rows.end,
        };
        cx.tick(vec![wire::Event::ListRequest { handler, request }]);
    }

    #[test]
    fn rows_landing_above_as_the_host_asks_let_none_it_shows_go_and_the_list_comes_to_rest() {
        let screens = (400..=840).step_by(40).map(|screen| screen as f32);
        for (screen, tall) in screens.flat_map(|screen| [(screen, 22.), (screen, 30.)]) {
            let (mut cx, view) = opened();
            let state = ListState::new(48, ListAlignment::Bottom, px(OVERDRAW));
            let shown = state.clone();
            cx.update(&view, |view, _, cx| {
                view.state = shown;
                cx.notify();
            });
            cx.tick(vec![]);
            let mut host = Laid {
                tall,
                screen,
                measured: vec![None; 48],
                sent: sent(&cx),
            };
            let mut lacks = host.asks();
            assert!(lacks.is_some(), "it measures past the rows it opens on");
            state.splice(0..0, 24);
            cx.app_mut().notify();
            cx.tick(vec![]);
            host.rows_land_above(24);
            host.takes(sent(&cx));
            while let Some(rows) = lacks {
                let (before, late) = (sent(&cx), rows.clone());
                asked(&mut cx, rows);
                let now = sent(&cx);
                let lets_none_go = (now.start <= before.start) & (before.end <= now.end);
                assert!(
                    lets_none_go & (now != before),
                    "{tall}px rows, {screen}px high: {before:?} asked for {late:?} is {now:?}"
                );
                host.takes(now);
                lacks = host.asks();
            }
        }
    }

    #[test]
    fn rows_asked_near_the_window_join_it_in_any_order_and_rows_far_from_it_are_a_jump() {
        let window = |asks: [Range<usize>; 2]| {
            let state = ListState::new(400, ListAlignment::Bottom, px(OVERDRAW));
            for rows in asks {
                state.request(&wire::ListRequest {
                    start: rows.start,
                    end: rows.end,
                });
            }
            state.0.inner.borrow().requested.clone()
        };
        assert_eq!(window([350..351, 380..400]), 350..400);
        assert_eq!(window([380..400, 350..351]), 350..400);
        assert_eq!(window([100..120, 90..100]), 90..120, "a jump, and on");
        assert_eq!(window([380..400, 460..470]), 376..400, "rows gone since");
    }

    #[test]
    fn state_operations_cross_once_as_native_commands_and_patch_props() {
        let (mut cx, view) = opened();
        let state = view.read(|view| view.state.clone());
        scrolled(&mut cx, 2_000, 1_990, 0.);
        state.splice(0..0, 20);
        state.remeasure_items(100..102);
        state.scroll_to_reveal_item(1_999);
        cx.app_mut().notify();
        cx.tick(vec![]);
        match cx.root() {
            wire::Node::List {
                item_count,
                commands,
                children,
                ..
            } => {
                assert_eq!(*item_count, 2_020);
                assert_eq!(commands.len(), 3);
                assert!(!children.is_empty());
            }
            other => panic!("expected list, got {other:?}"),
        }
        state.scroll_to(ListOffset {
            item_ix: 1_999,
            offset_in_item: px(3.),
        });
        cx.app_mut().notify();
        cx.tick(vec![]);
        assert!(
            cx.last_frame()
                .patches
                .iter()
                .any(|patch| matches!(patch, wire::Patch::Props { .. })),
            "same-shape state operations update by props patches"
        );
        cx.app_mut().notify();
        cx.tick(vec![]);
        let again = cx.last_frame();
        assert!(
            again.root.is_none() && again.patches.is_empty(),
            "commands the host obeyed by their revision are not sent again"
        );
    }

    fn list_in(node: &wire::Node) -> Option<&wire::Node> {
        match node {
            wire::Node::List { .. } => Some(node),
            node => node.children().iter().find_map(list_in),
        }
    }

    fn revision(cx: &TestAppContext) -> Option<u64> {
        list_in(cx.root()).map(|list| match list {
            wire::Node::List { revision, .. } => *revision,
            other => panic!("expected list, got {other:?}"),
        })
    }

    fn scrolled(cx: &mut TestAppContext, count: usize, item_ix: usize, offset_in_item: f32) {
        let Some(wire::Node::List { scroll_handler, .. }) = list_in(cx.root()) else {
            panic!("expected list")
        };
        let handler = scroll_handler.expect("settled scroll route");
        cx.tick(vec![wire::Event::ListScroll {
            handler,
            event: wire::ListScroll {
                visible_start: item_ix,
                visible_end: item_ix + 5,
                count,
                is_scrolled: true,
                is_following_tail: false,
                offset: wire::ListOffset {
                    item_ix,
                    offset_in_item,
                },
            },
        }]);
    }

    fn to(item_ix: usize, offset_in_item: f32) -> wire::ListCommand {
        wire::ListCommand::ScrollTo(wire::ListOffset {
            item_ix,
            offset_in_item,
        })
    }

    #[derive(Default, Serialize, Deserialize)]
    struct Placed {
        #[serde(skip)]
        state: ListState,
        #[serde(skip)]
        under: Option<&'static str>,
        beside: usize,
        is_whole: bool,
    }
    impl View for Placed {
        const NAME: &'static str = "Placed";
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Self {
                state: ListState::new(500, ListAlignment::Top, px(40.)),
                under: Some("wide"),
                beside: 0,
                is_whole: false,
            }
        }
    }
    impl Render for Placed {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let is_whole = self.is_whole;
            let sizing = match is_whole {
                true => ListSizingBehavior::Infer,
                false => ListSizingBehavior::Auto,
            };
            let listed = self.under.map(|under| {
                let state = self.state.clone();
                crate::memo(under, is_whole, move |_, _| {
                    let rows = list("rows", state.clone(), |index, _, _| {
                        div().child(index.to_string()).into_any_element()
                    });
                    div().id(under).child(rows.with_sizing_behavior(sizing))
                })
            });
            div()
                .id("page")
                .child(self.beside.to_string())
                .children(listed)
        }
    }

    fn placed() -> (TestAppContext, Entity<Placed>, ListState) {
        let mut cx = TestAppContext::new();
        let view = cx.open::<Placed>();
        cx.memo_checks(false);
        let state = view.read(|view| view.state.clone());
        (cx, view, state)
    }

    fn told(
        (cx, view): (&mut TestAppContext, &Entity<Placed>),
        moves: impl FnOnce(&mut Placed),
    ) -> Vec<wire::ListCommand> {
        let before = revision(cx);
        cx.update(view, |view, _, cx| {
            moves(view);
            cx.notify();
        });
        cx.tick(vec![]);
        if revision(cx) == before {
            return Vec::new();
        }
        match list_in(cx.root()) {
            Some(wire::Node::List { commands, .. }) => commands.clone(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn a_list_the_host_makes_anew_is_told_where_its_reader_stands() {
        use wire::ListCommand::{Reset, SetFollowMode, Splice};
        let (mut cx, view, state) = placed();
        let whole = |count, item_ix| {
            [
                Reset { count },
                SetFollowMode { tail: false },
                to(item_ix, 7.),
            ]
        };
        scrolled(&mut cx, 500, 120, 7.);
        let moved = told((&mut cx, &view), |view| view.under = Some("narrow"));
        assert_eq!(moved, whole(500, 120), "under another path");
        let unheard = told((&mut cx, &view), |view| view.state.splice(0..0, 20));
        assert_eq!(unheard, whole(520, 140), "before the host laid it there");
        scrolled(&mut cx, 520, 140, 7.);
        let page = Splice {
            start: 0,
            end: 0,
            count: 20,
        };
        let heard = told((&mut cx, &view), |view| view.state.splice(0..0, 20));
        assert_eq!(heard, [page], "once it did, what was done to it alone");
        scrolled(&mut cx, 540, 160, 7.);
        assert!(told((&mut cx, &view), |view| view.under = None).is_empty());
        state.splice(0..0, 10);
        let back = told((&mut cx, &view), |view| view.under = Some("narrow"));
        assert_eq!(back, whole(550, 170), "after a frame without it");
    }

    #[test]
    fn a_list_whose_view_hears_no_scroll_lets_go_of_the_rows_it_passed() {
        let (mut cx, _, state) = placed();
        let handler = match list_in(cx.root()) {
            Some(wire::Node::List {
                request_handler, ..
            }) => *request_handler,
            _ => panic!("expected list"),
        };
        let request = wire::ListRequest { start: 0, end: 64 };
        cx.tick(vec![wire::Event::ListRequest { handler, request }]);
        assert_eq!(state.0.inner.borrow().requested, 0..64);
        scrolled(&mut cx, 500, 40, 0.);
        let held = state.0.inner.borrow().requested.clone();
        assert_eq!(held, 40 - margin_rows(px(40.))..64);
    }

    #[test]
    fn what_a_list_was_asked_to_show_is_said_until_the_host_answers() {
        use wire::ListCommand::{Reset, ScrollToRevealItem, SetFollowMode, Splice};
        let (mut cx, view, _) = placed();
        let whole = |count, item_ix, shown| {
            [
                Reset { count },
                SetFollowMode { tail: false },
                to(item_ix, 7.),
                ScrollToRevealItem(shown),
            ]
        };
        scrolled(&mut cx, 500, 120, 7.);
        let asked = told((&mut cx, &view), |view| {
            view.under = Some("narrow");
            view.state.scroll_to_reveal_item(80);
        });
        assert_eq!(asked, whole(500, 120, 80));
        let unheard = told((&mut cx, &view), |view| view.state.splice(0..0, 1));
        assert_eq!(unheard, whole(501, 121, 81), "no scroll came since");
        scrolled(&mut cx, 501, 81, 0.);
        let heard = told((&mut cx, &view), |view| view.state.splice(0..0, 1));
        let row = Splice {
            start: 0,
            end: 0,
            count: 1,
        };
        assert_eq!(heard, [row]);
        let moved = told((&mut cx, &view), |view| view.under = Some("wide"));
        assert_eq!(moved.len(), 3, "it was shown once: {moved:?}");
    }

    #[test]
    fn a_list_in_a_subtree_kept_is_the_one_the_host_holds() {
        let (mut cx, view, _) = placed();
        scrolled(&mut cx, 500, 120, 7.);
        assert!(told((&mut cx, &view), |view| view.beside += 1).is_empty());
        let after = told((&mut cx, &view), |view| view.state.splice(0..0, 20));
        assert_eq!(after.len(), 1, "{after:?}");
    }

    #[test]
    fn a_list_made_anew_follows_its_end_or_stands_off_it_as_it_did() {
        use wire::ListCommand::{PauseFollowingTail, Reset, ScrollToEnd, SetFollowMode};
        let (mut cx, view, state) = placed();
        state.set_follow_mode(FollowMode::Tail);
        let (reset, tail) = (Reset { count: 500 }, SetFollowMode { tail: true });
        let follows = told((&mut cx, &view), |view| view.under = Some("narrow"));
        assert_eq!(follows, [reset.clone(), tail.clone()]);
        scrolled(&mut cx, 500, 120, 0.);
        let reads = told((&mut cx, &view), |view| view.under = Some("wide"));
        let stands_off = [reset.clone(), tail.clone(), PauseFollowingTail, to(120, 0.)];
        assert_eq!(reads, stands_off);
        let sent = told((&mut cx, &view), |view| {
            view.state.scroll_to_end();
            view.under = Some("narrow");
        });
        let shows_its_end = [reset, tail, PauseFollowingTail, to(500, 0.), ScrollToEnd];
        assert_eq!(sent, shows_its_end);
    }

    #[test]
    fn an_edit_moves_the_row_read_and_a_scroll_from_before_it_does_not() {
        let (mut cx, _, state) = placed();
        let top = || {
            let top = state.logical_scroll_top();
            (top.item_ix, f32::from(top.offset_in_item))
        };
        state.splice(0..0, 10);
        assert_eq!(top(), (0, 0.), "a list never scrolled rests at its start");
        scrolled(&mut cx, 510, 30, 7.);
        state.splice(0..0, 25);
        assert_eq!(top(), (55, 7.));
        scrolled(&mut cx, 510, 31, 2.);
        assert_eq!(top(), (55, 7.), "the host had not heard of the edit");
        state.splice(60..70, 0);
        assert_eq!(top(), (55, 7.));
        state.splice(50..58, 2);
        assert_eq!(top(), (50, 0.), "the edit took the row");
    }

    #[derive(Default, Serialize, Deserialize)]
    struct Shared {
        #[serde(skip)]
        state: ListState,
    }
    impl View for Shared {
        const NAME: &'static str = "Shared";
        fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
            Self {
                state: ListState::new(500, ListAlignment::Top, px(40.)),
            }
        }
    }
    impl Render for Shared {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let rows = |id: &'static str| {
                list(id, self.state.clone(), |index, _, _| {
                    div().child(index.to_string()).into_any_element()
                })
            };
            div().id("page").child(rows("first")).child(rows("second"))
        }
    }

    #[test]
    #[should_panic(
        expected = "one ListState drawn by two lists: [Name(\"page\"), Name(\"first\")] \
                    and [Name(\"page\"), Name(\"second\")]"
    )]
    fn one_state_drawn_by_two_lists_is_refused_naming_both() {
        TestAppContext::new().open::<Shared>();
    }
}
