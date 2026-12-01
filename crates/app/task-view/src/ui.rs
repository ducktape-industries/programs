//! How tasks read on screen: on a desktop the tasks by status beside the opened task (its head, NOW,
//! links and steps); on a phone one page at a time.
use view::design::{Ladder, Nav, Page, Tone};
use view::prelude::*;
use view::{Div, Stateful};

use crate::read::status_word;
use crate::words::task_title;
use crate::{Head, Held, Line, Said, Tasks, Word};

type Shelves = [(Word, Held<Line>)];

fn tone(word: Word) -> Tone {
    match word {
        Word::Active => Tone::Good,
        Word::Waiting => Tone::Warning,
        Word::Todo | Word::Done | Word::Cancelled => Tone::Quiet,
    }
}

fn shelf_title(word: Word) -> &'static str {
    match word {
        Word::Active => "Active",
        Word::Waiting => "Waiting",
        Word::Todo => "To do",
        Word::Done => "Done",
        Word::Cancelled => "Cancelled",
    }
}

fn counted<T>(held: &Held<T>) -> String {
    let count = design::grouped(held.rows.len() as u64);
    match held.more {
        true => format!("{count}+"),
        false => count,
    }
}

fn label(text: String, count: Option<String>, ladder: &Ladder, theme: &Theme) -> Div {
    let head = div()
        .flex()
        .justify_between()
        .px(design::space::BLOCK)
        .py(design::space::SM)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(text);
    match count {
        Some(count) => head.child(count),
        None => head,
    }
}

fn quiet_line(text: &'static str, theme: &Theme) -> Div {
    div()
        .px(design::space::BLOCK)
        .pb(design::space::SM)
        .child(design::quiet(text, theme))
}

fn more_button(
    id: String,
    ladder: &Ladder,
    theme: &Theme,
    pressed: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .p(design::space::BLOCK)
        .child(design::button(id, "Show more", ladder, theme, pressed).small())
}

fn line_row(line: &Line, picked: bool, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let row = design::row(format!("task-{}", line.id), ladder, theme)
        .flex_none()
        .items_start()
        .min_h(ladder.row_tall);
    let row = match picked {
        true => row.bg(theme.accent_soft),
        false => row,
    };
    let words = design::row_words(design::row_title(
        task_title(line.id, &line.title),
        ladder,
        theme,
    ))
    .min_w(px(0.));
    let words = match line.now.is_empty() {
        true => words,
        false => words.child(design::row_caption(line.now.clone(), ladder, theme)),
    };
    row.child(design::lead(
        design::icon("list-checks", ladder.icon_row).text_color(theme.muted),
    ))
    .child(words)
}

fn shelves_pane(
    view: &Tasks,
    shelves: &Shelves,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Stateful<Div> {
    let mut pane = div().id("tasks-list").flex().flex_col().overflow_y_scroll();
    for (word, shelf) in shelves {
        let word = *word;
        pane = pane.child(label(
            shelf_title(word).to_owned(),
            Some(counted(shelf)),
            ladder,
            theme,
        ));
        if shelf.loading {
            pane = pane.child(quiet_line("Reading…", theme));
        } else if shelf.rows.is_empty() {
            pane = pane.child(quiet_line("None.", theme));
        }
        for line in &shelf.rows {
            let id = line.id;
            let is_picked = view.opened == Some(id);
            let pressed =
                cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| view.open(Some(id), cx));
            pane = pane.child(
                design::pressed(line_row(line, is_picked, ladder, theme), ladder)
                    .role(Role::Button)
                    .aria_label(format!("Open task {id}"))
                    .focusable()
                    .on_click(pressed),
            );
        }
        if shelf.more {
            let more =
                cx.listener(move |view: &mut Tasks, _: &ClickEvent, _, cx| view.more_of(word, cx));
            let id = format!("more-{}", status_word(word));
            pane = pane.child(more_button(id, ladder, theme, more));
        }
    }
    let words = match view.finished {
        true => "Hide done and cancelled",
        false => "Show done and cancelled",
    };
    let toggle = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.show_finished(cx));
    pane.child(
        div()
            .p(design::space::BLOCK)
            .child(design::button("finished", words, ladder, theme, toggle).small()),
    )
}

fn stamp(view: &mut Tasks, said: &Said, cx: &mut Context<Tasks>) -> String {
    format!(
        "block {} · {}",
        design::grouped(said.height),
        view.who(Some(said.by), cx)
    )
}

fn held<T: Clone + PartialEq + 'static>(listed: Option<&crate::Listed<T>>) -> Held<T> {
    match listed {
        Some(listed) => listed.held(),
        None => Held {
            rows: Vec::new(),
            more: false,
            loading: true,
            failed: None,
        },
    }
}

fn listing_state<T>(held: &Held<T>, theme: &Theme) -> Option<Div> {
    if let Some(refusal) = &held.failed {
        let words = design::sentence(refusal);
        return Some(
            div()
                .px(design::space::BLOCK)
                .pb(design::space::SM)
                .child(design::quiet(words, theme)),
        );
    }
    match (held.loading, held.rows.is_empty()) {
        (true, _) => Some(quiet_line("Reading…", theme)),
        (false, true) => Some(quiet_line("None.", theme)),
        (false, false) => None,
    }
}

fn task_panel(
    view: &mut Tasks,
    task: &Head,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let owner = view.who(task.owner, cx);
    let requester = view.who(task.requester, cx);
    let opened = stamp(view, &task.opened, cx);
    let links_held = held(view.links.as_ref());
    let steps_held = held(view.steps.as_ref());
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
            format!("owner {owner} · asked by {requester} · opened at {opened}"),
            ladder,
            theme,
        ));
    let mut now = div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child("NOW"),
        );
    now = match task.now.is_empty() {
        true => now.child(design::quiet("Nothing said yet.", theme)),
        false => now.child(div().child(task.now.clone())),
    };
    if let Some(at) = steps_held.rows.iter().find(|step| step.sets_now) {
        now = now.child(design::row_caption(stamp(view, at, cx), ladder, theme));
    }
    let mut links = div().flex().flex_col().child(label(
        "Links".to_owned(),
        Some(counted(&links_held)),
        ladder,
        theme,
    ));
    if let Some(state) = listing_state(&links_held, theme) {
        links = links.child(state);
    }
    for link in &links_held.rows {
        links = links.child(
            div()
                .px(design::space::BLOCK)
                .pb(design::space::SM)
                .child(design::row_caption(link.clone(), ladder, theme)),
        );
    }
    if links_held.more {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_links(cx));
        links = links.child(more_button("more-links".to_owned(), ladder, theme, more));
    }
    let mut steps = div().flex().flex_col().child(label(
        "Steps".to_owned(),
        Some(design::grouped(u64::from(task.steps))),
        ladder,
        theme,
    ));
    if let Some(state) = listing_state(&steps_held, theme) {
        steps = steps.child(state);
    }
    for step in &steps_held.rows {
        let when = stamp(view, step, cx);
        steps = steps.child(
            div()
                .flex()
                .flex_col()
                .px(design::space::BLOCK)
                .pb(design::space::SM)
                .child(div().child(step.what.clone()))
                .child(design::row_caption(when, ladder, theme)),
        );
    }
    if steps_held.more {
        let more = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.more_steps(cx));
        steps = steps.child(more_button("more-steps".to_owned(), ladder, theme, more));
    }
    div()
        .flex()
        .flex_col()
        .child(head)
        .child(now)
        .child(links)
        .child(steps)
}

fn opened_pane(view: &mut Tasks, ladder: &Ladder, theme: &Theme, cx: &mut Context<Tasks>) -> Div {
    let Some(id) = view.opened else {
        return div().p(design::space::BLOCK).child(design::quiet(
            "Pick a task to see its NOW and steps.",
            theme,
        ));
    };
    match &*view.task {
        Loadable::Ready(Some(task)) | Loadable::Reloading(Some(task), _) => {
            let task = task.clone();
            task_panel(view, &task, ladder, theme, cx)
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
        _ => div()
            .p(design::space::BLOCK)
            .child(design::quiet("Reading…", theme)),
    }
}

fn desktop(
    view: &mut Tasks,
    shelves: &Shelves,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Div {
    let left = shelves_pane(view, shelves, ladder, theme, cx)
        .w(design::widths::SIDE)
        .flex_none()
        .border_r_1()
        .border_color(theme.border);
    let right = div()
        .id("tasks-opened")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .overflow_y_scroll()
        .child(opened_pane(view, ladder, theme, cx));
    div().flex().flex_1().min_h(px(0.)).child(left).child(right)
}

fn back(cx: &mut Context<Tasks>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let entity = cx.entity().downgrade();
    move |_, _, cx| {
        let _ = entity.update(cx, |view, cx| view.open(None, cx));
    }
}

fn phone(
    view: &mut Tasks,
    shelves: &Shelves,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Tasks>,
) -> Page {
    match view.opened {
        Some(id) => {
            let title = match view.opened_task() {
                Some(task) => task_title(task.id, &task.title),
                None => format!("T-{id}"),
            };
            design::page("task-page", title, Nav::back(1, back(cx)), ladder, theme).child(
                div()
                    .id("tasks-opened")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .child(opened_pane(view, ladder, theme, cx)),
            )
        }
        None => design::page("tasks-page", "Tasks", Nav::Child, ladder, theme)
            .child(shelves_pane(view, shelves, ladder, theme, cx)),
    }
}

impl Render for Tasks {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let touch = window.touch();
        let ladder = &design::ladder(touch);
        self.settle(cx);
        let shelves: Vec<(Word, Held<Line>)> = (self.shelves.iter())
            .map(|(word, shelf)| (*word, shelf.held()))
            .collect();
        let refused = shelves.iter().find_map(|(_, shelf)| shelf.failed.clone());
        let reading = shelves.iter().all(|(_, shelf)| shelf.loading);
        let no_rows = (shelves.iter()).all(|(_, shelf)| shelf.rows.is_empty() && !shelf.more);
        let nothing_to_show = no_rows && self.opened.is_none() && !self.finished;
        let listing = || design::page("tasks-page", "Tasks", Nav::Child, ladder, &theme);
        let page = match (refused, reading) {
            (Some(refusal), _) => {
                let retry = cx.listener(|view: &mut Tasks, _: &ClickEvent, _, cx| view.reread(cx));
                listing().child(design::refused(
                    "tasks",
                    design::sentence(&refusal),
                    ladder,
                    &theme,
                    retry,
                ))
            }
            (None, true) => listing().child(
                div()
                    .p(design::space::BLOCK)
                    .child(design::quiet("Reading…", &theme)),
            ),
            (None, false) if nothing_to_show => listing().child(design::empty_state(
                "tasks-empty",
                "list-checks",
                "No open tasks",
                "A task shows here once someone opens one.",
                ladder,
                &theme,
            )),
            (None, false) if touch => phone(self, &shelves, ladder, &theme, cx),
            (None, false) => listing().child(desktop(self, &shelves, ladder, &theme, cx)),
        };
        let deeper = touch && self.opened.is_some();
        div()
            .id("tasks")
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(deeper, |root| {
                root.on_back(
                    cx.listener(|view: &mut Tasks, _: &BackEvent, _, cx| view.open(None, cx)),
                )
            })
            .child(page)
    }
}
