//! How tasks read on screen: the list, a section per status under the time axis, each head its
//! status and count and each row its item over its river, and beside it (or in its place on a
//! narrow body) the opened task, which `detail` draws.
use view::design::{Ladder, Nav, Page, Tone};
use view::prelude::*;
use view::{Div, Paged, Stateful, relative};

use crate::list::{Began, Line, List};
use crate::panes::Panes;
use crate::read::status_word;
use crate::river::{Axis, Bar, Period};
use crate::sections::ORDER;
use crate::words::task_title;
use crate::{Row, Tasks, Word, detail, making, waits, whom};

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

pub(crate) fn listing_state<T, V>(
    pages: &Paged<T, V>,
    named: &str,
    theme: &Theme,
) -> Option<AnyElement> {
    if let Some(refusal) = pages.failed() {
        return Some(
            div()
                .px(design::space::BLOCK)
                .py(design::space::SM)
                .child(design::quiet(design::sentence(refusal), theme))
                .into_any_element(),
        );
    }
    match (pages.is_loading(), pages.rows().is_empty()) {
        (true, _) => {
            let reading = reading_line(format!("tasks-reading-{named}"), theme);
            Some(reading.into_any_element())
        }
        (false, true) => Some(quiet_line("None.", theme).into_any_element()),
        (false, false) => None,
    }
}

pub(crate) fn count(read: usize, goes_on: bool) -> String {
    match goes_on {
        true => format!("{read}+"),
        false => read.to_string(),
    }
}

pub(crate) fn counted<T, V>(pages: &Paged<T, V>) -> String {
    count(pages.rows().len(), pages.goes_on())
}

pub(crate) fn when(time: u64, axis: &Axis) -> String {
    match axis.within_a_day() {
        true => design::clock(time),
        false => design::day(time),
    }
}

fn river_track(row: &Row, bar: Option<Bar>, theme: &Theme) -> Div {
    let track = div().relative().w_full().h(design::space::SM);
    let Some(bar) = bar else {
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
    view: &List,
    axis: &Axis,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<List>,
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
    let (panes, timed) = (view.around.panes, *axis);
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

fn item(line: &Line, ladder: &Ladder, theme: &Theme, cx: &mut Context<List>) -> Div {
    let shown = &line.shown;
    let row = &shown.row;
    let state = waits::state(row, shown.place.clone(), theme);
    let title = design::row_title(task_title(row.id, &row.title), ladder, theme);
    let title = design::goes_on(title_key(row.id), title);
    let first = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_w(px(0.))
        .child(title.flex_1())
        .child(line.age.clone());
    let second = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .min_w(px(0.))
        .child(state)
        .child(shown.people.line(row, shown.spread, ladder, theme, cx));
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .min_w(px(0.))
        .child(first)
        .child(second)
}

fn task_row(
    id: String,
    (line, bar, turn): &Drawn,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<List>,
) -> Stateful<Div> {
    let (task, picked) = (line.shown.row.id, line.shown.picked);
    let pressed = cx.listener(move |view: &mut List, click: &ClickEvent, window, cx| {
        let in_a_new_window = window.secondary_held(click.modifiers());
        view.pick(task, in_a_new_window, cx)
    });
    let item = item(line, ladder, theme, cx);
    let element = design::row(id, ladder, theme)
        .min_h(ladder.row_tall)
        .flex_none()
        .py(design::space::MD)
        .flex_col()
        .items_stretch()
        .gap(design::space::SM)
        .when(picked, |element| element.bg(theme.accent_soft))
        .child(item)
        .child(river_track(&line.shown.row, *bar, theme));
    design::pressed(element, ladder)
        .role(Role::ListBoxOption)
        .aria_label(format!("Open task {task}"))
        .aria_selected(picked)
        .focusable()
        .on_click(pressed)
        .motion(design::appears_in_turn(*turn, design::reorders()))
}

fn section_head(
    view: &List,
    word: Word,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<List>,
) -> Stateful<Div> {
    let named = status_word(word);
    let folded = view.folded.has(word);
    let count = view.count_of(word).map(|count| count.to_string());
    let pressed = cx.listener(move |view: &mut List, _: &ClickEvent, _, cx| view.fold(word, cx));
    fold_head(named, named, folded, count, ladder, theme, pressed)
}

pub(crate) fn title_key(task: u32) -> String {
    format!("task-{task}-title")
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
    let action = match folded {
        true => "Show",
        false => "Hide",
    };
    let end = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .children(count)
        .child(design::fold_mark(!folded, ladder.icon_row));
    let head = design::section_head(format!("section-{id}"), named, ladder, theme)
        .when(ladder.touch, |head| head.min_h(ladder.hit))
        .motion(design::slides())
        .flex_none()
        .border_b_1()
        .border_color(theme.border)
        .child(end);
    design::pressed_row(head, ladder)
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

/// All a row is drawn from: what it says, its bar on the axis and its turn among rows that came.
type Drawn = (Line, Option<Bar>, Option<usize>);

fn list(view: &List, ladder: &Ladder, theme: &Theme, cx: &mut Context<List>) -> Stateful<Div> {
    let (ladder, theme) = (*ladder, *theme);
    let axis = view.axis();
    let spans = (axis, view.period, view.around.panes);
    let head = cx.memo("tasks-axis", spans, move |view, _, cx| {
        div()
            .id("tasks-axis")
            .motion(design::slides())
            .flex_none()
            .p(design::space::BLOCK)
            .border_b_1()
            .border_color(theme.border)
            .child(axis_head(view, &axis, &ladder, &theme, cx))
    });
    let yours = waits::yours(view, &ladder, &theme, cx);
    let mut grid = (div().id("tasks-list").flex().flex_col().flex_1())
        .min_h(px(0.))
        .overflow_y_scroll()
        .children(yours)
        .child(head);
    for word in ORDER {
        let named = status_word(word);
        let counted = (view.folded.has(word), view.count_of(word));
        grid = grid.child(
            cx.memo(format!("section-{named}"), counted, move |view, _, cx| {
                section_head(view, word, &ladder, &theme, cx)
            }),
        );
        let Some(listing) = view.section(word) else {
            continue;
        };
        if let Some(state) = listing_state(&listing.pages, named, &theme) {
            grid = grid.child(state);
        }
        let mut options = (div()
            .id(format!("tasks-{named}"))
            .flex()
            .flex_col()
            .flex_none())
        .role(Role::ListBox)
        .aria_label(named);
        let listed = listing.lines.iter().map(|line| line.shown.row.id);
        let came = listing.came.turns(listed, cx);
        for line in &listing.lines {
            let row = &line.shown.row;
            let bar = axis.bar(row.opened, row.finished);
            let drawn: Drawn = (line.clone(), bar, came.get(&row.id).copied());
            let id = format!("task-{}", row.id);
            options = options.child(cx.memo(id.clone(), drawn.clone(), move |_, _, cx| {
                task_row(id, &drawn, &ladder, &theme, cx)
            }));
        }
        grid = grid.child(options);
        if listing.pages.goes_on() {
            let more =
                cx.listener(move |view: &mut List, _: &ClickEvent, _, cx| view.more_in(word, cx));
            grid = grid.child(more_button(more_id(word), &ladder, &theme, more).flex_none());
        }
    }
    grid
}

const NO_TASKS_YET: &str =
    "Press New task to write down something to be done, by you, someone else or an agent.";

fn new_task(ladder: &Ladder, theme: &Theme, cx: &mut Context<List>) -> impl IntoElement {
    let pressed = cx.listener(|_: &mut List, _: &ClickEvent, _, cx| cx.emit(Began));
    design::button("tasks-new", making::NEW, ladder, theme, pressed).small()
}

fn listing(view: &List, ladder: &Ladder, theme: &Theme, cx: &mut Context<List>) -> Page {
    let page = design::page("tasks-page", "Tasks", Nav::Child, ladder, theme);
    let makes = view.around.account.is_some();
    let page = match makes {
        true => page.trailing(new_task(ladder, theme, cx)),
        false => page,
    };
    match (view.counts.failed(), view.is_listing()) {
        (Some(refusal), _) => {
            let retry = cx.listener(|view: &mut List, _: &ClickEvent, _, cx| view.read_anew(cx));
            page.child(design::refused(
                "tasks",
                design::sentence(refusal),
                ladder,
                theme,
                retry,
            ))
        }
        (None, false) => page.child(design::empty_scene(
            "tasks-empty",
            scene_view::in_a_hammock(),
            "No tasks",
            match makes {
                true => NO_TASKS_YET,
                false => "A task shows here once someone opens one.",
            },
            ladder,
            theme,
        )),
        (None, true) => page.child(list(view, ladder, theme, cx)),
    }
}

impl Render for List {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = design::ladder(window.touch());
        listing(self, &ladder, &theme, cx)
    }
}

impl Render for Tasks {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &design::ladder(window.touch());
        let panes = Panes::of(self);
        let beside = cx.measure(move |size| panes.beside(size.width));
        let list_beside = beside && panes.has_a_task();
        let list_drawn = beside || !panes.has_a_task();
        let list_pane = list_drawn.then(|| {
            let pane = div().h_full().flex().flex_col();
            let pane = match list_beside {
                true => panes.list.pane(pane),
                false => pane.flex_1().min_w(px(0.)),
            };
            pane.child(self.list().clone())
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
        let page = match (self.drafted(), self.opened) {
            (Some(making), _) => Some(making::page(self, making, beside, ladder, &theme, cx)),
            (None, Some(id)) => Some(detail::task_page(self, id, beside, ladder, &theme, cx)),
            (None, None) => None,
        };
        let task_pane = page.map(|page| {
            let pane = div().h_full().flex().flex_col().child(page);
            match list_beside {
                true => panes.list.rest(pane),
                false => pane.flex_1().min_w(px(0.)),
            }
        });
        let drafting = self.drafted().is_some();
        let pushed = !beside && (drafting || (self.opened.is_some() && self.visits.pops(1)));
        let whom = whom::list(self, ladder, &theme, cx);
        div()
            .id("tasks")
            .size_full()
            .flex()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(pushed, |root| {
                root.on_back(cx.listener(move |view: &mut Tasks, _: &BackEvent, _, cx| {
                    match drafting {
                        true => view.leave_the_new_one(cx),
                        false => view.back(cx),
                    }
                }))
            })
            .children(list_pane)
            .children(list_edge)
            .children(task_pane)
            .children(whom)
    }
}
