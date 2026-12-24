//! The reader's own two lists, a tab each: every request that waits for them, alike ones as one
//! row to tick together, and the answers they gave, read a page at a time as they are scrolled.
//! `Lists` holds both reads for one reader; the rest draws them.
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use approvals_contract::{Answered, headline};
use view::accounts::Names;
use view::design::{Ladder, Nav, Page, space};
use view::methods::ChainHeads;
use view::prelude::*;
use view::{Div, FontWeight, Paged, Stateful};

use crate::alike::{self, Group};
use crate::describe::Asks;
use crate::read::{Given, Held, Source, Waiting};
use crate::{Requests, Screen, Tab, ui, words};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    Day(String),
    Answer(Group),
    More,
}

pub(crate) struct Waited;

impl EventEmitter<Waited> for Lists {}

pub(crate) struct Lists {
    pub(crate) reader: u64,
    held: Rc<RefCell<Held>>,
    waiting: Reread<Waiting>,
    answers: Paged<Given, Lists>,
    groups: Vec<Group>,
    lines: Vec<Line>,
    drawn: ListState,
    names: Names,
    now: Option<u64>,
    _heads: Task<()>,
}

impl Lists {
    pub(crate) fn read(
        reader: u64,
        names: Names,
        held: Rc<RefCell<Held>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let asks = held.clone();
        let answers = Paged::new(
            move |reading, after| Source::new(reading, asks.clone()).history(reader, after),
            |lists: &mut Lists| Some(&mut lists.answers),
            cx,
        );
        let heads = cx.follow::<ChainHeads>((), |lists: &mut Lists, head, cx| match head {
            Ok(head) => lists.ticks(head.time, cx),
            Err(refused) => {
                let refused = format!("{}: the chain's heads refused: {refused}", Requests::NAME);
                cx.host().log(refused);
            }
        });
        let mut lists = Lists {
            reader,
            held,
            waiting: Reread::default(),
            answers: answers.on_moved(|lists: &mut Lists, _| lists.sort()),
            groups: Vec::new(),
            lines: Vec::new(),
            drawn: ListState::new(0, ListAlignment::Top, px(0.)),
            names,
            now: None,
            _heads: heads,
        };
        lists.read_waiting(cx);
        lists
    }

    pub(crate) fn reread(&mut self, cx: &mut Context<Self>) {
        self.read_waiting(cx);
        self.answers.reread(cx);
    }

    fn read_waiting(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |lists| &mut lists.waiting,
            |lists, reading| Source::new(reading, lists.held.clone()).waiting(lists.reader),
            Self::read_waiting,
            |_, cx| cx.emit(Waited),
        );
    }

    pub(crate) fn waits(&self) -> Option<&Waiting> {
        self.waiting.ready()
    }

    pub(crate) fn numbers(&self) -> BTreeSet<u64> {
        let asked = self.waits().into_iter().flat_map(|waiting| &waiting.asked);
        asked.map(|asked| asked.n).collect()
    }

    pub(crate) fn given(&self) -> &[Given] {
        self.answers.rows()
    }

    pub(crate) fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub(crate) fn call_by(&mut self, names: &Names, cx: &mut Context<Self>) {
        if self.names != *names {
            self.names = names.clone();
            self.sort();
            cx.notify();
        }
    }

    fn ticks(&mut self, time: u64, cx: &mut Context<Self>) {
        let drawn = self.now;
        let reads_otherwise = drawn.is_none_or(|drawn| {
            let aged = |at: u64| design::ago(drawn, at) != design::ago(time, at);
            let mut asked = self.waits().into_iter().flat_map(|waiting| &waiting.asked);
            asked.any(|asked| asked.at.is_some_and(aged)) || design::day(drawn) != design::day(time)
        });
        if reads_otherwise {
            self.now = Some(time);
            self.sort();
            cx.notify();
        }
    }

    fn sort(&mut self) {
        let given = self.answers.rows();
        let day = |given: &Given| given.at.map(|at| day_of(at, self.now));
        self.groups = alike::answers(&self.names, given, day);
        let mut lines = Vec::new();
        let mut shown = None;
        for group in &self.groups {
            let of = day(&given[group.first()]);
            if of != shown {
                lines.extend(of.clone().map(Line::Day));
                shown = of;
            }
            lines.push(Line::Answer(group.clone()));
        }
        lines.extend(self.answers.goes_on().then_some(Line::More));
        let same = self.lines.iter().zip(&lines);
        let kept = same.take_while(|(held, line)| held == line).count();
        self.drawn
            .splice(kept..self.lines.len(), lines.len() - kept);
        self.lines = lines;
    }
}

fn day_of(at: u64, now: Option<u64>) -> String {
    let day = design::day(at);
    let today = now.is_some_and(|now| design::day(now) == day);
    match today {
        true => words::TODAY.to_owned(),
        false => day,
    }
}

pub(crate) fn page(
    view: &Requests,
    docked: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Page {
    let title = Requests::NAME;
    let page = design::page("approvals-page", title, Nav::Child, ladder, theme);
    let Some(lists) = view.listed() else {
        return page.child(unsigned(view, ladder, theme));
    };
    let list = match view.tab {
        Tab::Waiting => waiting_list(view, &lists, ladder, theme, cx),
        Tab::History => history_list(&lists, ladder, theme, cx),
    };
    let gathered = !docked && view.answering.gathers();
    page.child(tabs(view, &lists, ladder, theme, cx))
        .child(list)
        .when(gathered, |page| {
            page.child(gathered_bar(view, ladder, theme, cx))
        })
}

fn gathered_bar(
    view: &Requests,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Stateful<Div> {
    let said = match view.answering.batch() {
        Some(batch) => batch.title(),
        None => words::selected(view.answering.ticked()),
    };
    let review = cx.listener(|view: &mut Requests, _: &ClickEvent, _, cx| {
        view.go(Screen::Gathered, cx);
    });
    let review = design::button("approval-review", words::REVIEW, ladder, theme, review)
        .kind(design::Kind::Primary);
    let clear = view.answering.batch().is_none().then(|| {
        let clear = cx.listener(|view: &mut Requests, _: &ClickEvent, _, cx| view.clear(cx));
        design::button("approval-clear", words::CLEAR, ladder, theme, clear)
            .kind(design::Kind::Quiet)
    });
    div()
        .id("approval-gathered-bar")
        .flex_none()
        .flex()
        .items_center()
        .gap(space::SM)
        .px(space::BLOCK)
        .py(space::MD)
        .border_t_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .font_weight(FontWeight::MEDIUM)
                .child(said),
        )
        .children(clear)
        .child(review)
}

fn unsigned(view: &Requests, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let lists_are_to_come = view.chain.is_none() || view.reader.is_some();
    if lists_are_to_come {
        return reading(theme);
    }
    design::empty_state(
        "approvals-unsigned",
        "circle-check",
        words::NO_READER,
        words::NO_READER_HINT,
        ladder,
        theme,
    )
    .into_any_element()
}

fn reading(theme: &Theme) -> AnyElement {
    div()
        .p(space::BLOCK)
        .child(design::waiting(
            "approvals-list-reading",
            words::READING,
            theme,
        ))
        .into_any_element()
}

fn tabs(
    view: &Requests,
    lists: &Lists,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Stateful<Div> {
    let shown = view.tab;
    let at = Tab::ALL.iter().position(|it| *it == shown).unwrap_or(0);
    let moved = cx.processor(|view: &mut Requests, index: usize, _, cx| {
        if let Some(tab) = Tab::ALL.get(index) {
            view.pick_tab(*tab, cx);
        }
    });
    let bar = design::composite("approval-tabs", Role::TabList, words::TABS)
        .orientation(design::Orientation::Horizontal)
        .wrap()
        .active(at, Tab::ALL.len())
        .on_move(moved);
    let items = bar.items();
    let mut bar = design::strip(bar.build(), ladder, theme);
    let waits = lists.waits().map(|waiting| waiting.asked.len());
    for (index, tab) in Tab::ALL.into_iter().enumerate() {
        let selected = tab == shown;
        let pick = items.click(index);
        let count = match tab {
            Tab::Waiting => waits.filter(|count| *count > 0),
            Tab::History => None,
        };
        let count = count.map(|count| {
            div()
                .id("approval-waiting-count")
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(design::grouped(count as u64))
        });
        let drawn = design::tab(tab.id(), tab.label(), selected, ladder, theme, pick)
            .gap(space::XS)
            .children(count);
        bar = bar.child(design::item(drawn, Role::Tab, selected));
    }
    bar
}

fn refused(
    name: &'static str,
    refusal: &Error,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    let retry = cx.listener(|view: &mut Requests, _: &ClickEvent, _, cx| view.read_again(cx));
    let why = design::sentence(refusal);
    design::refused(name, why, ladder, theme, retry).into_any_element()
}

fn none(
    name: &'static str,
    (title, hint): (&'static str, &'static str),
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let id = format!("{name}-empty");
    design::empty_state(id, "circle-check", title, hint, ladder, theme).into_any_element()
}

fn waiting_list(
    view: &Requests,
    lists: &Lists,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    let name = "approval-waiting";
    let refusal = lists.waiting.failed().or(lists.waiting.refused());
    if let Some(refusal) = refusal {
        return refused(name, refusal, ladder, theme, cx);
    }
    let Some(waiting) = lists.waits() else {
        return reading(theme);
    };
    if waiting.asked.is_empty() {
        let words = (words::NONE_WAITING, words::NONE_WAITING_HINT);
        return none(name, words, ladder, theme);
    }
    let rows = waiting
        .groups
        .iter()
        .map(|group| waiting_row(view, waiting, lists.now, group, ladder, theme, cx));
    ui::body(name).children(rows).into_any_element()
}

fn waiting_row(
    view: &Requests,
    waiting: &Waiting,
    now: Option<u64>,
    group: &Group,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Stateful<Div> {
    let names = view.names();
    let first = &waiting.asked[group.first()];
    let numbers: Vec<u64> = (group.members.iter())
        .map(|at| waiting.asked[*at].n)
        .collect();
    let alone = group.is_alone();
    let title = acts(names, &first.asks, group.varies);
    let tick = (waiting.asked.len() > 1).then(|| {
        let on = numbers.iter().all(|n| view.answering.is_ticked(*n));
        let label = words::tick(numbers.len(), &title);
        let every = numbers.clone();
        let toggle =
            cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| view.tick(&every, cx));
        let id = format!("approval-tick-{}", first.n);
        let enabled = !view.answering.is_sending();
        design::tick_box(id, label, on, enabled, ladder, theme, toggle)
    });
    let age = now.zip(first.at).map(|(now, at)| {
        div()
            .flex_none()
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child(design::ago(now, at))
    });
    let why = div()
        .flex()
        .items_start()
        .gap(space::SM)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .line_clamp(2)
                .child(headline(&group.why).to_owned()),
        )
        .children(age);
    let stopped = numbers.iter().find_map(|n| {
        let stop = view.answering.stop_of(*n)?;
        let id = format!("approval-waiting-refused-{n}");
        Some(ui::refusal(
            id,
            words::stopped(names, stop, &first.asks),
            ladder,
            theme,
        ))
    });
    let (id, spoken) = match alone {
        true => (
            format!("approval-waiting-{}", first.n),
            words::open_request(first.n),
        ),
        false => (
            format!("approval-alike-{}", first.n),
            words::open_alike(numbers.len(), &title),
        ),
    };
    let n = first.n;
    let open = view.screen.request();
    let opened = open.is_some_and(|open| numbers.contains(&open));
    let press = cx.listener(
        move |view: &mut Requests, _: &ClickEvent, _, cx| match alone {
            true => view.go(Screen::Picked(n), cx),
            false => view.gather(&numbers, cx),
        },
    );
    let wearer = view.accounts.faces().of(first.asker);
    let from = first.from.as_deref();
    let from = from.and_then(|link| view.origins.label(link));
    let words = div()
        .id(id)
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::XS)
        .py(space::MD)
        .child(why)
        .children(does(names, waiting, group, ladder, theme))
        .children(stopped)
        .child(ui::by_in_a_row(wearer, from, ladder, theme));
    let words = design::pressed(words, ladder)
        .role(Role::Button)
        .aria_label(spoken)
        .focusable()
        .on_click(press);
    div()
        .id(format!("approval-row-{n}"))
        .when(ladder.touch, Stateful::detent)
        .flex()
        .items_start()
        .gap(space::SM)
        .px(space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .when(opened, |row| row.bg(theme.accent_soft))
        .children(tick.map(|tick| tick.when(!ladder.touch, |tick| tick.mt(space::SM))))
        .child(words)
}

fn acts(names: &Names, asks: &Asks, but: Option<usize>) -> String {
    match asks {
        Asks::One(said) => words::said_line(names, said, but),
        Asks::Several { ops, .. } => words::operations(ops.len()),
    }
}

fn does(
    names: &Names,
    waiting: &Waiting,
    group: &Group,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<Div> {
    let line = |badge: Option<Stateful<Div>>, said: String| {
        div()
            .flex()
            .items_center()
            .gap(space::XS)
            .text_type(ladder.secondary)
            .children(badge)
            .child(div().flex_1().min_w_0().truncate().child(said))
    };
    let first = &waiting.asked[group.first()];
    match (&*first.asks, group.varies) {
        (Asks::One(said), None) => {
            let vote = ui::vote_badge(said, ladder, theme);
            vec![line(vote, words::said_line(names, said, None))]
        }
        (Asks::One(said), Some(varies)) => {
            let count = words::alike(group.members.len());
            let badge = ui::tag("approval-alike-count", count, ladder, theme);
            let each = group
                .members
                .iter()
                .map(|at| value(names, &waiting.asked[*at].asks, varies));
            let values = div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .line_clamp(2)
                .child(each.collect::<Vec<_>>().join(", "));
            vec![
                line(Some(badge), words::said_line(names, said, Some(varies))),
                values,
            ]
        }
        (Asks::Several { ops, groups }, _) => {
            let count = words::operations(ops.len());
            let mut badge = Some(ui::tag("approval-operations", count, ladder, theme));
            let lines = groups.iter().take(OPS_IN_A_ROW).map(|group| {
                let said = words::said_line(names, &ops[group.first()], group.varies);
                let said = match group.is_alone() {
                    true => said,
                    false => format!("{}: {said}", words::alike(group.members.len())),
                };
                line(badge.take(), said)
            });
            lines.collect()
        }
    }
}

const OPS_IN_A_ROW: usize = 2;

fn value(names: &Names, asks: &Asks, varies: usize) -> String {
    match asks {
        Asks::One(said) => ui::value(names, said, varies),
        Asks::Several { .. } => String::new(),
    }
}

fn history_list(
    lists: &Lists,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> AnyElement {
    let name = "approval-history";
    if let Some(refusal) = lists.answers.failed() {
        return refused(name, refusal, ladder, theme, cx);
    }
    if lists.answers.is_loading() {
        return reading(theme);
    }
    if lists.answers.count() == 0 {
        let words = (words::NONE_ANSWERED, words::NONE_ANSWERED_HINT);
        return none(name, words, ladder, theme);
    }
    let (ladder, theme) = (*ladder, *theme);
    let paint = cx.processor(move |view: &mut Requests, at: usize, _, cx| {
        let Some(lists) = view.lists.as_ref().map(Entity::get) else {
            return div().into_any_element();
        };
        match lists.lines.get(at) {
            Some(Line::Day(day)) => div()
                .id(format!("approval-day-{day}"))
                .px(space::BLOCK)
                .pt(space::MD)
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(day.clone())
                .into_any_element(),
            Some(Line::Answer(group)) => {
                answered_row(view, lists.given(), group, &ladder, &theme, cx).into_any_element()
            }
            Some(Line::More) => {
                let held = lists.answers.rows().len();
                lists.answers.show(held..held + 1);
                more_row(&ladder, &theme).into_any_element()
            }
            None => div().into_any_element(),
        }
    });
    let paint = move |at: usize, window: &mut Window, app: &mut App| paint(at, window, app);
    list(name, lists.drawn.clone(), paint)
        .flex_1()
        .min_h(px(0.))
        .into_any_element()
}

fn answered_row(
    view: &Requests,
    given: &[Given],
    group: &Group,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Requests>,
) -> Stateful<Div> {
    let names = view.names();
    let first = &given[group.first()];
    let (n, height) = (first.asked.n, first.height);
    let alone = group.is_alone();
    let to = match alone {
        true => Screen::Picked(n),
        false => Screen::Answered(n),
    };
    let (word, tone) = words::answers(&first.answered, group.members.len());
    let answer_id = format!("approval-answer-{n}-at-{height}");
    let answer = design::status(answer_id, word, tone, theme).text_type(ladder.caption);
    let does = match (&*first.asked.asks, group.varies) {
        (Asks::One(_), Some(varies)) => {
            let each = group
                .members
                .iter()
                .map(|at| value(names, &given[*at].asked.asks, varies));
            each.collect::<Vec<_>>().join(", ")
        }
        (asks, _) => acts(names, asks, None),
    };
    let when = match first.at {
        Some(at) => words::answered_when(&design::clock(at)),
        None => words::answered_when(&words::block(height)),
    };
    let does = match &first.answered {
        Answered::Failed { why } => format!("{does} · {why}"),
        _ => does,
    };
    let open = view.screen.request();
    let mut members = group.members.iter().map(|at| given[*at].asked.n);
    let opened = view.screen == to || members.any(|n| open == Some(n));
    let press = cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| view.go(to, cx));
    let wearer = view.accounts.faces().of(first.asked.asker);
    let title = div()
        .flex()
        .items_center()
        .gap(space::MD)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(headline(&group.why).to_owned()),
        )
        .child(answer);
    let row = div()
        .id(format!("approval-answered-{n}-at-{height}"))
        .w_full()
        .flex()
        .flex_col()
        .gap(space::XXS)
        .px(space::BLOCK)
        .py(space::MD)
        .border_b_1()
        .border_color(theme.border)
        .when(opened, |row| row.bg(theme.accent_soft))
        .child(title)
        .child(
            div()
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .truncate()
                .child(does),
        )
        .child(ui::by(wearer, &format!(" · {when}"), ladder, theme));
    design::pressed_row(row, ladder)
        .role(Role::Button)
        .aria_label(words::open_request(n))
        .focusable()
        .on_click(press)
}

fn more_row(ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    design::row("approval-history-more", ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::waiting("reading", words::READING, theme))
}
