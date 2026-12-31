//! The sheet that finds an event by its name, whenever it takes place.
use calendar_contract::{Shown, Stands};
use view::Paged;
use view::design;
use view::prelude::*;

use super::Look;
use super::over::{Asks, problem, search, searched};
use crate::days::At;
use crate::finding::{Finding, LOOKS};
use crate::{Calendar, words};

pub(super) fn sheet(
    view: &Calendar,
    finding: &Finding,
    look: Look,
    cx: &Context<Calendar>,
) -> AnyElement {
    let Look { ladder, theme, .. } = look;
    let found = finding.found.as_ref();
    let shown = found.map(Paged::rows).unwrap_or_default();
    // what stands here until the words typed last are answered was found by others
    let is_of_these_words = found.is_some_and(|found| !found.stands_in());
    let first = shown.first().filter(|_| is_of_these_words);
    let first = first.map(|first| (first.event, first.time));
    let goes = cx.listener(move |view: &mut Calendar, _: &(), _, cx| {
        if let Some(first) = first {
            view.goes_to(first, cx);
        }
    });
    let words = say!(look_for_an_event);
    let names = say!(what_it_is_called);
    let field = search(LOOKS, &finding.typed, names, Calendar::finds_events, cx).on_submit(goes);
    let rows = shown.iter().map(|shown| row(view, shown, look, cx));
    let refused = found.and_then(Paged::failed);
    let says = match found {
        None => Some(say!(what_a_find_reaches)),
        Some(found) if found.is_loading() => Some(say!(looking_at_it)),
        Some(_) if shown.is_empty() & refused.is_none() => Some(say!(no_event_by_that_name)),
        Some(_) => None,
    };
    let more = found.and_then(|found| {
        let more = cx.listener(|view: &mut Calendar, _: &ClickEvent, _, cx| view.finds_more(cx));
        let named = ("calendar-found-more", words);
        design::show_more(found.further(), named, ladder, theme, more)
    });
    let rows = div()
        .id("calendar-found")
        .role(Role::List)
        .aria_label(words)
        .flex()
        .flex_col()
        .children(rows)
        .children(more);
    let says = says.map(|says| {
        let says = design::quiet(says, theme);
        let says = div().id("calendar-found-says").child(says);
        design::announced(says).into_any_element()
    });
    let refused = refused.map(|refused| problem(design::sentence(refused), look));
    let asks = Asks {
        id: "calendar-find-sheet",
        title: words.to_owned(),
        stays: Some(searched(field, look)),
        body: says
            .into_iter()
            .chain(refused)
            .chain([rows.into_any_element()])
            .collect(),
        foot: None,
    };
    asks.drawn(look, cx)
}

/// An event that was found, at the time a press goes to.
fn row(view: &Calendar, shown: &Shown, look: Look, cx: &Context<Calendar>) -> AnyElement {
    let time = (shown.event, shown.time);
    let goes = cx.listener(move |view: &mut Calendar, _: &ClickEvent, _, cx| {
        view.goes_to(time, cx);
    });
    let when = At::read(&shown.starts).zip(At::read(&shown.ends));
    let when = when.map(|(starts, ends)| words::when(starts, ends, view.today));
    let id = SharedString::from(format!("calendar-found-{}", shown.event));
    design::sheet_row(id, view.called(shown), look.ladder, look.theme, goes)
        .when_some(when, |row, when| row.about(when))
        .when(shown.stands == Stands::CalledOff, |row| {
            row.hint(say!(called_off))
        })
        .into_any_element()
}
