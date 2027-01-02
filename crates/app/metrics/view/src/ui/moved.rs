//! What moved most yesterday, on the whole network: the first page, since it says where to look.
use metrics_contract::{DAY, Moved};
use view::design;
use view::prelude::*;

use super::Look;
use super::parts::{self, At, Row, Rows, column, pressed, worded};
use crate::{Metrics, Route, words};

pub(super) fn page(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> AnyElement {
    let list = view.kept.moved.as_ref();
    let of: At<Moved> = |view| &mut view.kept.moved;
    if let Some(unread) = parts::unread("metrics-moved-page", list, of, look, cx) {
        return column(look).child(unread).into_any_element();
    }
    let Some(list) = list.filter(|list| !list.rows().is_empty()) else {
        return nothing(view, look, cx);
    };
    let day = list.rows().first().map(|moved| moved.day);
    let (from, to) = begins_and_ends(view, day.unwrap_or_default());
    let title = design::heading("metrics-moved-title", say!(moved_yesterday), 1, look.theme);
    let words = worded()
        .when(!look.alone, |words| words.child(title))
        .child(design::quiet(
            say!(what_moved_most_from_to, from, to),
            look.theme,
        ));
    let rows: Vec<Row> = list
        .rows()
        .iter()
        .filter_map(|moved| row(view, moved, cx))
        .collect();
    let more = parts::more("metrics-moved-more", list, of, look, cx);
    let list = Rows {
        id: "metrics-moved-rows",
        named: say!(moved_yesterday).to_owned(),
        goes_on: list.goes_on(),
        stands: |view| &mut view.open.stand,
    };
    column(look)
        .child(words)
        .child(list.drawn(&view.open.stand, rows, look, cx))
        .children(more)
        .into_any_element()
}

fn begins_and_ends(view: &Metrics, day: u64) -> (String, String) {
    let at = |time: u64| design::moment(time, view.now);
    (at(day), at(day + DAY))
}

fn nothing(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> AnyElement {
    let compared = &view.kept.compared;
    if let Some(refusal) = compared.failed() {
        let again = |view: &mut Metrics, cx: &mut Context<Metrics>| {
            view.kept.compared = Reread::default();
            view.read_what_was_compared(cx);
        };
        return parts::refused("metrics-moved-unread", refusal, look, cx, again);
    }
    let Some(last) = compared.ready() else {
        return parts::rows_to_come(look);
    };
    let id = "metrics-nothing-moved";
    match last.as_ref().filter(|last| last.had_others) {
        Some(last) => {
            let (from, to) = begins_and_ends(view, last.day);
            let hint = say!(nothing_was_far_from_to, from, to);
            parts::empty(id, say!(nothing_moved_far), &hint, look)
        }
        None => {
            let hint = say!(what_moved_shows_after_two_days);
            parts::empty(id, say!(nothing_to_compare_yet), hint, look)
        }
    }
}

fn row(view: &Metrics, moved: &Moved, cx: &mut Context<Metrics>) -> Option<Row> {
    let series = &moved.series;
    let figure = view.kept.figure(&series.figure)?;
    let thing = view.called(series);
    let title = words::title(figure);
    let title = match thing.is_empty() {
        true => title.to_owned(),
        false => format!("{title}: {thing}"),
    };
    let route = Route::of(series);
    Some(Row {
        id: format!("metrics-moved-{}-{}", series.figure, series.thing),
        head: None,
        title,
        about: words::moved(figure, moved),
        value: words::amount(figure.unit, Some(moved.value)),
        is_open: false,
        address: view.link_to(&route),
        press: pressed(cx, move |view, cx| view.go(route.clone(), cx)),
    })
}
