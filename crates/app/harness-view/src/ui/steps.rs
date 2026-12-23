//! What was done for an ask: while the agent is at it, its last steps with the one under way below
//! them; once it is over, one line that opens to every step.
use view::design::{Ladder, Ring, space};
use view::prelude::*;
use view::{Div, Stateful, relative};

use crate::entries::{Did, Entry};

const ROWS: usize = 4;
const MARK: f64 = 16.;
const CHECK: f64 = 13.;
const RING: Ring = Ring {
    side: 12.,
    width: 1.8,
};
const MINUTE: u64 = 60_000;
const HOUR_IN_MINUTES: u64 = 60;

/// How far an ask had got when it was last drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Went {
    pub steps: usize,
    pub live: bool,
}

fn row(index: usize, mark: impl IntoElement, words: String, ladder: &Ladder) -> Stateful<Div> {
    let mark = div()
        .flex_none()
        .size(design::rem(MARK))
        .flex()
        .items_center()
        .justify_center()
        .child(mark);
    div()
        .id(("step", index))
        .flex()
        .flex_none()
        .items_center()
        .gap(space::SM)
        .h(ladder.secondary.line_h())
        .text_type(ladder.secondary)
        .child(mark)
        .child(div().min_w_0().truncate().child(words))
}

fn over(index: usize, did: &Did, just_now: bool, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let (glyph, tone) = match did.step.refused {
        Some(_) => ("x", theme.danger),
        None => ("check", theme.success),
    };
    let glyph = design::icon(glyph, design::rem(CHECK)).text_color(tone);
    let mark = div()
        .id("mark")
        .when(just_now, |mark| mark.motion(design::pops_in(0)))
        .child(glyph);
    row(index, mark, did.words(), ladder).text_color(theme.muted)
}

fn whole(index: usize, did: &Did, theme: &Theme, ladder: &Ladder) -> Div {
    let reason = did.step.refused.as_ref().map(|reason| {
        div()
            .pl(design::rem(MARK) + space::SM)
            .text_type(ladder.caption)
            .text_color(theme.danger)
            .child(reason.clone())
    });
    div()
        .flex()
        .flex_col()
        .child(over(index, did, false, theme, ladder))
        .children(reason)
}

pub(super) fn under_way(
    entry: &Entry,
    now: String,
    watched: bool,
    open: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let did = entry.did(true);
    let now = row(
        did.len(),
        design::goes_round(RING, theme.agent),
        now,
        ladder,
    );
    let now = now
        .text_color(theme.agent)
        .when(watched, |now| now.motion(design::arrives()));
    let steps = div().id("steps");
    if open {
        let each = did.iter().enumerate();
        let each = each.map(|(index, did)| whole(index, did, theme, ladder));
        return steps.flex().flex_col().children(each).child(now);
    }
    let first = did.len().saturating_sub(ROWS - 1);
    let rows = (did.len() - first + 1) as f32;
    let last = did.len().saturating_sub(1);
    let each = did.iter().enumerate().skip(first);
    let each = each.map(|(index, did)| {
        let just_now = watched && index == last;
        over(index, did, just_now, theme, ladder)
    });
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
        .children(each)
        .child(now);
    steps
        .relative()
        .h(ladder.secondary.line_h() * rows)
        .overflow_hidden()
        .child(run)
}

fn lasted(took: u64) -> String {
    let minutes = ((took + MINUTE / 2) / MINUTE).max(1);
    match minutes < HOUR_IN_MINUTES {
        true => design::plural(minutes, "minute", "minutes"),
        false => {
            let hours = (minutes + HOUR_IN_MINUTES / 2) / HOUR_IN_MINUTES;
            design::plural(hours, "hour", "hours")
        }
    }
}

pub(super) fn finished(
    entry: &Entry,
    just_now: bool,
    open: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    let did = entry.did(false);
    if did.is_empty() {
        return None;
    }
    let count = design::plural(did.len() as u64, "step", "steps");
    let words = match entry.took() {
        Some(took) => format!("Finished {count} in {}", lasted(took)),
        None => format!("Its last {count}"),
    };
    let glyph = match open {
        true => "chevron-down",
        false => "chevron-right",
    };
    let refused = entry.refused();
    let refused = (refused > 0).then(|| {
        div()
            .text_color(theme.danger)
            .child(format!("{refused} refused"))
    });
    let line = div()
        .id("finished")
        .flex()
        .items_center()
        .gap(space::XS)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .when(just_now, |line| line.motion(design::arrives()))
        .child(design::icon(glyph, ladder.icon_row).text_color(theme.faint))
        .child(words)
        .children(refused);
    let each = did.iter().enumerate();
    let each = open.then(|| each.map(|(index, did)| whole(index, did, theme, ladder)));
    let each = each.into_iter().flatten();
    Some(div().flex().flex_col().child(line).children(each))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_long_an_ask_took_is_said_in_minutes_and_then_in_hours() {
        let minutes = [0, 1, 3, 59, 61, 100];
        let said = minutes.map(|minutes| lasted(minutes * MINUTE));
        assert_eq!(
            said,
            [
                "1 minute",
                "1 minute",
                "3 minutes",
                "59 minutes",
                "1 hour",
                "2 hours"
            ]
        );
    }
}
