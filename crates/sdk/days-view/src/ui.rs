//! The lines a thing's screen says its days in, and the press that puts it on one.
use calendar_trait::{Day, Stage};
use view::design::{self, Kind, Ladder, space};
use view::prelude::*;
use view::{Div, Stateful, Words};

use crate::words::when;
use crate::{HasDays, OnDays};

/// How many are drawn before somebody asks for the rest.
const FIRST: usize = 3;
const WHEN_ACROSS: f64 = 128.;

fn link(chain: &str, address: &str) -> Option<String> {
    ducklink::on_chain(chain, address)
}

/// Whether it is due and nobody said that it is done.
fn is_open(day: &Day) -> Option<bool> {
    let stage = day.due.as_ref()?.read();
    Some(!matches!(stage, Some(Stage::Over { .. })))
}

/// What a thing is due by, or what else there is of it and when.
struct Line {
    when: String,
    /// None where the day is all there is to say.
    title: Option<String>,
    is_late: bool,
    is_quiet: bool,
}

fn line(day: &Day, app: &App) -> Line {
    let to = day.to;
    let is_over = || app.by_time(move |now| now.is_some_and(|now| to <= now));
    let said = when(&day.starts, day.zone.as_deref(), day.from);
    match (is_open(day), day.due.as_ref().and_then(|due| due.read())) {
        (Some(true), _) => Line {
            when: say!(due_day, day = said),
            title: None,
            is_late: is_over(),
            is_quiet: false,
        },
        (Some(false), Some(Stage::Over { word, .. })) if !word.is_empty() => Line {
            when: say!(word_was_due_day, word, day = said),
            title: None,
            is_late: false,
            is_quiet: true,
        },
        (Some(false), _) => Line {
            when: say!(was_due_day, day = said),
            title: None,
            is_late: false,
            is_quiet: true,
        },
        (None, _) => Line {
            when: said,
            title: Some(match day.comes_after {
                true => say!(title_after_it, title = day.title.clone()),
                false => day.title.clone(),
            }),
            is_late: false,
            is_quiet: is_over(),
        },
    }
}

fn row(
    at: usize,
    day: &Day,
    chain: &str,
    ladder: &Ladder,
    theme: &Theme,
    app: &App,
) -> Stateful<Div> {
    let Line {
        when,
        title,
        is_late,
        is_quiet,
    } = line(day, app);
    let ink = match (is_late, is_quiet) {
        (true, _) => theme.danger,
        (_, true) => theme.muted,
        _ => theme.foreground,
    };
    let is_due = title.is_none();
    let heard = design::heard([when.clone(), title.clone().unwrap_or_default()]);
    let icon = match is_due {
        true => "flag",
        false => "calendar",
    };
    let first = div().child(when);
    let first = match is_due {
        true => first.flex_1().min_w_0().text_color(ink),
        false if ladder.narrow => first.text_color(theme.muted),
        false => first
            .flex_none()
            .w(design::rem(WHEN_ACROSS))
            .text_color(theme.muted),
    };
    let first = match is_due & !is_quiet {
        true => first.font_weight(theme.strong),
        false => first,
    };
    let title = title.map(|title| div().flex_1().min_w_0().text_color(ink).child(title));
    let words = div().flex_1().min_w_0().flex().gap_x(space::SM);
    let words = match ladder.narrow {
        true => words.flex_col(),
        false => words.items_baseline(),
    };
    let row = div()
        .id(format!("on-day-{at}"))
        .min_h(ladder.hit)
        .py(space::XXS)
        .flex()
        .items_center()
        .gap(space::SM)
        .child(design::icon(icon, ladder.icon_row).text_color(if is_late {
            theme.danger
        } else {
            theme.muted
        }))
        .child(words.child(first).children(title));
    let Some(link) = link(chain, &day.address) else {
        return row;
    };
    let address = link.clone();
    design::pressed_row(row, ladder)
        .resource(address)
        .role(Role::Link)
        .aria_label(heard)
        .focusable()
        .on_click(move |_: &ClickEvent, _, app: &mut App| app.host().open_link(&link))
}

/// The days there are, the first of them until the rest is asked for. None where the thing stands on
/// none, or the network keeps no calendar.
pub fn lines<V: HasDays>(
    days: &OnDays,
    chain: &str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<V>,
) -> Option<Stateful<Div>> {
    let there: Vec<Day> = days
        .on()?
        .days
        .iter()
        .filter_map(|day| day.read())
        .collect();
    if there.is_empty() {
        return None;
    }
    let shown = match days.is_unfolded {
        true => there.len(),
        false => FIRST,
    };
    let left = there.len().saturating_sub(shown);
    let rows = there.iter().take(shown).enumerate();
    let rows = rows.map(|(at, day)| row(at, day, chain, ladder, theme, cx));
    let more = (left > 0).then(|| {
        let unfold = cx.listener(|view: &mut V, _: &ClickEvent, _, cx| {
            view.on_days().is_unfolded = true;
            cx.notify();
        });
        let words = say!(more_days, left = left as u64);
        design::button("on-days-more", words, ladder, theme, unfold).kind(Kind::Quiet)
    });
    Some(
        div()
            .id("on-days")
            .role(Role::Group)
            .aria_label(say!(its_days))
            .flex()
            .flex_col()
            .px(space::MD)
            .py(space::XS)
            .border_1()
            .border_color(theme.border)
            .text_type(ladder.body)
            .children(rows)
            .children(more),
    )
}

/// The one line for a place with no room for more: by when the thing is due. None where it is due by
/// nothing, or is done.
pub fn due<V: HasDays>(
    days: &OnDays,
    chain: &str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<V>,
) -> Option<Stateful<Div>> {
    let day = days.on()?.days.first()?.read()?;
    let is_due = is_open(&day) == Some(true);
    is_due.then(|| row(0, &day, chain, ladder, theme, cx).text_type(ladder.body))
}

/// What opens the calendar's form with the thing in it, once a calendar said that it has one.
pub fn begins(days: &OnDays, chain: &str) -> Option<String> {
    link(chain, &days.on()?.begin)
}

/// The words for that press.
pub const PUT_IT_ON_A_DAY: Words = crate::sentences::put_it_on_a_day;
