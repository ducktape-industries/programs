//! One figure: what it means and where it comes from, and each thing it is of, or how one of them went.
use metrics_contract::{Figure, From, Maker, Of, Series, Standing, program_in};
use view::design;
use view::prelude::*;
use view::{Div, Paged};

use super::parts::{self, At, Row, Rows, column, pressed, worded};
use super::{Look, called, line};
use crate::dashboards::Over;
use crate::{Metrics, Route, words};

pub(super) fn page(
    view: &Metrics,
    figure: &str,
    look: Look,
    cx: &mut Context<Metrics>,
) -> AnyElement {
    let list = view.kept.figures.as_ref();
    let of: At<Figure> = |view| &mut view.kept.figures;
    let Some(figure) = view.kept.figure(figure) else {
        let is_still_read = view.awaits(figure);
        let unread = parts::unread("metrics-figure", list, of, look, cx);
        let unread = unread.or_else(|| is_still_read.then(|| parts::rows_to_come(look)));
        return unread.unwrap_or_else(|| {
            parts::empty(
                "metrics-figure-gone",
                say!(no_such_figure),
                say!(it_ended_or_never_was),
                look,
            )
        });
    };
    let series = view.series();
    let page = column(look).child(head(view, figure, series.as_ref(), look, cx));
    let page = match series {
        Some(series) => page.child(line::of(view, figure, &series, look, cx)),
        None => page.child(things(view, figure, look, cx)),
    };
    page.child(about(view, figure, look)).into_any_element()
}

fn head(
    view: &Metrics,
    figure: &Figure,
    series: Option<&Series>,
    look: Look,
    cx: &mut Context<Metrics>,
) -> Div {
    let title = words::title(figure).to_owned();
    let title = design::heading("metrics-figure-title", title, 1, look.theme);
    let is_over_the_list = view.route.depth() > 1;
    let up = (!look.alone & is_over_the_list).then(|| {
        let up = pressed(cx, Metrics::step_back);
        let place = called(view, &view.under());
        design::back_to("metrics-up", place, look.ladder, look.theme, up)
    });
    let thing = series.map(|series| view.called(series));
    let thing = thing.filter(|thing| !thing.is_empty());
    let trouble = figure.trouble.as_ref().map(|trouble| {
        let when = design::moment(trouble.since, view.now);
        let said = say!(not_read_since_why, when, why = design::clause(&trouble.why));
        div().text_color(look.theme.danger).child(said)
    });
    let titled = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .when(!look.alone, |line| line.child(title.flex_1().min_w_0()))
        .children(puts_on(view, look, cx));
    worded()
        .children(up)
        .child(titled)
        .children(thing)
        .child(design::quiet(words::meaning(figure).to_owned(), look.theme))
        .children(trouble)
}

fn puts_on(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> Option<AnyElement> {
    let over = Over::PutsOn(view.chart_of_the_open()?);
    let raised = view.raised.as_ref();
    let is_open = raised.is_some_and(|raised| raised.over == over);
    let id = "metrics-puts-on";
    let raises = cx.listener(move |view: &mut Metrics, press: &ClickEvent, window, cx| {
        view.raises(over.clone(), id, press, window, cx);
    });
    let said = say!(put_on_dashboard);
    let puts = design::button(id, said, look.ladder, look.theme, raises);
    let puts = puts.small().drops(is_open);
    view.may_change().then(|| puts.into_any_element())
}

fn about(view: &Metrics, figure: &Figure, look: Look) -> Div {
    let from = match &figure.from {
        From::Computers => say!(computers_count_it).to_owned(),
        From::Rounds => say!(metrics_counts_it).to_owned(),
        From::Asked { program, maker, .. } => match maker {
            Maker::Program { .. } => say!(program_says_it, program),
            Maker::Account(account) => {
                let who = words::account(*account, view.accounts.faces().name(*account));
                say!(who_made_it_of_what_program_answers, who, program)
            }
        },
    };
    let changed = figure.changed.map(|changed| {
        let when = design::moment(changed.at, view.now);
        say!(read_so_since, when)
    });
    let is_part = matches!(
        figure.from,
        From::Asked {
            is_whole: false,
            ..
        }
    );
    let is_part = is_part.then(|| say!(may_not_be_all_there_is).to_owned());
    let said = std::iter::once(from).chain(changed).chain(is_part);
    let said = said.map(|said| design::quiet(said, look.theme));
    worded().pt(design::space::SM).children(said)
}

fn things(view: &Metrics, figure: &Figure, look: Look, cx: &mut Context<Metrics>) -> AnyElement {
    let list = view.open.things.as_ref();
    let of: At<Standing> = |view| &mut view.open.things;
    if let Some(unread) = parts::unread("metrics-things", list, of, look, cx) {
        return unread;
    }
    let rows = list.map(Paged::rows).unwrap_or_default().iter();
    let rows = rows.map(|standing| row(view, figure, standing, cx));
    let rows: Vec<Row> = rows.collect();
    if rows.is_empty() {
        return parts::empty(
            "metrics-no-things",
            say!(nothing_is_there_now),
            say!(it_shows_once_there_is_one),
            look,
        );
    }
    let more = list.and_then(|list| parts::more("metrics-things-more", list, of, look, cx));
    let list = Rows {
        id: "metrics-things-rows",
        named: words::of(figure).to_owned(),
        goes_on: list.is_some_and(Paged::goes_on),
        stands: |view| &mut view.open.stand,
    };
    div()
        .flex()
        .flex_col()
        .child(list.drawn(&view.open.stand, rows, look, cx))
        .children(more)
        .into_any_element()
}

fn row(view: &Metrics, figure: &Figure, standing: &Standing, cx: &mut Context<Metrics>) -> Row {
    let series = standing.series.clone();
    let thing = &series.thing;
    let (title, program) = match &figure.of {
        Of::Programs => (design::program_called(thing), Some(thing.as_str())),
        Of::Parts(_) => {
            let program = program_in(thing);
            (
                view.on_its_computer(words::part(program, thing)),
                Some(program),
            )
        }
        Of::Network | Of::Accounts | Of::Computers | Of::Things(_) => (view.called(&series), None),
    };
    let beside = words::beside(figure, standing);
    let about = program.into_iter().chain(Some(beside.as_str()));
    let about: Vec<&str> = about.filter(|said| !said.is_empty()).collect();
    let about = about.join(", ");
    let route = Route::of(&series);
    Row {
        id: format!("metrics-thing-{thing}"),
        head: None,
        title,
        about,
        value: words::stands(figure, standing),
        is_open: false,
        address: view.link_to(&route),
        press: pressed(cx, move |view, cx| view.go(route.clone(), cx)),
    }
}
