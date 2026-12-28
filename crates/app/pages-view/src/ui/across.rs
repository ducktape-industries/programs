//! How a line of the page lies across its pane, by one rule at every width: its words in the middle, and
//! right of them the lane, which takes the margin, up to a side's width and never less than the mark
//! of its comments and the faces at work there need. The app lays it out, so no line is told how wide
//! the pane is.
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::page_lines::Line;
use crate::{Kit, Pages};

const FACES_ROOM: f32 = 72.;
const COMMENTER_STEP: f32 = 12.;
const AT_WORK_ROOM: f32 = 130.;
const GUTTER: Rems = design::rem(12.);

pub(crate) fn column_w(view: &Pages) -> f32 {
    match view.wide {
        true => 960.,
        false => 720.,
    }
}

fn left_of_the_words(touch: bool) -> Rems {
    match touch {
        true => space::BLOCK,
        false => space::XL,
    }
}

fn words_w(view: &Pages, k: &Kit) -> Rems {
    let column = design::rem(f64::from(column_w(view)));
    Rems(column.0 - 2. * left_of_the_words(k.ladder.touch).0)
}

pub(super) fn least_lane(mark: Option<Rems>, touch: bool) -> Rems {
    let margin = left_of_the_words(touch).0;
    let Some(mark) = mark else {
        return Rems(margin);
    };
    let margin_no_scroll_bar_keeps = match touch {
        true => margin,
        false => 0.,
    };
    Rems((GUTTER.0 + mark.0 + margin_no_scroll_bar_keeps).max(margin))
}

pub(super) fn margins_hold_faces(view: &Pages, cx: &App) -> bool {
    let least = column_w(view) + 2. * FACES_ROOM;
    super::measured(view, cx, move |pane| pane >= least)
}

fn margin_holds_past_the_faces(view: &Pages, commenters: usize, more: f32, cx: &App) -> bool {
    let faces = COMMENTER_STEP * commenters as f32;
    let least = column_w(view) + 2. * (FACES_ROOM + faces + more);
    super::measured(view, cx, move |pane| pane >= least)
}

pub(super) fn margin_holds_a_bubble(view: &Pages, commenters: usize, cx: &App) -> bool {
    margin_holds_past_the_faces(view, commenters, super::fresh::BUBBLE_W, cx)
}

pub(super) fn margin_holds_what_an_agent_does(view: &Pages, commenters: usize, cx: &App) -> bool {
    margin_holds_past_the_faces(view, commenters, AT_WORK_ROOM, cx)
}

/// The page's widths in rems, as the app lays its lines out: all there is across it, the most its
/// column takes of that, and what stands left of the words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Page {
    pub(crate) across: f32,
    pub(crate) column: f32,
    pub(crate) left: f32,
}

impl Page {
    pub(crate) fn words_beside(&self, least_lane: Rems) -> f32 {
        let margin = ((self.across - self.column) / 2.).clamp(0., design::widths::SIDE.0);
        let words_and_lane = self.across.min(self.column) + margin - self.left;
        (words_and_lane - least_lane.0).min(self.column - 2. * self.left)
    }
}

pub(super) fn of_the_page<T: PartialEq + Clone + 'static>(
    view: &Pages,
    cx: &App,
    of: impl Fn(Page) -> T + 'static,
) -> T {
    let column = design::rem(f64::from(column_w(view))).0;
    let left = left_of_the_words(cx.touch()).0;
    let drawn = f32::from(cx.rem_size()) / design::ROOT as f32;
    let kept_for_the_scroll_bar = f32::from(design::bar_room(cx.touch())) / drawn;
    super::measured(view, cx, move |pane| {
        let across = design::rem(f64::from(pane - kept_for_the_scroll_bar)).0;
        of(Page {
            across,
            column,
            left,
        })
    })
}

pub(super) fn column(view: &Pages, k: &Kit) -> Stateful<Div> {
    let column = design::rem(f64::from(column_w(view)));
    div()
        .id("pages-column")
        .min_w_0()
        .flex_1()
        .flex_basis(column)
        .max_w(Rems(column.0 + design::widths::SIDE.0))
        .pl(left_of_the_words(k.ladder.touch))
}

pub(super) fn in_the_column(line: Line, column: Stateful<Div>) -> Stateful<Div> {
    let left_margin = div().flex_1().max_w(design::widths::SIDE);
    div()
        .id(ElementId::Name(line.key().into()))
        .w_full()
        .flex()
        .justify_center()
        .child(left_margin)
        .child(column)
}

/// The marks beside a block or a line of a table, centred on the first line of its words.
pub(super) fn lane(id: ElementId, least: Rems, first_line: Rems) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_w(Rems(least.0 - GUTTER.0))
        .min_h(first_line)
        .ml(GUTTER)
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::XS)
}

pub(super) fn words_and_lane(
    view: &Pages,
    words: Stateful<Div>,
    (lane, least): (Option<Stateful<Div>>, Rems),
    k: &Kit,
) -> Div {
    let words = words.w(words_w(view, k)).min_w_0();
    let line = div().flex().items_start();
    match lane {
        Some(lane) => line.child(words).child(lane),
        None => line.child(words.mr(least)),
    }
}

pub(super) fn under_the_words(view: &Pages, k: &Kit) -> Div {
    let beside_words_with_no_mark = least_lane(None, k.ladder.touch);
    div()
        .w_full()
        .max_w(Rems(words_w(view, k).0 + beside_words_with_no_mark.0))
        .pr(beside_words_with_no_mark)
}
