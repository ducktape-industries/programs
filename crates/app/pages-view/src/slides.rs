//! How lines of the page's list get to new places. The app slides what moves within one line of a
//! list and never the lines, so lines that change places wait until the app has told how high they
//! are, are drawn as far back as they moved, and are let go in the drawing after.
use std::collections::BTreeMap;
use std::ops::Range;

use view::motion::Motion;
use view::prelude::*;

use crate::page_lines::{Line, splice};

const DRAWINGS_TO_START: u8 = 2;

/// Lines that change places: the first `front` of `lines` go behind the rest of them.
#[derive(Clone, Debug, PartialEq)]
struct Turn {
    lines: Range<usize>,
    front: usize,
}

impl Turn {
    fn of(was: &[Line], now: &[Line]) -> Option<Self> {
        let (start, taken, put) = splice(was, now);
        let (was, now) = (&was[start..start + taken], &now[start..start + put]);
        let front = was.iter().position(|line| now.first() == Some(line))?;
        let has_turned = was.len() == now.len()
            && was[front..] == now[..taken - front]
            && was[..front] == now[taken - front..];
        has_turned.then_some(Self {
            lines: start..start + taken,
            front,
        })
    }

    fn front(&self) -> Range<usize> {
        self.lines.start..self.lines.start + self.front
    }

    fn back(&self) -> Range<usize> {
        self.lines.start + self.front..self.lines.end
    }

    fn splice(&self, state: &ListState) {
        let (front, back) = (self.front(), self.back());
        let (fewer, put_at) = match front.len() <= back.len() {
            true => (front.clone(), self.lines.end - front.len()),
            false => (back, self.lines.start),
        };
        let count = fewer.len();
        state.splice(fewer, 0);
        state.splice(put_at..put_at, count);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spot {
    Line(usize),
    Paper,
}

type Place = Bounds<Pixels>;

#[derive(Default)]
enum Phase {
    #[default]
    Over,
    Measured {
        turn: Turn,
        sinking: Vec<Line>,
        places: BTreeMap<usize, Option<Place>>,
    },
    SetBack {
        turn: Turn,
        front: Option<Pixels>,
        back: Pixels,
    },
    LetGo {
        within: Option<Line>,
        drawings: u8,
    },
}

/// Lines whose new place is out of view, drawn over the paper on their way out of it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Leaving {
    pub(crate) lines: Vec<Line>,
    pub(crate) way: Pixels,
    height: Pixels,
}

/// How a line of the list is drawn while lines of the page change places.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Placing {
    pub(crate) below: Option<Pixels>,
    /// Whether a line held to its place is let go to the next one.
    pub(crate) lets_go: Option<bool>,
    pub(crate) asked: Option<u64>,
}

/// How what may change its place moves to it: at the slow pace of a finished line once it is let go.
pub(crate) fn motion(lets_go: bool) -> Motion {
    match lets_go {
        true => design::sinks(),
        false => design::stands(),
    }
}

/// The slide under way, and what the app is asked for it.
#[derive(Default)]
pub(crate) struct Slides {
    phase: Phase,
    asked: u64,
    held: Range<usize>,
    leaving: Vec<Leaving>,
    seen: Range<usize>,
    top: ListOffset,
}

impl Slides {
    pub(crate) fn begin(&mut self, ticked: Line, was: &[Line], now: &[Line]) {
        self.phase = Phase::Over;
        let taken_back = self.taken_back(ticked);
        let stood = was.iter().position(|line| *line == ticked);
        let Some((stood, turn)) = stood.zip(Turn::of(was, now)) else {
            return;
        };
        let (front, back) = (turn.front(), turn.back());
        let sinks = front.contains(&stood);
        let left = taken_back.filter(|left| !sinks && left.lines == was[back.clone()]);
        if let Some(left) = left {
            return self.set_back(turn, Some(-left.height), px(0.));
        }
        let own = match sinks {
            true => front.clone(),
            false => back.clone(),
        };
        let is_seen = |line: usize| self.seen.contains(&line);
        if ![front.start, own.start, own.end - 1]
            .into_iter()
            .all(is_seen)
        {
            return;
        }
        let measured = [front.start, front.end - 1, back.end - 1];
        self.ask(Phase::Measured {
            sinking: match sinks {
                true => was[front].to_vec(),
                false => Vec::new(),
            },
            places: measured.map(|line| (line, None)).into(),
            turn,
        });
    }

    pub(crate) fn begin_within(&mut self, line: Line) {
        self.ask(Phase::LetGo {
            within: Some(line),
            drawings: DRAWINGS_TO_START,
        });
    }

    fn ask(&mut self, phase: Phase) {
        self.asked += 1;
        self.phase = phase;
    }

    fn taken_back(&mut self, ticked: Line) -> Option<Leaving> {
        let left = (self.leaving.iter()).position(|left| left.lines.contains(&ticked))?;
        Some(self.leaving.remove(left))
    }

    fn set_back(&mut self, turn: Turn, front: Option<Pixels>, back: Pixels) {
        let another_view_below = self.seen.end + self.seen.len();
        let lines = turn.lines.start..turn.lines.end.min(another_view_below);
        self.held = match self.held.is_empty() {
            true => lines,
            false => self.held.start.min(lines.start)..self.held.end.max(lines.end),
        };
        self.ask(Phase::SetBack { turn, front, back });
    }

    pub(crate) fn splice(&mut self, state: &ListState, was: &[Line], now: &[Line]) -> bool {
        let turn = Turn::of(was, now);
        let is_awaited = |awaited: &Turn| turn.as_ref() == Some(awaited);
        let slides = match &self.phase {
            Phase::Measured { turn: awaited, .. } if is_awaited(awaited) => return false,
            Phase::SetBack { turn: awaited, .. } => is_awaited(awaited),
            Phase::Over | Phase::Measured { .. } | Phase::LetGo { .. } => false,
        };
        let moves_for_anything_else = was != now && !slides;
        if moves_for_anything_else {
            self.phase = Phase::Over;
            self.held = 0..0;
        }
        match turn {
            Some(turn) => {
                turn.splice(state);
                let turns_the_top_line = turn.lines.start == self.top.item_ix;
                if slides & turns_the_top_line {
                    state.scroll_to(self.top);
                }
            }
            None => {
                let (at, taken, put) = splice(was, now);
                if (taken > 0) | (put > 0) {
                    state.splice(at..at + taken, put);
                }
            }
        }
        true
    }

    pub(crate) fn told(&mut self, asked: u64, spot: Spot, place: Place) -> bool {
        if asked != self.asked {
            return false;
        }
        if let Spot::Line(line) = spot {
            if let Phase::Measured { places, .. } = &mut self.phase {
                places.entry(line).and_modify(|told| *told = Some(place));
            }
            return false;
        }
        match std::mem::take(&mut self.phase) {
            Phase::Over => return false,
            Phase::Measured {
                turn,
                sinking,
                places,
            } => self.measured(turn, sinking, &places, place),
            Phase::SetBack { .. } => self.ask(Phase::LetGo {
                within: None,
                drawings: DRAWINGS_TO_START,
            }),
            Phase::LetGo { within, drawings } if drawings > 1 => self.ask(Phase::LetGo {
                within,
                drawings: drawings - 1,
            }),
            Phase::LetGo { .. } => {}
        }
        true
    }

    fn measured(
        &mut self,
        turn: Turn,
        sinking: Vec<Line>,
        places: &BTreeMap<usize, Option<Place>>,
        paper: Place,
    ) {
        let place = |line: usize| places.get(&line).copied().flatten();
        let front = turn.front();
        let Some((first, last)) = place(front.start).zip(place(front.end - 1)) else {
            return;
        };
        let height = last.bottom() - first.top();
        let way = place(turn.lines.end - 1).map(|end| end.bottom() - last.bottom());
        let lands_in_view = way.filter(|way| first.top() + *way < paper.bottom());
        let sinks_out_of_view = !sinking.is_empty() && lands_in_view.is_none();
        if sinks_out_of_view {
            self.leaving.push(Leaving {
                lines: sinking,
                way: paper.bottom() - first.top(),
                height,
            });
        }
        self.set_back(turn, lands_in_view.map(|way| -way), height);
    }

    pub(crate) fn is_scrolled(&mut self, seen: Range<usize>, top: ListOffset) -> bool {
        self.seen = seen;
        std::mem::replace(&mut self.top, top) != top
    }

    pub(crate) fn stop(&mut self) -> bool {
        let stopped = Self {
            asked: self.asked,
            seen: self.seen.clone(),
            top: self.top,
            ..Default::default()
        };
        let was = std::mem::replace(self, stopped);
        !matches!(was.phase, Phase::Over) || !was.held.is_empty() || !was.leaving.is_empty()
    }

    pub(crate) fn placing(&self, line: usize) -> Placing {
        let is_held = self.held.contains(&line);
        let below = match &self.phase {
            Phase::SetBack { turn, front, back } if is_held && turn.lines.contains(&line) => {
                match line < turn.lines.start + turn.back().len() {
                    true => Some(*back),
                    false => *front,
                }
            }
            _ => None,
        };
        let is_asked =
            matches!(&self.phase, Phase::Measured { places, .. } if places.contains_key(&line));
        Placing {
            below,
            lets_go: is_held.then_some(matches!(self.phase, Phase::LetGo { within: None, .. })),
            asked: is_asked.then_some(self.asked),
        }
    }

    /// The lines drawn another way than they stand, by their number in the list.
    pub(crate) fn placed(&self) -> impl Iterator<Item = (usize, Placing)> + '_ {
        let asked = match &self.phase {
            Phase::Measured { places, .. } => Some(places.keys().copied()),
            Phase::Over | Phase::SetBack { .. } | Phase::LetGo { .. } => None,
        };
        let asked = asked.into_iter().flatten();
        let asked = asked.filter(move |line| !self.held.contains(line));
        let lines = self.held.clone().chain(asked);
        lines.map(move |line| (line, self.placing(line)))
    }

    pub(crate) fn asks_the_paper(&self) -> Option<u64> {
        (!matches!(self.phase, Phase::Over)).then_some(self.asked)
    }

    /// The line with blocks inside it that go to their places now.
    pub(crate) fn within(&self) -> Option<Line> {
        match self.phase {
            Phase::LetGo { within, .. } => within,
            Phase::Over | Phase::Measured { .. } | Phase::SetBack { .. } => None,
        }
    }

    pub(crate) fn leaving(&self) -> &[Leaving] {
        &self.leaving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HIGH: f32 = 40.;

    /// A page as the app draws it: lines `HIGH` each, `shown` of them in view.
    struct Page {
        slides: Slides,
        state: ListState,
        drawn: Vec<Line>,
        shown: Range<usize>,
    }

    fn lines(ids: &[u64]) -> Vec<Line> {
        ids.iter().map(|id| Line::Block(*id)).collect()
    }

    impl Page {
        fn of(ids: &[u64], shown: Range<usize>, offset: f32) -> Self {
            let drawn = lines(ids);
            let mut slides = Slides::default();
            let top = ListOffset {
                item_ix: shown.start,
                offset_in_item: px(offset),
            };
            slides.is_scrolled(shown.clone(), top);
            let state = ListState::new(drawn.len(), ListAlignment::Top, px(0.));
            state.scroll_to(top);
            Self {
                slides,
                state,
                drawn,
                shown,
            }
        }

        fn ticks(&mut self, ticked: u64, now: &[u64]) {
            let now = lines(now);
            self.slides.begin(Line::Block(ticked), &self.drawn, &now);
            self.lays(&now);
        }

        fn lays(&mut self, now: &[Line]) {
            if self.slides.splice(&self.state, &self.drawn, now) {
                self.drawn = now.to_vec();
            }
        }

        fn is_drawn(&mut self, now: &[u64]) {
            let top = f32::from(self.state.logical_scroll_top().offset_in_item);
            let place = |y: f32, height: f32| Bounds {
                origin: view::Point {
                    x: px(0.),
                    y: px(y),
                },
                size: Size {
                    width: px(700.),
                    height: px(height),
                },
            };
            for (at, line) in self.shown.clone().enumerate() {
                if let Some(asked) = self.slides.placing(line).asked {
                    let place = place(HIGH * at as f32 - top, HIGH);
                    assert!(!self.slides.told(asked, Spot::Line(line), place));
                }
            }
            let Some(asked) = self.slides.asks_the_paper() else {
                return;
            };
            let paper = place(0., HIGH * self.shown.len() as f32 - top);
            assert!(self.slides.told(asked, Spot::Paper, paper));
            self.lays(&lines(now));
        }

        fn below(&self) -> Vec<Option<f32>> {
            let below = |line| self.slides.placing(line).below.map(f32::from);
            (0..self.drawn.len()).map(below).collect()
        }

        fn slides(&self) -> Vec<bool> {
            let slides = |line| {
                let lets_go = self.slides.placing(line).lets_go;
                lets_go.is_some_and(|lets_go| motion(lets_go).moves.is_some())
            };
            (0..self.drawn.len()).map(slides).collect()
        }

        fn held(&self) -> usize {
            let held = |line: &usize| self.slides.placing(*line).lets_go.is_some();
            (0..self.drawn.len()).filter(held).count()
        }
    }

    #[test]
    fn a_line_that_sinks_waits_to_be_measured_is_set_back_and_is_let_go_for_as_long_as_it_takes() {
        let mut page = Page::of(&[1, 2, 3, 4], 0..4, 0.);
        let now = [1, 3, 4, 2];
        page.ticks(2, &now);
        assert_eq!(
            page.drawn,
            lines(&[1, 2, 3, 4]),
            "its place is not known yet"
        );
        page.is_drawn(&now);
        assert_eq!(page.drawn, lines(&now));
        assert_eq!(page.below(), [None, Some(40.), Some(40.), Some(-80.)]);
        assert_eq!(page.slides(), [false; 4], "it is not to slide back there");
        for _ in 0..DRAWINGS_TO_START {
            page.is_drawn(&now);
            assert_eq!(page.below(), [None; 4]);
            assert_eq!(page.slides(), [false, true, true, true]);
        }
        page.is_drawn(&now);
        assert_eq!(page.slides(), [false; 4], "a narrower pane plays no slide");
        assert_eq!(page.held(), 3, "what goes on is not cut");
        assert_eq!(page.slides.asks_the_paper(), None);
        assert!(page.slides.stop() && page.held() == 0);
        assert!(!page.slides.stop(), "nothing is left to stop");
    }

    #[test]
    fn a_line_that_is_not_done_after_all_goes_back_the_way_it_came() {
        let mut page = Page::of(&[1, 3, 4, 2], 0..4, 0.);
        let now = [1, 2, 3, 4];
        page.ticks(2, &now);
        page.is_drawn(&now);
        assert_eq!(page.below(), [None, Some(80.), Some(-40.), Some(-40.)]);
    }

    #[test]
    fn a_line_whose_new_place_is_out_of_view_leaves_over_the_paper_until_it_is_taken_back() {
        let ids: Vec<u64> = (1..200).collect();
        let mut page = Page::of(&ids, 0..5, 0.);
        let sunk: Vec<u64> = [1].into_iter().chain(3..200).chain([2]).collect();
        page.ticks(2, &sunk);
        page.is_drawn(&sunk);
        let [left] = page.slides.leaving() else {
            panic!("one line leaves");
        };
        assert_eq!(left.lines, lines(&[2]));
        assert_eq!(
            f32::from(left.way),
            160.,
            "from its place to the paper's end"
        );
        let below = page.below();
        assert_eq!(
            below[..6],
            [None, Some(40.), Some(40.), Some(40.), Some(40.), Some(40.)]
        );
        assert_eq!(page.held(), 9, "a line far out of view is left alone");
        page.is_drawn(&sunk);
        page.ticks(2, &ids);
        assert!(page.slides.leaving().is_empty());
        assert_eq!(page.drawn, lines(&ids), "how high it is, is known");
        assert_eq!(page.below()[..4], [None, Some(0.), Some(-40.), Some(-40.)]);
    }

    #[test]
    fn a_line_above_the_view_changes_places_at_once() {
        let ids: Vec<u64> = (1..60).collect();
        let mut page = Page::of(&ids, 20..25, 10.);
        let sunk: Vec<u64> = [1].into_iter().chain(3..60).chain([2]).collect();
        page.ticks(2, &sunk);
        assert_eq!(page.drawn, lines(&sunk));
        assert_eq!(page.held(), 0);
        assert_eq!(page.slides.asks_the_paper(), None);
        let turn = Turn::of(&lines(&ids), &lines(&sunk)).expect("one line went");
        assert_eq!((turn.lines, turn.front), (1..59, 1));
    }

    #[test]
    fn the_paper_stays_where_it_was_scrolled_to_when_its_first_line_sinks() {
        let mut page = Page::of(&[1, 2, 3, 4], 1..4, 15.);
        let now = [1, 3, 4, 2];
        page.ticks(2, &now);
        page.is_drawn(&now);
        let top = page.state.logical_scroll_top();
        assert_eq!((top.item_ix, f32::from(top.offset_in_item)), (1, 15.));
        assert_eq!(page.below(), [None, Some(40.), Some(40.), Some(-80.)]);
        assert!(!page.slides.is_scrolled(1..4, top));
    }

    #[test]
    fn lines_that_move_for_anything_else_end_the_slide_and_a_scroll_does() {
        let mut page = Page::of(&[1, 2, 3, 4], 0..4, 0.);
        page.ticks(2, &[1, 3, 4, 2]);
        page.lays(&lines(&[1, 9, 2, 3, 4]));
        assert_eq!(page.drawn, lines(&[1, 9, 2, 3, 4]), "nothing waits");
        assert_eq!(page.slides.asks_the_paper(), None);
        page.ticks(9, &[1, 2, 3, 4, 9]);
        page.is_drawn(&[1, 2, 3, 4, 9]);
        assert!(page.held() > 0);
        page.lays(&lines(&[1, 2, 3, 4]));
        assert_eq!(page.held(), 0);
        let scrolled = ListOffset {
            item_ix: 0,
            offset_in_item: px(3.),
        };
        assert!(page.slides.is_scrolled(0..4, scrolled));
    }

    #[test]
    fn an_answer_to_an_earlier_question_is_none() {
        let mut page = Page::of(&[1, 2, 3], 0..3, 0.);
        page.ticks(2, &[1, 3, 2]);
        let asked = page.slides.asks_the_paper().expect("where its lines stand");
        page.ticks(2, &[1, 3, 2]);
        assert!(!page.slides.told(asked, Spot::Paper, Bounds::default()));
        assert_eq!(page.drawn, lines(&[1, 2, 3]));
    }

    #[test]
    fn rows_of_one_line_are_let_go_as_they_move() {
        let mut slides = Slides::default();
        slides.begin_within(Line::Block(7));
        for _ in 0..DRAWINGS_TO_START {
            assert_eq!(slides.within(), Some(Line::Block(7)));
            let asked = slides.asks_the_paper().expect("whether it was drawn");
            assert!(slides.told(asked, Spot::Paper, Bounds::default()));
        }
        assert_eq!(slides.within(), None);
    }
}
