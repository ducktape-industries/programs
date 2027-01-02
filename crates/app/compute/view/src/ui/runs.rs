//! The runs as rows: those of a computer that go on, with what each uses now, those that ended there, with
//! what each used, and those no computer has taken yet. A table where it fits, a line and a caption where
//! it doesn't.
use view::design::{Column, Ladder, Tone};
use view::prelude::*;
use view::{Div, Stateful};

use super::{one_page, run_key, since, what_runs};
use crate::used::How;
use crate::{Board, Compute, Offer, Placed, Run, words};

const NUMBER: Column = Column::Fixed(design::widths::NUMBER);
const WHAT: Column = Column::Share(2.);
const WHO: Column = Column::Share(1.);
const HOW: Column = Column::Fixed(design::rem(108.));
const MEASURED: Column = Column::Fixed(design::rem(80.));
const TIME: Column = Column::Fixed(design::rem(72.));

/// What a list of runs is of, which says what its columns are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Running,
    Queued,
    Ended,
}

pub(super) struct Runs<'a> {
    sort: Sort,
    title: &'static str,
    count: String,
    listed: &'a [Run],
}

pub(super) fn queued(board: &Board) -> Option<Runs<'_>> {
    let count = design::grouped(board.queued.len() as u64);
    let runs = Runs {
        sort: Sort::Queued,
        title: say!(queued),
        count: match board.queued_more {
            true => say!(oldest_count, count),
            false => count,
        },
        listed: &board.queued,
    };
    (!board.queued.is_empty()).then_some(runs)
}

pub(super) fn running(offer: &Offer) -> Runs<'_> {
    Runs {
        sort: Sort::Running,
        title: say!(running),
        count: super::counted(offer.running.len(), offer.running_more),
        listed: &offer.running,
    }
}

pub(super) fn ended(offer: &Offer) -> Option<Runs<'_>> {
    let count = design::grouped(offer.ended.len() as u64);
    let runs = Runs {
        sort: Sort::Ended,
        title: say!(ended),
        count: match offer.ended.len() < compute_contract::ENDED_KEPT {
            true => count,
            false => say!(last_count, count),
        },
        listed: &offer.ended,
    };
    (!offer.ended.is_empty()).then_some(runs)
}

impl Sort {
    fn id(self) -> &'static str {
        match self {
            Sort::Running => "runs-running",
            Sort::Queued => "runs-queued",
            Sort::Ended => "runs-ended",
        }
    }

    fn columns(self) -> Vec<(Column, &'static str)> {
        let run = (NUMBER, say!(run));
        let who = (WHO, say!(who_asked));
        match self {
            Sort::Running => vec![
                run,
                (WHAT, say!(what_it_runs)),
                who,
                (MEASURED, say!(cpus)),
                (MEASURED, say!(memory)),
                (TIME, say!(since)),
            ],
            Sort::Queued => vec![run, (WHAT, say!(what_it_runs)), who, (TIME, say!(since))],
            Sort::Ended => vec![
                run,
                (WHAT, say!(what_it_ran)),
                who,
                (HOW, say!(how_it_ended)),
                (MEASURED, say!(average_cpus)),
                (MEASURED, say!(most_memory)),
                (TIME, say!(took)),
            ],
        }
    }

    /// What a row says under each of the columns.
    fn cells(self, view: &Compute, run: &Run, theme: &Theme) -> Vec<AnyElement> {
        let shown = |said: Option<String>| said.unwrap_or_default().into_any_element();
        let number = format!("#{}", run.id).into_any_element();
        let what = design::mono(what_runs(run)).into_any_element();
        let who = shown(Some(view.who(run.account)));
        let since = run.since.clone().into_any_element();
        let mut cells = vec![number, what, who];
        cells.extend(match (self, &run.past) {
            (Sort::Running, _) => vec![
                shown(run.uses.cpus.map(design::measured)),
                shown(run.uses.memory.map(words::gb)),
                since,
            ],
            (Sort::Ended, Some(past)) => vec![
                how_status(run.id, past.how, theme),
                shown(past.cpus().map(design::measured)),
                shown(past.memory.map(words::gb)),
                shown(past.took_ms.map(words::took)),
            ],
            (Sort::Queued, _) | (Sort::Ended, None) => vec![since],
        });
        cells
    }
}

fn how_status(id: u64, how: How, theme: &Theme) -> AnyElement {
    let (word, tone) = how.said();
    design::status(format!("run-{id}-how"), word, tone, theme).into_any_element()
}

fn row(
    view: &Compute,
    run: &Run,
    row: Stateful<Div>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let id = run.id;
    let is_open = view.run.ready().is_some_and(|open| open.id == id);
    let opens = cx.listener(move |view: &mut Compute, _: &ClickEvent, window, cx| {
        view.open_run(id, cx);
        let way_out = match one_page(view, cx) {
            true => "compute-run-page-back",
            false => "run-close",
        };
        if !window.touch() {
            window.focus(way_out);
        }
    });
    let is_beside = !one_page(view, cx);
    let (word, _) = how_it_stands(run);
    let says = say!(
        word_asked_by_who_run,
        word,
        who = view.who_aloud(run.account),
        run = what_runs(run),
        since = since(run)
    );
    let used = match &run.past {
        Some(past) => past.used(),
        None => run.uses.said(),
    };
    let says = [Some(says), used].into_iter().flatten();
    let says = says.collect::<Vec<_>>().join(", ");
    design::pressed(row.when(is_open, |row| row.bg(theme.accent_soft)), ladder)
        .role(Role::Button)
        .aria_label(say!(open_run_id, id))
        .aria_description(says)
        .when(is_beside, |row| row.aria_toggled(is_open.into()))
        .focusable()
        .on_click(opens)
}

fn table_head(sort: Sort, ladder: &Ladder, theme: &Theme) -> Div {
    let cells = sort.columns().into_iter();
    design::table_head(ladder, theme)
        .px(design::space::BLOCK)
        .children(cells.map(|(column, title)| design::cell(column, title)))
}

fn table_row(
    view: &Compute,
    sort: Sort,
    run: &Run,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let columns = sort.columns().into_iter().map(|(column, _)| column);
    let cells = columns.zip(sort.cells(view, run, theme));
    let line = design::table_row(SharedString::from(run_key(run.id)), ladder, theme)
        .px(design::space::BLOCK)
        .children(cells.map(|(column, said)| design::cell(column, said)));
    row(view, run, line, ladder, theme, cx)
}

fn phone_row(
    view: &Compute,
    run: &Run,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Stateful<Div> {
    let aside = match &run.past {
        Some(past) => Some(how_status(run.id, past.how, theme)),
        None => run.uses.in_short().map(|uses| {
            let uses = div().flex_none().text_type(ladder.secondary).child(uses);
            uses.into_any_element()
        }),
    };
    let head = design::wraps(div(), ladder)
        .flex()
        .items_center()
        .justify_between()
        .gap_x(design::space::SM)
        .child(design::row_title(what_runs(run), ladder, theme))
        .children(aside);
    let who = view.who(run.account);
    let caption = format!("#{} · {who} · {}", run.id, since(run));
    let caption = design::row_caption(caption, ladder, theme);
    let words = design::row_words(head)
        .min_w(px(0.))
        .child(view.accounts.once_named(caption, [&*who]));
    let line = design::row(run_key(run.id), ladder, theme).flex_none();
    row(view, run, line.child(words), ladder, theme, cx)
}

pub(super) fn section(
    view: &Compute,
    runs: Runs,
    narrow: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Compute>,
) -> Div {
    let sort = runs.sort;
    let head = design::section_head(sort.id(), runs.title, ladder, theme).child(runs.count);
    let shown = div().flex().flex_col().child(head);
    if runs.listed.is_empty() {
        let nothing = design::quiet(say!(this_computer_runs_nothing_now), theme);
        let place = div().px(design::space::BLOCK).py(design::space::SM);
        return shown.child(place.child(nothing));
    }
    let mut shown = shown.when(!narrow, |shown| {
        shown.child(table_head(sort, ladder, theme))
    });
    for run in runs.listed {
        shown = shown.child(match narrow {
            true => phone_row(view, run, ladder, theme, cx),
            false => table_row(view, sort, run, ladder, theme, cx),
        });
    }
    shown
}

/// How a run stands, or how it ended.
pub(super) fn how_it_stands(run: &Run) -> (&'static str, Tone) {
    match (run.placed, &run.past) {
        (_, Some(past)) => past.how.said(),
        (Placed::Running, None) => (say!(running), Tone::Good),
        (Placed::Queued, None) => (say!(queued), Tone::Quiet),
        (Placed::Ended, None) => (say!(ended), Tone::Quiet),
    }
}
