//! The list beside the page that is open: every program anything is known of, what holds the network up
//! most first, or every figure there is, and the way to what moved yesterday.
use metrics_contract::{Figure, Standing};
use view::design;
use view::prelude::*;
use view::wire::TextChange;
use view::{Div, Paged};

use super::parts::{self, At, Row, Rows, pressed};
use super::{LIST_W, Look};
use crate::{By, Metrics, Route, words};

const SOUGHT: &str = "metrics-search";

pub(super) fn beside(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> AnyElement {
    let rows = div()
        .id("metrics-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .pb(design::space::SM)
        .child(rows(view, look, cx));
    div()
        .flex_none()
        .w(LIST_W)
        .h_full()
        .flex()
        .flex_col()
        .bg(look.theme.sidebar)
        .child(controls(view, look, cx))
        .child(rows)
        .into_any_element()
}

pub(super) fn alone(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .child(controls(view, look, cx))
        .child(rows(view, look, cx))
        .into_any_element()
}

fn controls(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> Div {
    let changed = cx.listener(|_: &mut Metrics, _: &TextChange, _, cx| cx.notify());
    let input = Input::new(SOUGHT, &view.sought, say!(search_metrics))
        .placeholder(say!(search_metrics))
        .on_change(changed);
    let field = design::field(input, look.ladder, look.theme).lead("search");
    let choices = [
        ("metrics-by-program", say!(programs)),
        ("metrics-by-figure", say!(figures)),
    ];
    let choices = choices.map(|(id, said)| (ElementId::from(id), SharedString::from(said)));
    let pick = cx.processor(|view: &mut Metrics, picked: usize, _, cx| {
        let by = match picked {
            0 => By::Programs,
            _ => By::Figures,
        };
        view.lists(by, cx);
    });
    let picked = match view.by {
        By::Programs => 0,
        By::Figures => 1,
    };
    let by = design::segmented(
        "metrics-by",
        say!(what_the_list_is_of),
        look.ladder,
        look.theme,
        Some(picked),
        choices,
        pick,
    );
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .p(design::space::BLOCK)
        .child(field)
        .child(div().flex().child(by))
}

fn is_sought(sought: &str, row: &Row) -> bool {
    let said = format!("{} {}", row.title, row.about).to_lowercase();
    sought.split_whitespace().all(|word| said.contains(word))
}

fn moved(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> Row {
    let is_beside = !look.alone;
    Row {
        id: "metrics-moved".to_owned(),
        head: None,
        title: say!(moved_yesterday).to_owned(),
        about: String::new(),
        value: String::new(),
        is_open: is_beside & matches!(view.route, Route::List | Route::Moved),
        address: view.link_to(&Route::Moved),
        press: pressed(cx, |view, cx| view.go(Route::Moved, cx)),
    }
}

fn rows(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> AnyElement {
    let (unread, listed) = match view.by {
        By::Programs => {
            let list = view.kept.programs.as_ref();
            let of: At<Standing> = |view| &mut view.kept.programs;
            let unread = parts::unread("metrics-programs", list, of, look, cx);
            (unread, programs(view, cx))
        }
        By::Figures => {
            let list = view.kept.figures.as_ref();
            let of: At<Figure> = |view| &mut view.kept.figures;
            let unread = parts::unread("metrics-figures", list, of, look, cx);
            (unread, figures(view, cx))
        }
    };
    if let Some(unread) = unread {
        return unread;
    }
    if listed.is_empty() {
        return parts::empty(
            "metrics-none",
            say!(nothing_is_counted_yet),
            say!(first_counts_come_in_five_minutes),
            look,
        );
    }
    let sought = view.sought.text().trim().to_lowercase();
    let found = listed.into_iter().filter(|row| is_sought(&sought, row));
    let found: Vec<Row> = found.collect();
    if found.is_empty() {
        return parts::empty(
            "metrics-not-found",
            say!(nothing_found),
            say!(try_part_of_its_name),
            look,
        );
    }
    let moved = sought.is_empty().then(|| moved(view, look, cx));
    let rows = Rows {
        id: "metrics-rows",
        named: say!(metrics).to_owned(),
        goes_on: false,
        stands: |view| &mut view.stand,
    };
    let found = moved.into_iter().chain(found).collect();
    rows.drawn(&view.stand, found, look, cx).into_any_element()
}

fn programs(view: &Metrics, cx: &mut Context<Metrics>) -> Vec<Row> {
    let programs = view.kept.programs.as_ref().map(Paged::rows);
    let programs = programs.unwrap_or_default().iter();
    let rows = programs.map(|standing| {
        let program = standing.series.thing.clone();
        let figure = view.kept.figure(&standing.series.figure);
        let value = figure.map(|figure| words::stands(figure, standing));
        let route = Route::Program(program.clone());
        Row {
            id: format!("metrics-program-{program}"),
            head: None,
            title: design::program_called(&program),
            about: program,
            value: value.unwrap_or_default(),
            is_open: view.route == route,
            address: view.link_to(&route),
            press: pressed(cx, move |view, cx| view.go(route.clone(), cx)),
        }
    });
    rows.collect()
}

fn figures(view: &Metrics, cx: &mut Context<Metrics>) -> Vec<Row> {
    let figures = view.kept.figures.as_ref().map(Paged::rows);
    let figures = figures.unwrap_or_default().iter();
    let rows = figures.map(|figure| {
        let route = Route::Figure(figure.figure.clone());
        let is_open = match &view.route {
            Route::Figure(open) | Route::Thing(open, _) => *open == figure.figure,
            Route::List | Route::Moved | Route::Program(_) => false,
        };
        Row {
            id: format!("metrics-figure-{}", figure.figure),
            head: None,
            title: words::title(figure).to_owned(),
            about: words::of(figure).to_owned(),
            value: String::new(),
            is_open,
            address: view.link_to(&route),
            press: pressed(cx, move |view, cx| view.go(route.clone(), cx)),
        }
    });
    rows.collect()
}
