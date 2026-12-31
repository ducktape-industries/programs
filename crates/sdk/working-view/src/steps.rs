//! What an agent did, drawn: its last steps with the one under way below them, the line a finished
//! story's steps fold into and the rows that line opens to. Each is a piece of its own, with no face,
//! name or answer, for a view to stand where it tells the story.
use view::design::{Ladder, Ring, space};
use view::prelude::*;
use view::{Div, ElementId, Stateful, Svg, relative};

use crate::story::{Did, Step, runs, totals};
use crate::{Doing, picture};

pub const LOG: Words = crate::sentences::open_full_log;
const ROWS: usize = 4;
const MARK: f64 = 16.;
const CHECK: f64 = 13.;
const RING: Ring = Ring {
    side: 12.,
    width: 1.8,
};
const MINUTE: u64 = 60_000;
const HOUR_IN_MINUTES: u64 = 60;

/// What stands before a step that came back well.
pub fn check(theme: &Theme) -> Svg {
    design::icon("check", design::rem(CHECK)).text_color(theme.success)
}

/// What stands before one that did not.
pub fn cross(theme: &Theme) -> Svg {
    design::icon("x", design::rem(CHECK)).text_color(theme.danger)
}

/// What goes round before one under way.
pub fn ring(theme: &Theme) -> Stateful<Div> {
    design::goes_round(RING, theme.highlight)
}

fn row(index: usize, mark: impl IntoElement, ladder: &Ladder) -> Stateful<Div> {
    let mark = div()
        .flex_none()
        .size(design::rem(MARK))
        .flex()
        .items_center()
        .justify_center()
        .child(mark);
    design::tall(div(), ladder.secondary.line_h(), ladder)
        .id(("step", index))
        .flex()
        .flex_none()
        .items_center()
        .gap(space::SM)
        .text_type(ladder.secondary)
        .child(mark)
}

fn words(words: String, ladder: &Ladder) -> Div {
    design::one_line(div().min_w_0(), ladder).child(words)
}

fn over(index: usize, did: &Did, just_now: bool, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let mark = div()
        .id("mark")
        .when(just_now, |mark| mark.motion(design::pops_in(0)))
        .child(check(theme));
    row(index, mark, ladder)
        .text_color(theme.muted)
        .child(words(did.words(), ladder))
}

pub fn under_way(
    steps: &[Step],
    doing: &Doing,
    since: Option<u64>,
    watched: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let did = runs(steps);
    let kind = doing.kind();
    let kind = kind.and_then(|kind| picture::of(kind, ladder.secondary.size, theme));
    let now = row(did.len(), ring(theme), ladder)
        .text_color(theme.highlight)
        .when(watched, |now| now.motion(design::arrives()))
        .children(kind)
        .child(words(design::capital(&doing.act()), ladder))
        .children(since.map(|then| {
            div()
                .text_color(theme.muted)
                .child(design::aged("elapsed", then, once_long))
        }));
    let last = did.len().saturating_sub(1);
    let drawn = |(index, did)| over(index, did, watched && index == last, theme, ladder);
    let first = did.len().saturating_sub(ROWS - 1);
    let rows = (did.len() - first + 1) as f32;
    let rolled_on = first > 0 && watched;
    let run = div()
        .id(("run", first))
        .relative()
        .top(relative(0.))
        .flex()
        .flex_col()
        .when(rolled_on, |run| {
            run.motion(design::rolls_from(1. / rows, 0))
        })
        .children(did.iter().enumerate().skip(first).map(drawn))
        .child(now);
    let shown = div().id("steps");
    if ladder.narrow {
        return shown.child(run);
    }
    shown
        .relative()
        .h(ladder.secondary.line_h() * rows)
        .overflow_hidden()
        .child(run)
}

/// The line the steps of a finished story fold into, saying `said`. The view makes it the press that
/// opens them, alone or with the words around it.
pub fn folded(
    id: impl Into<ElementId>,
    said: String,
    open: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let chevron = design::fold_mark(open, ladder.icon_row).text_color(theme.faint);
    let mark = div()
        .flex_none()
        .w(design::rem(MARK))
        .flex()
        .justify_center()
        .child(chevron);
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(space::SM)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(mark)
        .child(words(said, ladder))
}

/// What a finished story's steps were, each kind of step once.
pub fn all(steps: &[Step], theme: &Theme, ladder: &Ladder) -> Div {
    let did = totals(steps);
    let each = did.iter().enumerate();
    let each = each.map(|(index, did)| over(index, did, false, theme, ladder));
    div().flex().flex_col().children(each)
}

/// What opens the log a story's steps are from, in line with the words of those steps. The view
/// makes it a press.
pub fn log(id: impl Into<ElementId>, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let mark = div().flex_none().w(design::rem(MARK));
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(space::SM)
        .text_type(ladder.secondary)
        .text_color(theme.accent)
        .child(mark)
        .child(words(LOG.to_owned(), ladder))
}

/// How many steps were taken and how long it `took` (ms), as the line they fold into says it.
pub fn said(taken: u64, took: Option<u64>) -> String {
    let steps = say!(steps, taken);
    match took {
        Some(took) => say!(steps_in_took, steps, took = lasted(took)),
        None => steps,
    }
}

/// Nothing while a step is a short one, whose seconds would only flicker by.
fn once_long(now: u64, then: u64) -> String {
    match now.saturating_sub(then) < MINUTE {
        true => String::new(),
        false => elapsed(now, then),
    }
}

/// How long it has been since `then`: in seconds, then as a finished story says it.
pub fn elapsed(now: u64, then: u64) -> String {
    let age = now.saturating_sub(then);
    match age < MINUTE {
        true => design::ago(now, then),
        false => lasted(age),
    }
}

/// How long something took (ms), in minutes and then in hours.
fn lasted(took: u64) -> String {
    let minutes = ((took + MINUTE / 2) / MINUTE).max(1);
    match minutes < HOUR_IN_MINUTES {
        true => say!(minutes, minutes),
        false => {
            let hours = (minutes + HOUR_IN_MINUTES / 2) / HOUR_IN_MINUTES;
            say!(hours, hours)
        }
    }
}

#[cfg(test)]
mod tests;
