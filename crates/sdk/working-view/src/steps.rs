//! What an agent did, drawn: its last steps with the one under way below them, the line a finished
//! story's steps fold into and the rows that line opens to. Each is a piece of its own, with no face,
//! name or answer, for a view to stand where it tells the story.
use view::design::{Ladder, Ring, space};
use view::prelude::*;
use view::{Div, ElementId, Stateful, relative};

use crate::story::{Did, Step, runs, taken, totals};
use crate::{Doing, picture};

pub const LOG: &str = "Open the full log";
const ROWS: usize = 4;
const MARK: f64 = 16.;
const CHECK: f64 = 13.;
const RING: Ring = Ring {
    side: 12.,
    width: 1.8,
};
const MINUTE: u64 = 60_000;
const HOUR_IN_MINUTES: u64 = 60;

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
    let check = design::icon("check", design::rem(CHECK)).text_color(theme.success);
    let mark = div()
        .id("mark")
        .when(just_now, |mark| mark.motion(design::pops_in(0)))
        .child(check);
    row(index, mark, ladder)
        .text_color(theme.muted)
        .child(words(did.words(), ladder))
}

fn first(did: &[Did], open: bool) -> usize {
    match open {
        true => 0,
        false => did.len().saturating_sub(ROWS - 1),
    }
}

pub fn under_way_said(steps: &[Step], doing: &Doing, open: bool) -> Vec<String> {
    let did = runs(steps);
    let shown = did.iter().skip(first(&did, open)).map(Did::words);
    shown.chain([format!("Now: {}", doing.act())]).collect()
}

/// The steps of an agent at work and what it is `doing` below them: the last few, or every one where
/// `open`. `watched` says the reader saw it a step earlier, and it moves on from there.
pub fn under_way(
    steps: &[Step],
    doing: &Doing,
    watched: bool,
    open: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let did = runs(steps);
    let kind = doing.kind();
    let kind = kind.and_then(|kind| picture::of(kind, ladder.secondary.size, theme));
    let now = row(did.len(), design::goes_round(RING, theme.agent), ladder)
        .text_color(theme.agent)
        .when(watched, |now| now.motion(design::arrives()))
        .children(kind)
        .child(words(design::capital(&doing.act()), ladder));
    let last = did.len().saturating_sub(1);
    let drawn = |(index, did)| over(index, did, watched && index == last, theme, ladder);
    let shown = div().id("steps");
    if open {
        let each = did.iter().enumerate().map(drawn);
        return shown.flex().flex_col().children(each).child(now);
    }
    let first = first(&did, open);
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

/// How many of `steps` were taken and how long it `took` (ms), as the line they fold into says it.
pub fn said(steps: &[Step], took: Option<u64>) -> String {
    let steps = design::plural(taken(steps), "step", "steps");
    match took {
        Some(took) => format!("{steps} in {}", lasted(took)),
        None => steps,
    }
}

/// How long something took (ms), in minutes and then in hours.
pub fn lasted(took: u64) -> String {
    let minutes = ((took + MINUTE / 2) / MINUTE).max(1);
    match minutes < HOUR_IN_MINUTES {
        true => design::plural(minutes, "minute", "minutes"),
        false => {
            let hours = (minutes + HOUR_IN_MINUTES / 2) / HOUR_IN_MINUTES;
            design::plural(hours, "hour", "hours")
        }
    }
}

#[cfg(test)]
mod tests;
