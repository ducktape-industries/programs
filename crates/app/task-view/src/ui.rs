//! How tasks read on screen: the list, a section per status under the time axis, each head its
//! status and count and each row its item over its river, and beside it (or in its place on a
//! narrow body) the opened task, which `detail` draws.
use view::design::{Ladder, Nav, Page, Tone};
use view::prelude::*;
use view::{Div, Stateful, relative};

use crate::read::status_word;
use crate::river::{Axis, Period, axis};
use crate::sections::ORDER;
use crate::words::task_title;
use crate::{Held, Row, Tasks, Word, detail, list_width};

pub(crate) const LIST_SHARE: f32 = 0.35;

pub(crate) fn tone(word: Word) -> Tone {
    match word {
        Word::Active => Tone::Good,
        Word::Waiting => Tone::Warning,
        Word::Todo | Word::Done | Word::Cancelled => Tone::Quiet,
    }
}

fn ink(word: Word, theme: &Theme) -> Hsla {
    match word {
        Word::Active => theme.success,
        Word::Waiting => theme.warning,
        Word::Todo => theme.accent,
        Word::Done | Word::Cancelled => theme.faint,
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
    design::in_progress_after(quiet_line(READING, theme).id(id), READING, theme)
}

pub(crate) fn more_button(
    id: &'static str,
    ladder: &Ladder,
    theme: &Theme,
    pressed: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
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
    let aged = |row: &&Row| design::ago(drawn, row.updated) != design::ago(later, row.updated);
    let openings = || rows.iter().map(|row| row.opened);
    let was = axis(openings(), drawn, view.period);
    let will = axis(openings(), later, view.period);
    let labels = |axis: &Axis| -> Vec<String> {
        let ticks = axis.ticks(across, design::width::LABEL as f32);
        ticks.into_iter().map(|time| when(time, axis)).collect()
    };
    let an_age_moved = rows.iter().any(aged);
    let the_bars_slid = !rows.is_empty() && was.slides(later, across);
    let a_tick_moved = labels(&was) != labels(&will);
    an_age_moved || the_bars_slid || a_tick_moved
}

impl Tasks {
    fn beside(&self) -> bool {
        let side = design::width::SIDE as f32;
        design::docks(self.width, design::width::DETAIL as f32, side)
    }

    fn list_drawn(&self) -> Option<f32> {
        match (self.beside(), self.opened) {
            (_, None) => Some(self.width),
            (true, Some(_)) => Some(list_width(self.list_w, self.width)),
            (false, Some(_)) => None,
        }
    }

    pub(crate) fn ticked(&mut self, time: u64, cx: &mut Context<Self>) {
        let Some(across) = self.list_drawn() else {
            self.now = Some(time);
            return;
        };
        let drawn = self.now;
        let redraw = drawn.is_none_or(|drawn| reads_otherwise(self, across, drawn, time));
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
        .bg(ink(row.status, theme))
        .when(!bar.cut, |drawn| drawn.rounded_full());
    track.child(drawn)
}

fn axis_head(
    view: &Tasks,
    axis: &Axis,
    list_drawn: f32,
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
    let across = axis.ticks(list_drawn, design::width::LABEL as f32);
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
    let writer = view.who(Some(row.updated_by), cx);
    let first = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_w(px(0.))
        .child(design::row_title(
            task_title(row.id, &row.title),
            ladder,
            theme,
        ))
        .child(caption(design::ago(now, row.updated), ladder, theme));
    let second = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_w(px(0.))
        .child(design::status(
            format!("status-{}", row.id),
            status_word(row.status),
            tone(row.status),
            theme,
        ))
        .child(design::avatar(&writer, ladder.icon_row, theme))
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
    let (chevron, action) = match view.folded.has(word) {
        true => ("chevron-right", "Show"),
        false => ("chevron-down", "Hide"),
    };
    let count = view.count_of(word).map(|count| count.to_string());
    let pressed = cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| view.fold(word, cx));
    let end = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .children(count)
        .child(design::icon(chevron, ladder.icon_row));
    let head = design::section_head(format!("section-{named}"), named, ladder, theme)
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
    list_drawn: f32,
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
        .flex_none()
        .p(design::space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .child(axis_head(view, &axis, list_drawn, ladder, theme, cx));
    let mut grid = (div().id("tasks-list").flex().flex_col().flex_1())
        .min_h(px(0.))
        .overflow_y_scroll()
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
        for row in &rows.rows {
            options = options.child(task_row(view, row, &axis, now, ladder, theme, cx));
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

fn listing(
    view: &mut Tasks,
    list_drawn: f32,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Page {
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
        (None, Some(0)) => page.child(design::empty_state(
            "tasks-empty",
            "list-checks",
            "No tasks",
            "A task shows here once someone opens one.",
            ladder,
            theme,
        )),
        (None, _) => page.child(list(view, list_drawn, ladder, theme, cx)),
    }
}

impl Render for Tasks {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::ladder(window.touch());
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        self.width = width;
        self.frame_h = f32::from(viewport.height) / 3.;
        self.settle(cx);
        let beside = self.beside();
        let list_w = list_width(self.list_w, width);
        let list_beside = beside && self.opened.is_some();
        self.pane_w = match list_beside {
            true => width - list_w,
            false => width,
        };
        let list_pane = self.list_drawn().map(|list_drawn| {
            let pane = div().h_full().flex().flex_col();
            let pane = match list_beside {
                true => pane.w(px(list_w)).flex_none(),
                false => pane.flex_1().min_w(px(0.)),
            };
            pane.child(listing(self, list_drawn, ladder, &theme, cx))
        });
        let list_edge = list_beside.then(|| {
            design::divider(
                "tasks-list-resize",
                "Resize the task list",
                crate::list_held(self.list_w, width),
                &theme,
                cx,
                |view: &mut Tasks, dx| view.drag_list(dx),
            )
        });
        let task_pane = self.opened.map(|id| {
            let page = detail::task_page(self, id, beside, ladder, &theme, cx);
            div()
                .h_full()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .child(page)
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
