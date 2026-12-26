//! What each row of a list showed last and what it moved to, so a mark plays once on the row that
//! moved and never on one first shown. `lit` is that mark: a ground and words in a tone that clear.
//! A card whose line changes takes `wash_under_its_words` and `turned_over` (`link_card`).
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;

use super::motion::comes_from;
use crate::motion::{Motion, Pose};
use crate::prelude::*;
use crate::wire::{Curve, Timing};
use crate::{Div, Stateful, slots};
use gpui::StyleRefinement;

const LIT_GROUND: f32 = 0.2;

pub const LIT: Timing = Timing {
    duration_ms: 1100,
    delay_ms: 0,
    curve: a_step_a_shade(LIT_GROUND),
};

pub const fn a_step_a_shade(ground: f32) -> Curve {
    Curve {
        bezier: None,
        spring_damping: None,
        steps: Some((ground * u8::MAX as f32) as u32),
    }
}

/// A row's newest move: what it showed before, and how many times it has moved on screen.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Moved<Shown> {
    pub from: Shown,
    pub times: u64,
}

/// The render a row was last asked for in, and the lowering in it that asked.
#[derive(Clone, Copy)]
struct Drawn {
    render: u64,
    by: u64,
}

impl Drawn {
    fn is_just_before(self, now: Drawn) -> bool {
        now.render - self.render <= 1
    }
}

struct Row<Shown> {
    drawn: Drawn,
    shown: Shown,
    moved: Option<Moved<Shown>>,
}

struct Seen<Id, Shown> {
    render: u64,
    rows: HashMap<Id, Row<Shown>>,
}

/// What each row showed last, asked for its move in every render that draws it. A row is seen while
/// the lowering that asked for it last stands, whichever part asks for it next.
pub struct Moves<Id, Shown>(RefCell<Seen<Id, Shown>>);

impl<Id, Shown> Default for Moves<Id, Shown> {
    fn default() -> Self {
        Self(RefCell::new(Seen {
            render: 0,
            rows: HashMap::new(),
        }))
    }
}

impl<Id: Clone + Eq + Hash, Shown: Clone + PartialEq> Moves<Id, Shown> {
    pub fn row(&self, id: Id, shown: Shown, cx: &App) -> Option<Moved<Shown>> {
        let slots = &cx.inner.slots;
        let still = cx.render_now().still;
        let drawn = Drawn {
            render: cx.renders(),
            by: slots::journal(slots),
        };
        let is_seen = |last: Drawn| {
            let stood = last.is_just_before(drawn) || slots::stands(slots, last.by);
            stood & !still
        };
        self.row_in(drawn, is_seen, id, shown)
    }

    pub fn of(
        &self,
        rows: impl IntoIterator<Item = (Id, Shown)>,
        cx: &App,
    ) -> HashMap<Id, Moved<Shown>> {
        let moved = |(id, shown): (Id, Shown)| Some((id.clone(), self.row(id, shown, cx)?));
        rows.into_iter().filter_map(moved).collect()
    }

    fn row_in(
        &self,
        drawn: Drawn,
        is_seen: impl Fn(Drawn) -> bool,
        id: Id,
        shown: Shown,
    ) -> Option<Moved<Shown>> {
        let mut seen = self.0.borrow_mut();
        if seen.render != drawn.render {
            seen.render = drawn.render;
            seen.rows.retain(|_, row| is_seen(row.drawn));
        }
        let moved = match seen.rows.remove(&id) {
            Some(row) if row.shown != shown => Some(Moved {
                from: row.shown,
                times: row.moved.map_or(0, |moved| moved.times) + 1,
            }),
            Some(row) => row.moved,
            None => None,
        };
        let row = Row {
            drawn,
            shown,
            moved: moved.clone(),
        };
        seen.rows.insert(id, row);
        moved
    }
}

pub fn clears_from(lit: StyleRefinement, timing: Timing) -> Motion {
    let lit = Pose {
        style: Some(lit),
        ..Default::default()
    };
    comes_from(lit, timing)
}

pub fn lit(
    plate: Div,
    mark_and_move: impl Into<ElementId>,
    tone: Hsla,
    words: Hsla,
    timing: Timing,
) -> Stateful<Div> {
    let lit = StyleRefinement::default()
        .bg(tone.opacity(LIT_GROUND))
        .text_color(tone);
    plate
        .id(mark_and_move)
        .bg(tone.opacity(0.))
        .text_color(words)
        .motion(clears_from(lit, timing))
}

const WASH: f32 = 0.13;
const TURNED_BY: f32 = 9.;

const WASHES: Timing = Timing {
    duration_ms: 1400,
    delay_ms: 0,
    curve: a_step_a_shade(WASH),
};

const fn half_a_turn(delay_ms: u32, bezier: [f32; 4]) -> Timing {
    Timing {
        duration_ms: 170,
        delay_ms,
        curve: Curve {
            bezier: Some(bezier),
            spring_damping: None,
            steps: None,
        },
    }
}

const LEAVES: Timing = half_a_turn(0, [0.4, 0.0, 1.0, 1.0]);
const COMES: Timing = half_a_turn(170, [0.0, 0.0, 0.2, 1.0]);

pub(super) fn wash_under_its_words(times: u64, tone: Hsla) -> Stateful<Div> {
    let lit = StyleRefinement::default().bg(tone.opacity(WASH));
    div()
        .id(ElementId::Name(format!("washed-{times}").into()))
        .absolute()
        .inset_0()
        .bg(tone.opacity(0.))
        .motion(clears_from(lit, WASHES))
}

pub(super) fn turned_over(was: AnyElement, now: AnyElement, times: u64) -> AnyElement {
    let stood = StyleRefinement::default().top(px(0.)).opacity(1.);
    let leaves = div()
        .id(ElementId::Name(format!("was-{times}").into()))
        .absolute()
        .top(px(-TURNED_BY))
        .left_0()
        .right_0()
        .opacity(0.)
        .motion(clears_from(stood, LEAVES))
        .child(was);
    let below = Pose {
        style: Some(StyleRefinement::default().opacity(0.)),
        translate: Some([0., TURNED_BY]),
        ..Default::default()
    };
    let comes = div()
        .id(ElementId::Name(format!("now-{times}").into()))
        .w_full()
        .min_w_0()
        .motion(comes_from(below, COMES))
        .child(now);
    div()
        .relative()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .child(leaves)
        .child(comes)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moved(moves: &Moves<u8, u32>, render: u64, rows: &[(u8, u32)]) -> Vec<(u8, u32, u64)> {
        let moved = |(id, shown): &(u8, u32)| {
            let drawn = Drawn { render, by: 0 };
            let is_seen = |last: Drawn| last.is_just_before(drawn);
            let moved = moves.row_in(drawn, is_seen, *id, *shown)?;
            Some((*id, moved.from, moved.times))
        };
        rows.iter().filter_map(moved).collect()
    }

    #[test]
    fn a_row_first_shown_has_not_moved_and_a_later_value_has() {
        let moves = Moves::default();
        assert_eq!(moved(&moves, 4, &[(1, 10), (2, 20)]), []);
        assert_eq!(moved(&moves, 5, &[(1, 12), (2, 20), (3, 5)]), [(1, 10, 1)]);
        assert_eq!(moved(&moves, 6, &[(1, 9), (2, 20), (3, 5)]), [(1, 12, 2)]);
    }

    #[test]
    fn a_move_stays_with_its_row_until_the_next_and_asking_twice_changes_nothing() {
        let moves = Moves::default();
        moved(&moves, 1, &[(1, 10)]);
        assert_eq!(moved(&moves, 2, &[(1, 11)]), [(1, 10, 1)]);
        assert_eq!(moved(&moves, 2, &[(1, 11)]), [(1, 10, 1)]);
        assert_eq!(moved(&moves, 3, &[(1, 11)]), [(1, 10, 1)]);
    }

    #[test]
    fn a_list_shown_again_or_a_row_that_left_starts_afresh() {
        let moves = Moves::default();
        moved(&moves, 1, &[(1, 10)]);
        assert_eq!(moved(&moves, 3, &[(1, 11)]), [], "render 2 drew no list");
        moved(&moves, 4, &[]);
        assert_eq!(moved(&moves, 5, &[(1, 12)]), []);
    }

    #[test]
    fn a_row_off_the_screen_starts_afresh_while_the_ones_beside_it_go_on() {
        let moves = Moves::default();
        moved(&moves, 1, &[(1, 10), (2, 20)]);
        assert_eq!(moved(&moves, 2, &[(2, 21)]), [(2, 20, 1)]);
        assert_eq!(moved(&moves, 3, &[(1, 11), (2, 21)]), [(2, 20, 1)]);
    }
}
