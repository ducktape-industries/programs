//! How tasks read on screen: the list, a section per status under the time axis, each head its
//! status and count and each row its item over its river, and beside it (or in its place on a
//! narrow body) the opened task, which `detail` draws.
use view::design::{Ladder, Nav, Page, Tone};
use view::prelude::*;
use view::{Div, Stateful, relative};

use crate::panes::Panes;
use crate::read::status_word;
use crate::river::{Axis, Period, axis};
use crate::sections::ORDER;
use crate::words::task_title;
use crate::{Held, Row, Tasks, Word, detail, waits};

pub(crate) fn tone(word: Word) -> Tone {
    match word {
        Word::Active => Tone::Good,
        Word::Waiting => Tone::Warning,
        Word::Todo | Word::Done | Word::Cancelled => Tone::Quiet,
    }
}

fn ink(row: &Row, theme: &Theme) -> Hsla {
    match (row.status, &row.wait) {
        (Word::Active, _) => theme.success,
        (Word::Waiting, Some(wait)) if wait.unwoken => theme.danger,
        (Word::Waiting, Some(_)) => theme.warning,
        (Word::Todo, _) => theme.accent,
        (Word::Waiting, None) | (Word::Done | Word::Cancelled, _) => theme.faint,
    }
}

pub(crate) fn caption(text: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(text.into())
}

pub(crate) fn quiet_line(text: &'static str, theme: &Theme) -> Div {
    div()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(design::quiet(text, theme))
}

const READING: &str = "Reading";

pub(crate) fn reading_line(id: impl Into<ElementId>, theme: &Theme) -> Stateful<Div> {
    design::spinner_after(quiet_line(READING, theme).id(id), READING, theme)
}

pub(crate) fn more_button(
    id: &'static str,
    ladder: &Ladder,
    theme: &Theme,
    pressed: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(format!("{id}-line"))
        .motion(design::slides())
        .p(design::space::BLOCK)
        .child(design::button(id, "Show more", ladder, theme, pressed).small())
}

pub(crate) fn listing_state<T>(held: &Held<T>, named: &str, theme: &Theme) -> Option<AnyElement> {
    if let Some(refusal) = &held.failed {
        return Some(
            div()
                .px(design::space::BLOCK)
                .py(design::space::SM)
                .child(design::quiet(design::sentence(refusal), theme))
                .into_any_element(),
        );
    }
    match (held.loading, held.rows.is_empty()) {
        (true, _) => {
            let reading = reading_line(format!("tasks-reading-{named}"), theme);
            Some(reading.into_any_element())
        }
        (false, true) => Some(quiet_line("None.", theme).into_any_element()),
        (false, false) => None,
    }
}

fn held_sections(view: &Tasks) -> Vec<(Word, Option<Held<Row>>)> {
    (ORDER.into_iter())
        .map(|word| (word, view.section(word).map(|pages| pages.held())))
        .collect()
}

fn shown_rows(held: &[(Word, Option<Held<Row>>)]) -> Vec<&Row> {
    (held.iter())
        .flat_map(|(_, rows)| rows.iter().flat_map(|rows| &rows.rows))
        .collect()
}

fn reads_otherwise(view: &Tasks, across: f32, drawn: u64, later: u64) -> bool {
    let held = held_sections(view);
    let rows = shown_rows(&held);
    let aged = |since: u64| design::ago(drawn, since) != design::ago(later, since);
    let openings = || rows.iter().map(|row| row.opened);
    let was = axis(openings(), drawn, view.period);
    let will = axis(openings(), later, view.period);
    let labels = |axis: &Axis| -> Vec<String> {
        let ticks = axis.ticks(across, design::width::LABEL as f32);
        ticks.into_iter().map(|time| when(time, axis)).collect()
    };
    let an_age_moved = rows.iter().any(|row| aged(row.updated));
    let a_wait_aged = view.yours_since().into_iter().any(aged);
    let the_bars_slid = !rows.is_empty() && was.slides(later, across);
    let a_tick_moved = labels(&was) != labels(&will);
    an_age_moved || a_wait_aged || the_bars_slid || a_tick_moved
}

impl Tasks {
    pub(crate) fn ticked(&mut self, time: u64, cx: &mut Context<Self>) {
        let panes = Panes::of(self);
        let across = cx.measure(move |size| panes.list_across(size.width));
        let waits = self.opened_waits_since();
        let nothing_ages = across.is_none() && waits.is_none();
        if nothing_ages {
            self.now = Some(time);
            return;
        }
        let redraw = self.now.is_none_or(|drawn| {
            let aged = |since: u64| design::ago(drawn, since) != design::ago(time, since);
            let the_list = |across| reads_otherwise(self, across, drawn, time);
            waits.is_some_and(aged) || across.is_some_and(the_list)
        });
        if redraw {
            self.now = Some(time);
            cx.notify();
        }
    }
}

fn when(time: u64, axis: &Axis) -> String {
    match axis.within_a_day() {
        true => design::clock(time),
        false => design::day(time),
    }
}

fn river_track(row: &Row, axis: &Axis, theme: &Theme) -> Div {
    let track = div().relative().w_full().h(design::space::SM);
    let Some(bar) = axis.bar(row.opened, row.finished) else {
        return track;
    };
    let width = (bar.end - bar.start).max(0.005);
    let drawn = div()
        .id(format!("bar-{}", row.id))
        .absolute()
        .top_0()
        .h_full()
        .left(relative(bar.start))
        .w(relative(width))
        .bg(ink(row, theme))
        .when(!bar.cut, |drawn| drawn.rounded_full());
    track.child(drawn)
}

fn axis_head(
    view: &Tasks,
    axis: &Axis,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let picked = Period::EVERY
        .iter()
        .position(|period| *period == view.period);
    let choices = Period::EVERY.iter().map(|period| {
        (
            ElementId::from(format!("period-{}", period.word())),
            period.word().into(),
        )
    });
    let entity = cx.entity().downgrade();
    let periods = design::segmented(
        "period",
        "Period",
        ladder,
        theme,
        picked,
        choices,
        move |index, _, cx| {
            let period = Period::EVERY[index];
            let _ = entity.update(cx, |view, cx| view.pick_period(period, cx));
        },
    );
    let (panes, timed) = (Panes::of(view), *axis);
    let across = cx.measure(move |size| panes.ticks(timed, size.width));
    let row = (div().id("ticks").flex().justify_between()).gap(design::space::SM);
    let ticks = row
        .w_full()
        .children((across.into_iter().enumerate()).map(|(n, time)| {
            caption(when(time, axis), ladder, theme)
                .id(format!("tick-{n}"))
                .whitespace_nowrap()
        }));
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .child(div().flex().justify_end().child(periods))
        .child(ticks)
}

fn item(
    view: &mut Tasks,
    row: &Row,
    now: u64,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let writer = view.face(row.updated_by, cx);
    let state = waits::state(view, row, theme, cx);
    let title = design::row_title(task_title(row.id, &row.title), ladder, theme);
    let ago = caption(design::ago(now, row.updated), ladder, theme);
    let first = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_w(px(0.))
        .child(title.flex_1())
        .child(ago.flex_none());
    let second = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_w(px(0.))
        .child(state)
        .child(design::face(writer, ladder.icon_row, theme))
        .child(caption(row.now.clone(), ladder, theme).truncate());
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .min_w(px(0.))
        .child(first)
        .child(second)
}

fn task_row(
    view: &mut Tasks,
    row: &Row,
    axis: &Axis,
    now: u64,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let id = row.id;
    let picked = view.opened == Some(id);
    let pressed = cx.listener(move |view: &mut Tasks, click: &ClickEvent, window, cx| {
        let in_a_new_window = window.secondary_held(click.modifiers());
        view.pick(id, in_a_new_window, cx)
    });
    let item = item(view, row, now, ladder, theme, cx);
    let element = design::row(format!("task-{id}"), ladder, theme)
        .min_h(ladder.row_tall)
        .flex_none()
        .py(design::space::MD)
        .flex_col()
        .items_stretch()
        .gap(design::space::SM)
        .when(picked, |element| element.bg(theme.accent_soft))
        .child(item)
        .child(river_track(row, axis, theme));
    design::pressed(element, ladder)
        .role(Role::ListBoxOption)
        .aria_label(format!("Open task {id}"))
        .aria_selected(picked)
        .focusable()
        .on_click(pressed)
}

fn section_head(
    view: &Tasks,
    word: Word,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let named = status_word(word);
    let folded = view.folded.has(word);
    let count = view.count_of(word).map(|count| count.to_string());
    let pressed = cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| view.fold(word, cx));
    fold_head(named, named, folded, count, ladder, theme, pressed)
}

pub(crate) fn fold_head(
    id: &str,
    named: &'static str,
    folded: bool,
    count: Option<String>,
    ladder: &Ladder,
    theme: &Theme,
    pressed: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (chevron, action) = match folded {
        true => ("chevron-right", "Show"),
        false => ("chevron-down", "Hide"),
    };
    let end = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .children(count)
        .child(design::icon(chevron, ladder.icon_row));
    let head = design::section_head(format!("section-{id}"), named, ladder, theme)
        .motion(design::slides())
        .flex_none()
        .border_b_1()
        .border_color(theme.border)
        .child(end);
    design::pressed(head, ladder)
        .role(Role::Button)
        .aria_label(format!("{action} the {named} tasks"))
        .focusable()
        .on_click(pressed)
}

fn more_id(word: Word) -> &'static str {
    match word {
        Word::Active => "more-Active",
        Word::Waiting => "more-Waiting",
        Word::Todo => "more-Todo",
        Word::Done => "more-Done",
        Word::Cancelled => "more-Cancelled",
    }
}

fn list(
    view: &mut Tasks,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let held = held_sections(view);
    let shown = shown_rows(&held);
    let newest = shown.iter().map(|row| row.updated).max().unwrap_or(0);
    let now = view.now.unwrap_or(newest);
    let axis = axis(shown.iter().map(|row| row.opened), now, view.period);
    let head = div()
        .id("tasks-axis")
        .motion(design::slides())
        .flex_none()
        .p(design::space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .child(axis_head(view, &axis, ladder, theme, cx));
    let yours = waits::yours(view, now, ladder, theme, cx);
    let mut grid = (div().id("tasks-list").flex().flex_col().flex_1())
        .min_h(px(0.))
        .overflow_y_scroll()
        .children(yours)
        .child(head);
    for (word, rows) in held {
        grid = grid.child(section_head(view, word, ladder, theme, cx));
        let Some(rows) = rows else {
            continue;
        };
        let named = status_word(word);
        if let Some(state) = listing_state(&rows, named, theme) {
            grid = grid.child(state);
        }
        let mut options = (div()
            .id(format!("tasks-{named}"))
            .flex()
            .flex_col()
            .flex_none())
        .role(Role::ListBox)
        .aria_label(named);
        let listed = rows.rows.iter().map(|row| row.id);
        let came = view.listed.entry(word).or_default().turns(listed, cx);
        for row in &rows.rows {
            let turn = came.get(&row.id).copied();
            let row = task_row(view, row, &axis, now, ladder, theme, cx);
            options = options.child(row.motion(design::appears_in_turn(turn, design::reorders())));
        }
        grid = grid.child(options);
        if rows.more {
            let more =
                cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| view.more_in(word, cx));
            grid = grid.child(more_button(more_id(word), ladder, theme, more).flex_none());
        }
    }
    grid
}

fn listing(view: &mut Tasks, ladder: &Ladder, theme: &Theme, cx: &mut Context<Tasks>) -> Page {
    let page = design::page("tasks-page", "Tasks", Nav::Child, ladder, theme);
    let total =
        (view.counts.ready()).map(|counts| counts.iter().map(|(_, count)| count).sum::<u64>());
    match (view.counts.failed(), total) {
        (Some(refusal), _) => {
            let retry = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.reread(cx));
            page.child(design::refused(
                "tasks",
                design::sentence(refusal),
                ladder,
                theme,
                retry,
            ))
        }
        (None, Some(0)) => page.child(design::empty_scene(
            "tasks-empty",
            scene_view::in_a_hammock(),
            "No tasks",
            "A task shows here once someone opens one.",
            ladder,
            theme,
        )),
        (None, _) => page.child(list(view, ladder, theme, cx)),
    }
}

impl Render for Tasks {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::ladder(window.touch());
        self.settle(cx);
        self.show_labels(cx);
        let panes = Panes::of(self);
        let beside = cx.measure(move |size| panes.beside(size.width));
        let list_beside = beside && self.opened.is_some();
        let list_drawn = beside || self.opened.is_none();
        let list_pane = list_drawn.then(|| {
            let pane = div().h_full().flex().flex_col();
            let pane = match list_beside {
                true => panes.list.pane(pane),
                false => pane.flex_1().min_w(px(0.)),
            };
            pane.child(listing(self, ladder, &theme, cx))
        });
        let list_edge = list_beside.then(|| {
            design::divider(
                "tasks-list-resize",
                "Resize the task list",
                |view: &Tasks, size| Panes::of(view).list.held(size),
                &theme,
                cx,
                |view: &mut Tasks, width| view.list_w = width,
            )
        });
        let task_pane = self.opened.map(|id| {
            let page = detail::task_page(self, id, beside, ladder, &theme, cx);
            let pane = div().h_full().flex().flex_col().child(page);
            match list_beside {
                true => panes.list.rest(pane),
                false => pane.flex_1().min_w(px(0.)),
            }
        });
        let pushed = !beside && self.opened.is_some() && self.visits.pops(1);
        div()
            .id("tasks")
            .size_full()
            .flex()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(pushed, |root| {
                root.on_back(cx.listener(|view: &mut Tasks, _: &BackEvent, _, cx| view.back(cx)))
            })
            .children(list_pane)
            .children(list_edge)
            .children(task_pane)
    }
}
