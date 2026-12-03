//! How tasks read on screen. The list window is one grid of rows: the head row holds the time axis
//! and the period choice, and each task row is one element whose item half and river half share
//! its height; on a phone the river is a strip under the item. A task's window shows its head and
//! participants, brief, NOW, links and steps.
use view::design::{Ladder, Nav, Page, Tone};
use view::prelude::*;
use view::{Div, Stateful, relative};

use crate::read::status_word;
use crate::river::{Axis, Period, axis};
use crate::words::task_title;
use crate::{Card, Head, Held, Row, Tasks, Word, held};

fn tone(word: Word) -> Tone {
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

fn caption(text: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(text.into())
}

fn quiet_line(text: &'static str, theme: &Theme) -> Div {
    div()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .child(design::quiet(text, theme))
}

fn more_button(
    id: &'static str,
    ladder: &Ladder,
    theme: &Theme,
    pressed: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .p(design::space::BLOCK)
        .child(design::button(id, "Show more", ladder, theme, pressed).small())
}

fn listing_state<T>(held: &Held<T>, theme: &Theme) -> Option<Div> {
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
    let mut ticks = div().relative().w_full().h(ladder.row_tall / 2.);
    for (at, time) in axis.ticks() {
        let label = caption(when(time, axis), ladder, theme)
            .absolute()
            .top_0()
            .left(relative(at));
        ticks = ticks.child(label);
    }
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
    let pressed =
        cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| view.open_task(id, cx));
    let item = item(view, row, now, ladder, theme, cx);
    let river = river_track(row, axis, theme);
    let element = design::row(format!("task-{id}"), ladder, theme)
        .min_h(ladder.row_tall)
        .flex_none()
        .py(design::space::MD);
    let element = match ladder.touch {
        true => element
            .flex_col()
            .items_stretch()
            .gap(design::space::SM)
            .child(item)
            .child(river),
        false => element
            .items_center()
            .child(item.w_1_2().flex_none().pr(design::space::BLOCK))
            .child(div().w_1_2().flex_none().child(river)),
    };
    design::pressed(element, ladder)
        .role(Role::Button)
        .aria_label(format!("Open task {id}"))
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
    let head = axis_head(view, &axis, ladder, theme, cx);
    let head = match ladder.touch {
        true => div().p(design::space::BLOCK).child(head),
        false => div()
            .flex()
            .items_end()
            .p(design::space::BLOCK)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .w_1_2()
                    .flex_none()
                    .child(caption("Task", ladder, theme)),
            )
            .child(div().w_1_2().flex_none().child(head)),
    };
    let mut grid =
        (div().id("tasks-list").flex().flex_col().overflow_y_scroll()).child(head.flex_none());
    if let Some(state) = listing_state(rows, theme) {
        grid = grid.child(state);
    }
    for row in &rows.rows {
        grid = grid.child(task_row(view, row, &axis, now, ladder, theme, cx));
    }
    if rows.more {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_rows(cx));
        grid = grid.child(more_button("more-tasks", ladder, theme, more).flex_none());
    }
    grid
}

fn section(title: &'static str, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(caption(title, ladder, theme))
}

fn stamp(view: &mut Tasks, by: u64, time: u64, cx: &mut Context<Tasks>) -> String {
    format!("{} · {}", view.who(Some(by), cx), design::date(time))
}

fn linked_link(
    view: &Tasks,
    id: String,
    link: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    design::link(id, view.labels.shown(link), link.to_owned(), ladder, theme)
}

fn card(
    view: &mut Tasks,
    card: &Card,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let kept = card.linked.map(|(by, time)| {
        caption(
            format!("linked by {}", stamp(view, by, time, cx)),
            ladder,
            theme,
        )
    });
    div()
        .flex()
        .flex_col()
        .child(linked_link(
            view,
            format!("link-{}", card.link),
            &card.link,
            ladder,
            theme,
        ))
        .children(kept)
}

fn body(
    view: &mut Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    view.show_labels(cx);
    let owner = view.who(task.owner, cx);
    let requester = view.who(task.requester, cx);
    let opened = stamp(view, task.opened.by, task.opened.time, cx);
    let people = held(view.people.as_ref());
    let links = held(view.links.as_ref());
    let steps = held(view.steps.as_ref());
    let mut stack = div()
        .id("participants")
        .flex()
        .items_center()
        .gap(design::space::XS);
    for account in &people.rows {
        let name = view.who(Some(*account), cx);
        stack = stack.child(
            design::avatar(&name, ladder.icon_row, theme)
                .id(format!("person-{account}"))
                .role(Role::Image)
                .aria_label(name),
        );
    }
    if people.more {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_people(cx));
        stack = stack.child(design::button("more-people", "More", ladder, theme, more).small());
    }
    let head = div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(design::space::SM)
                .child(design::row_title(
                    task_title(task.id, &task.title),
                    ladder,
                    theme,
                ))
                .child(design::status(
                    "task-status",
                    status_word(task.status),
                    tone(task.status),
                    theme,
                )),
        )
        .child(design::row_caption(
            format!("owner {owner} · asked by {requester} · opened by {opened}"),
            ladder,
            theme,
        ))
        .child(stack);
    let brief = match view.opened_brief().cloned() {
        Some(brief) => {
            let by = stamp(view, brief.by, brief.time, cx);
            section("Brief", theme, ladder)
                .child(div().child(brief.what))
                .child(caption(by, ladder, theme))
        }
        None => section("Brief", theme, ladder).child(design::quiet("No brief yet.", theme)),
    };
    let mut now = section("NOW", theme, ladder);
    now = match task.now.is_empty() {
        true => now.child(design::quiet("Nothing said yet.", theme)),
        false => now.child(div().child(task.now.clone())),
    };
    if let Some(at) = steps.rows.iter().find(|step| step.sets_now).cloned() {
        now = now.child(caption(stamp(view, at.by, at.time, cx), ladder, theme));
    }
    let mut linked = section("Links", theme, ladder);
    if let Some(state) = listing_state(&links, theme) {
        linked = linked.child(state);
    }
    for each in &links.rows {
        linked = linked.child(card(view, each, ladder, theme, cx));
    }
    if links.more {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_links(cx));
        linked = linked.child(more_button("more-links", ladder, theme, more));
    }
    let mut said = section("Steps", theme, ladder);
    if let Some(state) = listing_state(&steps, theme) {
        said = said.child(state);
    }
    for (index, step) in steps.rows.iter().enumerate() {
        let by = stamp(view, step.by, step.time, cx);
        let about = (step.link.as_deref())
            .map(|link| linked_link(view, format!("step-link-{index}"), link, ladder, theme));
        let words = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(design::space::XS)
            .children(about)
            .child(div().child(step.what.clone()));
        said = said.child(
            div()
                .flex()
                .flex_col()
                .child(words)
                .child(caption(by, ladder, theme)),
        );
    }
    if steps.more {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_steps(cx));
        said = said.child(more_button("more-steps", ladder, theme, more));
    }
    div()
        .flex()
        .flex_col()
        .child(head)
        .child(brief)
        .child(now)
        .child(linked)
        .child(said)
}

fn opened(
    view: &mut Tasks,
    id: u32,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    match &*view.task {
        Loadable::Ready(Some(task)) | Loadable::Reloading(Some(task), _) => {
            let task = task.clone();
            body(view, &task, ladder, theme, cx)
        }
        Loadable::Ready(None) | Loadable::Reloading(None, _) => div()
            .p(design::space::BLOCK)
            .child(design::quiet(format!("No task {id}."), theme)),
        Loadable::Failed(refusal) => {
            let retry = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.reread_task(cx));
            div().child(design::refused(
                "task",
                design::sentence(refusal),
                ladder,
                theme,
                retry,
            ))
        }
        _ => quiet_line("Reading…", theme),
    }
}

impl Render for Tasks {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let touch = window.touch();
        let ladder = &design::ladder(touch);
        self.settle(cx);
        let page: Page = match self.opened {
            Some(id) => {
                let title = match self.opened_task() {
                    Some(task) => task_title(task.id, &task.title),
                    None => format!("T-{id}"),
                };
                design::page("task-page", title, Nav::Child, ladder, &theme).child(
                    div()
                        .id("task-body")
                        .flex_1()
                        .min_h(px(0.))
                        .overflow_y_scroll()
                        .child(opened(self, id, ladder, &theme, cx)),
                )
            }
            None => {
                let rows = held(self.rows.as_ref());
                let listing = design::page("tasks-page", "Tasks", Nav::Child, ladder, &theme);
                let read_and_empty = !rows.loading && rows.rows.is_empty();
                match &rows.failed {
                    Some(refusal) if rows.rows.is_empty() => {
                        let retry =
                            cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.reread(cx));
                        listing.child(design::refused(
                            "tasks",
                            design::sentence(refusal),
                            ladder,
                            &theme,
                            retry,
                        ))
                    }
                    _ if read_and_empty => listing.child(design::empty_state(
                        "tasks-empty",
                        "list-checks",
                        "No tasks",
                        "A task shows here once someone opens one.",
                        ladder,
                        &theme,
                    )),
                    _ => listing.child(list(self, &rows, ladder, &theme, cx)),
                }
            }
        };
        div()
            .id("tasks")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(page)
    }
}
