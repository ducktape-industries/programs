//! How tasks read on screen: the list, each row its item over its river under the time axis, and
//! beside it (or in its place on a narrow body) the opened task, which `detail` draws.
use view::design::{Ladder, Nav, Page, Tone};
use view::prelude::*;
use view::{Div, Stateful, relative};

use crate::read::status_word;
use crate::river::{Axis, Period, axis};
use crate::words::task_title;
use crate::{Held, Row, Tasks, Word, detail, held, list_width};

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

pub(crate) fn listing_state<T>(held: &Held<T>, theme: &Theme) -> Option<Div> {
    if let Some(refusal) = &held.failed {
        return Some(
            div()
                .px(design::space::BLOCK)
                .py(design::space::SM)
                .child(design::quiet(design::sentence(refusal), theme)),
        );
    }
    match (held.loading, held.rows.is_empty()) {
        (true, _) => Some(quiet_line("Reading…", theme)),
        (false, true) => Some(quiet_line("None.", theme)),
        (false, false) => None,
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
    let ticks = (div().id("ticks").flex().justify_between().w_full()).children(
        (axis.ticks().into_iter().enumerate()).map(|(n, time)| {
            caption(when(time, axis), ladder, theme)
                .id(format!("tick-{n}"))
                .whitespace_nowrap()
        }),
    );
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

fn list(
    view: &mut Tasks,
    rows: &Held<Row>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let now = view
        .now
        .unwrap_or_else(|| rows.rows.iter().map(|row| row.updated).max().unwrap_or(0));
    let axis = axis(rows.rows.iter().map(|row| row.opened), now, view.period);
    let head = div()
        .flex_none()
        .p(design::space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .child(axis_head(view, &axis, ladder, theme, cx));
    let mut grid = (div().id("tasks-list").flex().flex_col().flex_1())
        .min_h(px(0.))
        .overflow_y_scroll()
        .child(head);
    if let Some(state) = listing_state(rows, theme) {
        grid = grid.child(state);
    }
    let mut options = (div().id("tasks-options").flex().flex_col().flex_none())
        .role(Role::ListBox)
        .aria_label("Tasks");
    for row in &rows.rows {
        options = options.child(task_row(view, row, &axis, now, ladder, theme, cx));
    }
    grid = grid.child(options);
    if rows.more {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_rows(cx));
        grid = grid.child(more_button("more-tasks", ladder, theme, more).flex_none());
    }
    grid
}

fn listing(view: &mut Tasks, ladder: &Ladder, theme: &Theme, cx: &mut Context<Tasks>) -> Page {
    let rows = held(view.rows.as_ref());
    let page = design::page("tasks-page", "Tasks", Nav::Child, ladder, theme);
    let read_and_empty = !rows.loading && rows.rows.is_empty();
    match &rows.failed {
        Some(refusal) if rows.rows.is_empty() => {
            let retry = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.reread(cx));
            page.child(design::refused(
                "tasks",
                design::sentence(refusal),
                ladder,
                theme,
                retry,
            ))
        }
        _ if read_and_empty => page.child(design::empty_state(
            "tasks-empty",
            "list-checks",
            "No tasks",
            "A task shows here once someone opens one.",
            ladder,
            theme,
        )),
        _ => page.child(list(view, &rows, ladder, theme, cx)),
    }
}

impl Render for Tasks {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::ladder(window.touch());
        let width = f32::from(window.viewport_size().width);
        self.width = width;
        self.settle(cx);
        let side = design::width::SIDE as f32;
        let beside = design::docks(width, design::width::DETAIL as f32, side);
        let list_w = list_width(self.list_w, width);
        let list_beside = beside && self.opened.is_some();
        let shows_list = beside || self.opened.is_none();
        let list_pane = shows_list.then(|| {
            let pane = div().h_full().flex().flex_col();
            let pane = match list_beside {
                true => pane.w(px(list_w)).flex_none(),
                false => pane.flex_1().min_w(px(0.)),
            };
            pane.child(listing(self, ladder, &theme, cx))
        });
        let list_edge = list_beside.then(|| {
            design::divider(
                "tasks-list-resize",
                "Resize the task list",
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
        let pushed = !beside && self.opened.is_some();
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
