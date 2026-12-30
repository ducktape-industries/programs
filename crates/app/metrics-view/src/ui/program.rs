//! All there is of one program: what it says itself or somebody asks it, then what the computers count
//! of it and of each of its parts.
use metrics_contract::{Figure, From, Series, Standing};
use view::design;
use view::prelude::*;

use super::Look;
use super::parts::{self, At, Row, Rows, column, pressed, worded};
use crate::{Metrics, Route, words};

pub(super) fn page(
    view: &Metrics,
    program: &str,
    look: Look,
    cx: &mut Context<Metrics>,
) -> AnyElement {
    let list = view.open.things.as_ref();
    let of: At<Standing> = |view| &mut view.open.things;
    let called = design::program_called(program);
    let title = design::heading("metrics-program-title", called, 1, look.theme);
    let words = worded()
        .when(!look.alone, |words| words.child(title))
        .child(design::quiet(program.to_owned(), look.theme));
    let page = column(look).child(words);
    if let Some(unread) = parts::unread("metrics-program", list, of, look, cx) {
        return page.child(unread).into_any_element();
    }
    let Some(list) = list.filter(|list| !list.rows().is_empty()) else {
        let empty = parts::empty(
            "metrics-program-none",
            say!(nothing_is_known_of_it),
            say!(program_has_figures_once_it_runs),
            look,
        );
        return page.child(empty).into_any_element();
    };
    let mut rows: Vec<Row> = Vec::new();
    let mut last = String::new();
    for standing in list.rows() {
        let Some(figure) = view.kept.figure(&standing.series.figure) else {
            continue;
        };
        let (head, title) = places(view, program, figure, &standing.series);
        let is_as_above = head == last;
        last.clone_from(&head);
        let head = (!is_as_above).then_some(head);
        rows.push(row(view, figure, standing, (head, title), cx));
    }
    let more = parts::more("metrics-program-more", list, of, look, cx);
    let list = Rows {
        id: "metrics-program-rows",
        named: design::program_called(program),
        goes_on: list.goes_on(),
        stands: |view| &mut view.open.stand,
    };
    page.child(list.drawn(&view.open.stand, rows, look, cx))
        .children(more)
        .into_any_element()
}

fn places(view: &Metrics, program: &str, figure: &Figure, series: &Series) -> (String, String) {
    let titled = words::title(figure).to_owned();
    let is_asked = matches!(figure.from, From::Asked { .. });
    match (is_asked, series.thing.as_str()) {
        (true, "") => (say!(what_it_answers).to_owned(), titled),
        (true, _) => (titled, view.called(series)),
        (false, thing) if thing == program => (say!(whole_program).to_owned(), titled),
        (false, thing) => (view.on_its_computer(words::part(program, thing)), titled),
    }
}

fn row(
    view: &Metrics,
    figure: &Figure,
    standing: &Standing,
    (head, title): (Option<String>, String),
    cx: &mut Context<Metrics>,
) -> Row {
    let Series { figure: id, thing } = &standing.series;
    let route = Route::of(&standing.series);
    Row {
        id: format!("metrics-known-{id}-{thing}"),
        head,
        title,
        about: words::beside(figure, standing),
        value: words::stands(figure, standing),
        is_open: false,
        address: view.link_to(&route),
        press: pressed(cx, move |view, cx| view.go(route.clone(), cx)),
    }
}
