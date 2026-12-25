//! How tasks read on screen: the list, a section per status under the time axis, each head its
//! status and count and each row its item over its river, and beside it (or in its place on a
//! narrow body) the opened task, which `detail` draws.
use std::collections::HashMap;
use std::rc::Rc;

use view::design::{Items, Kept, Ladder, Nav, Page, Press, Tone};
use view::prelude::*;
use view::{Div, Memo, Paged, Stateful, relative};

use crate::age::Age;
use crate::laid::{Key, Line};
use crate::list::{Began, List, Shown};
use crate::panes::Panes;
use crate::river::{Axis, Bar, Period};
use crate::sections::Section;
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
    design::spinner_after(quiet_line(READING, theme).id(id), theme)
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
                .when(!ladder.narrow, Styled::whitespace_nowrap)
        }));
    div()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .child(div().flex().justify_end().child(periods))
        .child(ticks)
}

fn item(drawn: &Drawn, ladder: &Ladder, theme: &Theme, cx: &mut Context<List>) -> Div {
    let shown = &drawn.shown;
    let row = &shown.row;
    let state = waits::state(row, shown.place.clone(), ladder, theme);
    let title = design::row_title(task_title(row.id, &row.title), ladder, theme);
    let title = design::goes_on(title_key(row.id), title);
    let line_of = || design::wraps(div().flex().gap(design::space::SM), ladder).min_w(px(0.));
    let first = line_of()
        .items_center()
        .child(design::beside(title))
        .child(drawn.age.clone());
    let second = line_of()
        .items_center()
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

fn heard(shown: &Shown) -> String {
    let row = &shown.row;
    let (word, _) = waits::stands(row.status, row.wait.as_ref());
    let on = shown.place.as_deref().unwrap_or_default();
    let people = shown.people.said();
    design::heard([
        task_title(row.id, &row.title),
        format!("{word} {on}"),
        match people.is_empty() {
            true => String::new(),
            false => format!("With {people}"),
        },
        row.now.clone(),
        format!("Opened {}", design::day(row.opened)),
        format!("Updated {}", moment(row.updated)),
    ])
}

pub(crate) fn moment(time: u64) -> String {
    format!("{}, {}", design::day(time), design::clock(time))
}

fn task_row(drawn: &Drawn, look: &Look, cx: &mut Context<List>) -> Stateful<Div> {
    let (ladder, theme) = (&look.ladder, &look.theme);
    let (row, picked) = (&drawn.shown.row, drawn.shown.picked);
    let lit = drawn.is_lit & !picked;
    let item = item(drawn, ladder, theme, cx);
    let element = design::row(format!("task-{}", row.id), ladder, theme)
        .min_h(ladder.row_tall)
        .flex_none()
        .py(design::space::MD)
        .flex_col()
        .items_stretch()
        .gap(design::space::SM)
        .when(picked, |element| element.bg(theme.accent_soft))
        .when(lit, |element| element.bg(theme.hover))
        .child(item)
        .child(river_track(row, drawn.bar, theme));
    drawn
        .option(design::pressed(element, ladder), look)
        .aria_label(heard(&drawn.shown))
}

pub(crate) fn title_key(task: u32) -> String {
    format!("task-{task}-title")
}

fn fold_head(
    section: Section,
    folded: bool,
    count: Option<String>,
    ladder: &Ladder,
    theme: &Theme,
    pressed: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (id, named) = (section.named(), section.title());
    let said = match &count {
        Some(count) => format!("{named}, {count}"),
        None => named.to_owned(),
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
    let press = design::pressed_row(head, ladder)
        .role(Role::Button)
        .aria_label(said)
        .aria_expanded(!folded)
        .focusable()
        .on_click(pressed);
    heading(format!("section-{id}-head"), 2)
        .flex_none()
        .child(press)
}

pub(crate) fn heading(id: impl Into<ElementId>, level: usize) -> Stateful<Div> {
    div().id(id).role(Role::Heading).aria_level(level)
}

pub(crate) const LIST: &str = "tasks-list";

/// What every line of the list is drawn with.
#[derive(Clone)]
pub(crate) struct Look {
    items: Items,
    axis: Axis,
    came: Rc<HashMap<Key, usize>>,
    pub(crate) ladder: Ladder,
    pub(crate) theme: Theme,
}

/// All a task's row is drawn from: a row that would be drawn the same is kept.
#[derive(Clone, PartialEq)]
pub(crate) struct Drawn {
    pub(crate) shown: Shown,
    pub(crate) age: Entity<Age>,
    pub(crate) is_lit: bool,
    bar: Option<Bar>,
    turn: Option<usize>,
    place: usize,
    kept: Kept,
}

impl Drawn {
    pub(crate) fn option(&self, row: Stateful<Div>, look: &Look) -> Stateful<Div> {
        (look.items)
            .item(self.place, row, Role::ListBoxOption)
            .aria_selected(self.shown.picked)
            .motion(design::appears_in_turn(self.turn, design::reorders()))
    }
}

fn list(view: &List, ladder: &Ladder, theme: &Theme, cx: &mut Context<List>) -> Stateful<Div> {
    let moved = cx.processor(|view: &mut List, place: usize, _, cx| view.walk_to(place, cx));
    let pressed = cx.listener(|view: &mut List, press: &Press, window, cx| {
        view.press(press, window, cx);
    });
    let walked = design::composite(LIST, Role::ListBox, "Tasks")
        .active(view.laid.stands_at(), view.laid.count())
        .on_move(moved)
        .on_press(pressed);
    let look = Look {
        items: walked.items().goes_on(view.laid.goes_on()),
        axis: view.axis(),
        came: Rc::new(view.came(cx)),
        ladder: *ladder,
        theme: *theme,
    };
    let paint = cx.processor(move |view: &mut List, at: usize, _, cx| line(view, at, &look, cx));
    let paint = move |at: usize, window: &mut Window, app: &mut App| paint(at, window, app);
    let lines = view::list("tasks-lines", view.laid.drawn.clone(), paint)
        .flex_1()
        .min_h(px(0.));
    walked
        .build()
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .child(lines)
}

fn line(view: &List, at: usize, look: &Look, cx: &mut Context<List>) -> AnyElement {
    let Some(line) = view.laid.line(at) else {
        return div().into_any_element();
    };
    let drawn = match line {
        Line::Head(section) => Some(head(view, *section, look, cx).into_any_element()),
        Line::Axis => Some(axis_line(view, look, cx).into_any_element()),
        Line::State(section) => {
            let listing = view.listing(*section);
            listing.and_then(|held| listing_state(&held.pages, section.named(), &look.theme))
        }
        Line::Task {
            section,
            place,
            row,
            age,
        } => {
            let bar = match section {
                Section::Yours => None,
                Section::Of(_) => look.axis.bar(row.opened, row.finished),
            };
            let drawn = Drawn {
                shown: view.shown(*section, row),
                age: age.clone(),
                is_lit: view.laid.is_lit(*place),
                bar,
                turn: look.came.get(&line.key()).copied(),
                place: *place,
                kept: look.items.kept(*place),
            };
            Some(task(*section, drawn, look, cx).into_any_element())
        }
        Line::More(section) => Some(more(*section, look, cx).into_any_element()),
    };
    div()
        .id(line.key().id())
        .flex()
        .flex_col()
        .children(drawn)
        .into_any_element()
}

fn task(section: Section, drawn: Drawn, look: &Look, cx: &mut Context<List>) -> Memo {
    let (look, task) = (look.clone(), drawn.shown.row.id);
    match section {
        Section::Yours => cx.memo(format!("yours-{task}"), drawn.clone(), move |_, _, _| {
            waits::yours_row(&drawn, &look)
        }),
        Section::Of(_) => cx.memo(format!("task-{task}"), drawn.clone(), move |_, _, cx| {
            task_row(&drawn, &look, cx)
        }),
    }
}

fn head(view: &List, section: Section, look: &Look, cx: &mut Context<List>) -> Memo {
    let (ladder, theme) = (look.ladder, look.theme);
    let folded = view.is_folded(section);
    let count = view.counted(section);
    let shown = (folded, count.clone());
    let id = format!("section-{}", section.named());
    cx.memo(id, shown, move |_, _, cx| {
        let pressed =
            cx.listener(move |view: &mut List, _: &ClickEvent, _, cx| view.fold(section, cx));
        fold_head(section, folded, count, &ladder, &theme, pressed)
    })
}

fn axis_line(view: &List, look: &Look, cx: &mut Context<List>) -> Memo {
    let (axis, ladder, theme) = (look.axis, look.ladder, look.theme);
    let spans = (axis, view.period, view.around.panes);
    cx.memo("tasks-axis", spans, move |view, _, cx| {
        div()
            .id("tasks-axis")
            .motion(design::slides())
            .flex_none()
            .p(design::space::BLOCK)
            .border_b_1()
            .border_color(theme.border)
            .child(axis_head(view, &axis, &ladder, &theme, cx))
    })
}

fn more(section: Section, look: &Look, cx: &mut Context<List>) -> Stateful<Div> {
    let pressed =
        cx.listener(move |view: &mut List, _: &ClickEvent, _, cx| view.more_in(section, cx));
    more_button(section.more_id(), &look.ladder, &look.theme, pressed).flex_none()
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
        (None, false) => {
            let nothing = design::empty_scene(
                "tasks-empty",
                scene_view::in_a_hammock(),
                "No tasks",
                match makes {
                    true => NO_TASKS_YET,
                    false => "A task shows here once someone opens one.",
                },
                ladder,
                theme,
            );
            page.child(match ladder.narrow {
                true => div()
                    .id("tasks-nothing")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(nothing),
                false => nothing,
            })
        }
        (None, true) => page.child(list(view, ladder, theme, cx)),
    }
}

impl Render for List {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = window.ladder();
        listing(self, &ladder, &theme, cx)
    }
}

impl Render for Tasks {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.global::<Theme>();
        let ladder = &window.ladder();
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
        let (told_at, told) = self.tells();
        div()
            .id("tasks")
            .relative()
            .size_full()
            .flex()
            .bg(theme.background)
            .text_color(theme.foreground)
            .when(pushed, |root| {
                root.on_back(
                    cx.listener(move |view: &mut Tasks, _: &BackEvent, window, cx| {
                        match drafting {
                            true => view.leave_the_new_one(cx),
                            false => view.back(cx),
                        }
                        view.gives_the_list_the_keys(window, cx);
                    }),
                )
            })
            .children(list_pane)
            .children(list_edge)
            .children(task_pane)
            .children(whom)
            .child(self.told.tells(told_at, told, cx))
    }
}
