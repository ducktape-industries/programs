//! What the reader's own two pages, Approvals and Invites, draw alike, by the ladder they are handed.
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, Stateful};

pub(super) fn head(
    id: &'static str,
    title: String,
    count: Option<String>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    match ladder.touch {
        true => design::section_head(id, title, ladder, theme)
            .children(count)
            .into_any_element(),
        false => div()
            .id(id)
            .pt(space::XL)
            .pb(space::XS)
            .border_b_1()
            .border_color(theme.border)
            .role(Role::Heading)
            .aria_level(2)
            .child(design::section_bar(
                design::row_title(title, ladder, theme),
                div()
                    .text_type(ladder.secondary)
                    .text_color(theme.muted)
                    .children(count),
            ))
            .into_any_element(),
    }
}

pub(super) fn row(id: String, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    match ladder.touch {
        true => design::row(id, ladder, theme).min_h(ladder.row_tall),
        false => design::table_row(id, ladder, theme)
            .gap(space::LG)
            .py(space::SM),
    }
}

/// A moment as the reader's day reads it: its clock alone where it is of today.
pub(super) fn moment(time: u64, cx: &App) -> String {
    let read = cx.timed(move |now| design::moment(time, now));
    read.unwrap_or_else(|| design::moment(time, 0))
}

/// The day a moment is on, today or its date, with its year where that is another, and its clock.
pub(super) fn day(time: u64, cx: &App) -> (String, String) {
    let year = |time: u64| design::first_day_of_its_year(design::local(time) / DAY);
    let read = cx.timed(move |now| {
        let is_today = design::day(time) == design::day(now);
        match (is_today, year(time) == year(now)) {
            (true, _) => say!(today).to_owned(),
            (false, true) => design::day_and_month(time),
            (false, false) => design::day(time),
        }
    });
    let day = read.unwrap_or_else(|| design::day(time));
    (day, design::clock(time))
}

const DAY: u64 = 86_400_000;

pub(super) fn said(line: String, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .min_w_0()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(line)
}

pub(super) fn refused(
    id: impl Into<ElementId>,
    problem: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    design::alerted(div().id(id))
        .py(space::SM)
        .when(ladder.touch, |line| line.px(space::BLOCK))
        .text_type(ladder.body)
        .text_color(theme.danger)
        .child(problem.to_owned())
        .into_any_element()
}
