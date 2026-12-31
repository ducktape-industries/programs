//! A dashboard: its charts beside each other as they are now, each of a figure with a line for each of
//! its things, and under them what was changed on it, by whom, with what puts it back.
use metrics_contract::{Chart, Charted, Dashboard, DashboardChange, Did, Figure, Of, Takes};
use view::design::{self, Span};
use view::prelude::*;
use view::{Div, Stateful};

use super::parts::{self, At, column, pressed, worded};
use super::{Look, WIDE};
use crate::dashboards::{Lines, Over, Shown, only_thing, puts_back};
use crate::words::{self, Past};
use crate::{Metrics, Route};

pub(super) fn page(view: &Metrics, look: Look, cx: &mut Context<Metrics>) -> AnyElement {
    let list = view.kept.dashboards.as_ref();
    let of: At<Dashboard> = |view| &mut view.kept.dashboards;
    let Some(open) = view.dashboard() else {
        let is_made = matches!(view.route, Route::Dashboard(open) if view.made == Some(open));
        let unread = parts::unread("metrics-dashboards-unread", list, of, look, cx);
        let unread = unread.or_else(|| is_made.then(|| parts::rows_to_come(look)));
        return unread.unwrap_or_else(|| {
            let (title, hint) = (say!(no_such_dashboard), say!(it_was_ended));
            parts::empty("metrics-dashboard-gone", title, hint, look)
        });
    };
    let refused = view.refused.clone().filter(|_| view.raised.is_none());
    let refused = refused.map(|why| worded().text_color(look.theme.danger).child(why));
    let charts = match open.charts.is_empty() {
        true => {
            let (title, hint) = (say!(no_chart_on_it_yet), say!(open_a_figure_to_put_it_here));
            parts::empty("metrics-dashboard-empty", title, hint, look)
        }
        false => {
            let cells = open.charts.iter().map(|one| cell(view, one, look, cx));
            in_columns(cells.collect(), look).into_any_element()
        }
    };
    let each_point = (!open.charts.is_empty())
        .then(|| worded().child(design::quiet(view.past.each_point(), look.theme)));
    column(look)
        .when(!look.alone, |column| column.max_w(WIDE))
        .child(head(view, open, look, cx))
        .children(refused)
        .child(charts)
        .children(each_point)
        .children(changes(view, open, look, cx))
        .into_any_element()
}

fn head(view: &Metrics, open: &Dashboard, look: Look, cx: &mut Context<Metrics>) -> Div {
    let title = words::dashboard(open).to_owned();
    let title = design::heading("metrics-dashboard-title", title, 1, look.theme);
    let title = match look.alone {
        true => div(),
        false => div().child(title),
    };
    let choices = Past::ALL.iter().enumerate().map(|(at, past)| {
        let id = ElementId::from(format!("metrics-past-{at}"));
        (id, SharedString::from(past.said()))
    });
    let pick = cx.processor(|view: &mut Metrics, picked: usize, _, cx| {
        let past = Past::ALL.get(picked).copied();
        view.looks_back(past.unwrap_or_default(), cx);
    });
    let picked = Past::ALL.iter().position(|past| *past == view.past);
    let (ladder, theme) = (look.ladder, look.theme);
    let past = design::segmented(
        "metrics-past",
        say!(how_far_back),
        ladder,
        theme,
        picked,
        choices,
        pick,
    );
    let id = "metrics-dashboard-more";
    let more = view.may_change().then(|| {
        let is_open = is_raised(view, &Over::Dashboard);
        more(
            id,
            words::dashboard(open),
            Over::Dashboard,
            is_open,
            look,
            cx,
        )
    });
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .child(title.flex_1().min_w_0())
        .child(past)
        .children(more)
}

fn is_raised(view: &Metrics, over: &Over) -> bool {
    let raised = view.raised.as_ref();
    raised.is_some_and(|raised| raised.over == *over)
}

fn more(
    id: impl Into<String>,
    of: &str,
    over: Over,
    is_open: bool,
    look: Look,
    cx: &mut Context<Metrics>,
) -> AnyElement {
    let id = id.into();
    let from = id.clone();
    let opens = cx.listener(move |view: &mut Metrics, press: &ClickEvent, window, cx| {
        view.raises(over.clone(), &from, press, window, cx);
    });
    let (ladder, theme) = (look.ladder, look.theme);
    let glyph = design::icon("ellipsis", ladder.icon);
    let named = say!(more_about, of);
    let button = design::icon_button(SharedString::from(id), glyph, named, ladder, theme, opens);
    button.drops(is_open).into_any_element()
}

fn in_columns(cells: Vec<AnyElement>, look: Look) -> Div {
    let mut rows: Vec<Vec<AnyElement>> = Vec::new();
    for cell in cells {
        match rows.last_mut().filter(|row| row.len() < look.columns) {
            Some(row) => row.push(cell),
            None => rows.push(vec![cell]),
        }
    }
    let rows = rows.into_iter().map(|row| {
        let is_short_by = look.columns - row.len();
        let nothing = (0..is_short_by).map(|_| div().flex_1());
        div()
            .flex()
            .gap(design::space::XL)
            .children(row)
            .children(nothing)
    });
    div()
        .flex()
        .flex_col()
        .gap(design::space::XL)
        .px(design::space::BLOCK)
        .children(rows)
}

fn titled(view: &Metrics, chart: &Chart) -> String {
    let title = view.kept.figure(chart.figure()).map(words::title);
    let title = title.unwrap_or(chart.figure().as_str());
    let thing = only_thing(chart).map(|series| view.line_called(&series));
    thing.map_or_else(|| title.to_owned(), |thing| format!("{title}: {thing}"))
}

fn cell(view: &Metrics, one: &Charted, look: Look, cx: &mut Context<Metrics>) -> AnyElement {
    let Charted { number, chart } = one;
    let title = titled(view, chart);
    let id = format!("metrics-chart-{number}");
    let over = Over::Chart(*number);
    let is_open = is_raised(view, &over);
    let more = more(format!("{id}-more"), &title, over, is_open, look, cx);
    let (ladder, theme) = (look.ladder, look.theme);
    let shown = view.open.laid.charts.get(number);
    let lines = shown.and_then(|shown| shown.for_period(view.past));
    let figure = view.kept.figure(chart.figure());
    let drawn = match (figure, lines) {
        (None, _) if !view.awaits(chart.figure()) => {
            let ended = design::quiet(say!(it_ended_or_never_was), theme);
            said(title, ended, more, look)
        }
        (_, Some(Err(refusal))) => {
            let one = one.clone();
            let failed = parts::refused(&id, refusal, look, cx, move |view, cx| {
                view.retry_chart(one.clone(), cx);
            });
            said(title, failed, more, look)
        }
        (Some(_), Some(Ok(lines))) if lines.is_empty() => {
            let empty = design::quiet(say!(nothing_was_read_in_that_time), theme);
            said(title, empty, more, look)
        }
        (Some(figure), Some(Ok(lines))) => drawn(view, figure, one, title, lines, look, cx)
            .trail(more)
            .into_any_element(),
        (_, None) if shown.is_some_and(|shown| shown.waits_in_one_line()) => {
            said(title, design::quiet(say!(reading), theme), more, look)
        }
        _ => {
            let of_lines = figure.filter(|figure| !is_one_line(figure, chart));
            let had = of_lines.zip(shown.and_then(Shown::last_read));
            let keys = had.into_iter();
            let keys = keys.flat_map(|(figure, lines)| lines_to_come(view, figure, lines));
            design::chart_to_come(id, title, say!(reading), ladder, theme)
                .lines(keys)
                .trail(more)
                .into_any_element()
        }
    };
    div()
        .flex_1()
        .min_w_0()
        .pt(design::space::SM)
        .border_t_1()
        .border_color(theme.border)
        .child(drawn)
        .into_any_element()
}

fn is_one_line(figure: &Figure, chart: &Chart) -> bool {
    (figure.of == Of::Network) | only_thing(chart).is_some()
}

fn lines_to_come<'a>(
    view: &'a Metrics,
    figure: &'a Figure,
    lines: &'a Lines,
) -> impl Iterator<Item = design::Line> + 'a {
    lines.each.iter().map(move |line| {
        let last = line.values.iter().rev().find_map(|value| *value);
        design::Line {
            name: view.line_called(&line.series).into(),
            says: words::amount(figure.unit, last).into(),
            series: design::Series::default(),
        }
    })
}

fn said(title: String, body: impl IntoElement, more: AnyElement, look: Look) -> AnyElement {
    let title = design::row_title(title, look.ladder, look.theme);
    let head = div()
        .flex()
        .items_start()
        .child(title.flex_1().min_w_0())
        .child(more);
    div()
        .flex()
        .flex_col()
        .gap(design::space::XS)
        .child(head)
        .child(body)
        .into_any_element()
}

fn drawn(
    view: &Metrics,
    figure: &Figure,
    Charted { number, chart }: &Charted,
    title: String,
    Lines { times, each, .. }: &Lines,
    look: Look,
    cx: &mut Context<Metrics>,
) -> design::Chart {
    let number = *number;
    let says = words::scale(figure.unit);
    let values = || each.iter().flat_map(|line| &line.values).flatten().copied();
    let top = words::top(figure.unit, values().max().unwrap_or_default() as f64);
    let series = |values: &[Option<u64>]| design::Series {
        points: times.points(values),
        top,
        step: figure.takes == Takes::Growing,
    };
    let slots = each.iter().map(|line| line.values.len()).max();
    let any = |slot: usize| {
        let mut read = each
            .iter()
            .map(|line| line.values.get(slot).copied().flatten());
        read.find_map(|value| value)
    };
    let any: Vec<Option<u64>> = (0..slots.unwrap_or_default()).map(any).collect();
    let newest = any.iter().rposition(Option::is_some).unwrap_or_default();
    let slot = view.open.picked.map_or(newest, |picked| times.slot(picked));
    let when = design::moment(times.at(slot), view.now);
    let at =
        |values: &[Option<u64>]| words::amount(figure.unit, values.get(slot).copied().flatten());
    let span = Span {
        from: times.from,
        to: times.to,
        picked: view.open.picked,
    };
    let (ladder, theme) = (look.ladder, look.theme);
    let id = format!("metrics-chart-{number}");
    let is_one = is_one_line(figure, chart);
    let drawn = match each.first().filter(|_| is_one) {
        Some(line) => {
            let one = series(&line.values);
            let now = at(&line.values);
            design::chart(id, title, one, span, ladder, theme).reading(now, when)
        }
        None => {
            let lines = each.iter().map(|line| design::Line {
                name: view.line_called(&line.series).into(),
                says: at(&line.values).into(),
                series: series(&line.values),
            });
            let none = design::Series::default();
            let drawn = design::chart(id, title, none, span, ladder, theme);
            drawn.lines(lines).reading(String::new(), when)
        }
    };
    let bounds = cx.listener(move |view: &mut Metrics, bounds: &Bounds<Pixels>, _, cx| {
        view.open.laid.charts.entry(number).or_default().plotted = Some(*bounds);
        cx.notify();
    });
    let pick = cx.listener(|view: &mut Metrics, pointed: &Option<u64>, _, cx| {
        view.open.picked = *pointed;
        cx.notify();
    });
    let shown = view.open.laid.charts.get(&number);
    let plotted = shown.and_then(|shown| shown.plotted);
    let grid = [0., top / 2., top].map(|value| (value, SharedString::from(says(value))));
    drawn
        .grid(grid)
        .gaps(times.gaps(&any))
        .joins(times.step)
        .plotted(plotted, cx.rem_size())
        .on_bounds(bounds)
        .on_pick(pick)
}

fn changes(
    view: &Metrics,
    open: &Dashboard,
    look: Look,
    cx: &mut Context<Metrics>,
) -> Option<Stateful<Div>> {
    let list = view.open.laid.changes.as_ref()?;
    let rows: Vec<Div> = list
        .rows()
        .iter()
        .map(|change| changed(view, open, change, look, cx))
        .collect();
    let of: At<DashboardChange> = |view| &mut view.open.laid.changes;
    let more = parts::more("metrics-changes-more", list, of, look, cx);
    let head = say!(what_was_changed);
    let head = design::section_head("metrics-changes-head", head, look.ladder, look.theme);
    let is_any = !rows.is_empty();
    is_any.then(|| {
        div()
            .id("metrics-changes")
            .flex()
            .flex_col()
            .child(head)
            .children(rows)
            .children(more)
    })
}

fn changed(
    view: &Metrics,
    open: &Dashboard,
    change: &DashboardChange,
    look: Look,
    cx: &mut Context<Metrics>,
) -> Div {
    let of = |chart: &Charted| titled(view, &chart.chart);
    let did = match &change.did {
        Did::Renamed { from } => say!(was_called_before, from),
        Did::Put { chart } => say!(chart_was_put_on, chart = of(chart)),
        Did::Moved { chart, .. } => say!(chart_was_moved, chart = of(chart)),
        Did::Took { chart, .. } => say!(chart_was_taken_off, chart = of(chart)),
    };
    let who = words::account(change.by, view.accounts.faces().name(change.by));
    let when = design::moment(change.at, view.now);
    let (ladder, theme) = (look.ladder, look.theme);
    let words = design::row_title(did.clone(), ladder, theme);
    let words = design::row_words(words);
    let words = words.child(design::row_caption(format!("{who}, {when}"), ladder, theme));
    let back = puts_back(open, change).filter(|_| view.may_change());
    let back = back.map(|op| {
        let sends = pressed(cx, move |view, cx| view.sends(op.clone(), |_, _, _| {}, cx));
        let id = SharedString::from(format!("metrics-change-{}-back", change.change));
        design::button(id, say!(put_back), ladder, theme, sends)
            .small()
            .enabled(!view.is_sending)
    });
    div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::XS)
        .child(words)
        .children(back)
}
