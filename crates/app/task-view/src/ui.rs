//! How tasks read on screen: the list (each row its item over its river, under the time axis), the
//! opened task beside it (head, people, brief and NOW, links as cards, steps) and its conversation
//! in a side panel; a body too narrow for them shows one at a time, the panel over the task.
use view::design::{Ladder, LinkCard, Nav, Page, Tone};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, relative};

use crate::read::status_word;
use crate::river::{Axis, Period, axis};
use crate::words::task_title;
use crate::{Head, Held, Row, Tasks, Word, held};

const LIST_SHARE: f32 = 0.35;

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
    let pressed =
        cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| view.open(Some(id), cx));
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

fn section(title: &'static str, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .child(caption(title, ladder, theme))
}

fn stamp(view: &mut Tasks, by: u64, time: u64, cx: &mut Context<Tasks>) -> String {
    format!("{} · {}", view.who(Some(by), cx), design::date(time))
}

fn head(
    view: &mut Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let owner = view.who(task.owner, cx);
    let requester = view.who(task.requester, cx);
    let opened = stamp(view, task.opened.by, task.opened.time, cx);
    let people = held(view.people.as_ref());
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
    let talk = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_talk(cx));
    let apart = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.open_apart(cx));
    let title = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(div().flex_1().min_w(px(0.)).child(design::row_title(
            task_title(task.id, &task.title),
            ladder,
            theme,
        )))
        .child(design::status(
            "task-status",
            status_word(task.status),
            tone(task.status),
            theme,
        ))
        .child(design::icon_button(
            "task-talk-toggle",
            design::icon("message-square", ladder.icon),
            "Conversation",
            ladder,
            theme,
            talk,
        ))
        .child(design::icon_button(
            "task-open",
            design::icon("maximize-2", ladder.icon),
            "Open separately",
            ladder,
            theme,
            apart,
        ));
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(title)
        .child(design::row_caption(
            format!("owner {owner} · asked by {requester} · opened by {opened}"),
            ladder,
            theme,
        ))
        .child(stack)
}

fn said_now(
    view: &mut Tasks,
    task: &Head,
    steps: &Held<crate::Said>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let side = px(design::width::SIDE as f32);
    let brief = match view.opened_brief().cloned() {
        Some(brief) => {
            let by = stamp(view, brief.by, brief.time, cx);
            section("Brief", ladder, theme)
                .child(div().child(brief.what))
                .child(caption(by, ladder, theme))
        }
        None => section("Brief", ladder, theme).child(design::quiet("No brief yet.", theme)),
    };
    let mut now = section("NOW", ladder, theme);
    now = match task.now.is_empty() {
        true => now.child(design::quiet("Nothing said yet.", theme)),
        false => now.child(div().child(task.now.clone())),
    };
    if let Some(at) = steps.rows.iter().find(|step| step.sets_now).cloned() {
        now = now.child(caption(stamp(view, at.by, at.time, cx), ladder, theme));
    }
    div()
        .flex()
        .flex_wrap()
        .border_b_1()
        .border_color(theme.border)
        .child(brief.flex_1().min_w(side))
        .child(now.flex_1().min_w(side))
}

fn links(view: &mut Tasks, ladder: &Ladder, theme: &Theme, cx: &mut Context<Tasks>) -> Div {
    let links = held(view.links.as_ref());
    let mut linked = section("Links", ladder, theme)
        .border_b_1()
        .border_color(theme.border);
    if let Some(state) = listing_state(&links, theme) {
        linked = linked.child(state);
    }
    for (index, link) in links.rows.iter().enumerate() {
        let toggled = link.clone();
        let toggle = cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| {
            view.toggle_card(&toggled, cx)
        });
        let paned = link.clone();
        let open = cx
            .listener(move |_: &mut Tasks, _: &ClickEvent, _, cx| cx.host().open_link_pane(&paned));
        let card = LinkCard {
            link,
            label: view.labels.label(link),
            caption: None,
            unfolded: view.unfolded.contains(link),
            frame_h: px(view.frame_h),
        };
        let id = format!("link-{index}");
        linked = linked.child(design::link_card(&id, card, ladder, theme, toggle, open));
    }
    if links.more {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_links(cx));
        linked = linked.child(more_button("more-links", ladder, theme, more));
    }
    linked
}

fn steps(
    view: &mut Tasks,
    steps: &Held<crate::Said>,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let mut said = section("Steps", ladder, theme);
    if let Some(state) = listing_state(steps, theme) {
        said = said.child(state);
    }
    for (index, step) in steps.rows.iter().enumerate() {
        let by = stamp(view, step.by, step.time, cx);
        let about = (step.link.as_deref()).map(|link| {
            design::link(
                format!("step-link-{index}"),
                view.labels.shown(link),
                link.to_owned(),
                ladder,
                theme,
            )
        });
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
    said
}

fn body(
    view: &mut Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    view.show_labels(cx);
    let held_steps = held(view.steps.as_ref());
    div()
        .flex()
        .flex_col()
        .child(head(view, task, ladder, theme, cx))
        .child(said_now(view, task, &held_steps, ladder, theme, cx))
        .child(links(view, ladder, theme, cx))
        .child(steps(view, &held_steps, ladder, theme, cx))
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

fn talk(view: &Tasks, ladder: &Ladder, theme: &Theme, cx: &mut Context<Tasks>) -> Stateful<Div> {
    let close = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.toggle_talk(cx));
    let head = div()
        .flex_none()
        .px(design::space::MD)
        .py(design::space::SM)
        .flex()
        .items_center()
        .gap(design::space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .font_weight(FontWeight::MEDIUM)
                .child("Conversation"),
        )
        .child(design::icon_button(
            "task-talk-close",
            design::icon("x", ladder.icon_row),
            "Close",
            ladder,
            theme,
            close,
        ));
    let frame = view.talk_link().map(|link| {
        view::embed("task-talk-frame", link)
            .given(conversations::frame::encode(
                &conversations::frame::Given::default(),
            ))
            .flex_1()
            .min_h_0()
            .w_full()
    });
    div()
        .id("task-talk")
        .h_full()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .bg(theme.background)
        .child(head)
        .children(frame)
}

fn task_page(
    view: &mut Tasks,
    id: u32,
    beside: bool,
    talk_over: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Page {
    let title = match view.opened_task() {
        Some(task) => task_title(task.id, &task.title),
        None => format!("T-{id}"),
    };
    let nav = match beside {
        true => Nav::Child,
        false => Nav::back(
            1,
            cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.back(cx)),
        ),
    };
    let scrolled = div()
        .id("task-body")
        .size_full()
        .overflow_y_scroll()
        .child(opened(view, id, ladder, theme, cx));
    let over =
        talk_over.then(|| design::over("task-talk-over", talk(view, ladder, theme, cx), theme));
    design::page("task-page", title, nav, ladder, theme).child(
        div()
            .relative()
            .flex_1()
            .min_h(px(0.))
            .child(scrolled)
            .children(over),
    )
}

impl Render for Tasks {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::ladder(window.touch());
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        self.frame_h = f32::from(viewport.height) / 3.;
        self.settle(cx);
        let side = design::width::SIDE as f32;
        let beside = design::docks(width, design::width::DETAIL as f32, side);
        let list_w = side.max(width * LIST_SHARE);
        let task_keeps = design::width::DETAIL as f32 + if beside { list_w } else { 0. };
        let talk_docks = design::docks(width, task_keeps, side);
        let shows_list = beside || self.opened.is_none();
        let list_pane = shows_list.then(|| {
            let pane = div().h_full().flex().flex_col();
            let pane = match (beside, self.opened.is_some()) {
                (true, true) => pane
                    .w(relative(LIST_SHARE))
                    .min_w(px(side))
                    .flex_none()
                    .border_r_1()
                    .border_color(theme.border),
                _ => pane.flex_1().min_w(px(0.)),
            };
            pane.child(listing(self, ladder, &theme, cx))
        });
        let talk_open = self.talk;
        let task_pane = self.opened.map(|id| {
            let page = task_page(
                self,
                id,
                beside,
                talk_open && !talk_docks,
                ladder,
                &theme,
                cx,
            );
            div()
                .h_full()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .child(page)
        });
        let docked_talk = (self.opened.is_some() && talk_open && talk_docks).then(|| {
            div()
                .h_full()
                .w(px(side))
                .flex_none()
                .border_l_1()
                .border_color(theme.border)
                .child(talk(self, ladder, &theme, cx))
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
            .children(task_pane)
            .children(docked_talk)
    }
}
