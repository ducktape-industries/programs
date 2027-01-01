//! The reader's own two lists, a tab each: every request that waits for them, alike ones as one
//! row to tick together, and the answers they gave, read a page at a time as they are scrolled.
//! `Lists` holds both reads for one reader; the rest draws them.
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use approvals_contract::{Response, headline};
use view::accesskit::AriaCurrent;
use view::accounts::Names;
use view::design::{Ladder, Nav, Page, Presses, Rows, Stand, Tone, space};
use view::methods::ChainHeads;
use view::prelude::*;
use view::{Div, FontWeight, Paged, Stateful};

use crate::alike::{self, Group};
use crate::describe::Asks;
use crate::read::{Asked, Given, Held, Reply, Shown, Source, Waiting};
use crate::send::Stands;
use crate::{Requests, Screen, Tab, ui, words};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    Day(String),
    Answer(usize, Group),
    More,
}

/// Which line of History a line is, wherever its answers stand among those read.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Day(String),
    Answer(Vec<u64>),
    More,
}

pub(crate) struct Waited;

impl EventEmitter<Waited> for Lists {}

pub(crate) struct Lists {
    pub(crate) reader: u64,
    held: Rc<RefCell<Held>>,
    waiting: Reread<Waiting>,
    /// Whether it was answered once how many wait, or refused: the tabs, one of which says it, stand
    /// from then on.
    is_counted: bool,
    waiting_rows: Vec<Vec<u64>>,
    waiting_drawn: ListState,
    answers: Paged<Given, Lists>,
    groups: Vec<Group>,
    lines: Vec<Line>,
    keys: Vec<Key>,
    drawn: ListState,
    names: Names,
    today: Option<u64>,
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
                cx.host().log(format!(
                    "{}: the chain's heads refused: {refused}",
                    Requests::NAME
                ));
            }
        });
        let mut lists = Lists {
            reader,
            held,
            waiting: Reread::default(),
            is_counted: false,
            waiting_rows: Vec::new(),
            waiting_drawn: ListState::new(0, ListAlignment::Top, px(0.)),
            answers: answers.on_moved(|lists: &mut Lists, _| lists.sort()),
            groups: Vec::new(),
            lines: Vec::new(),
            keys: Vec::new(),
            drawn: ListState::new(0, ListAlignment::Top, px(0.)),
            names,
            today: None,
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
            |lists, cx| {
                lists.is_counted = true;
                lists.lay_waiting();
                cx.emit(Waited)
            },
        );
    }

    fn lay_waiting(&mut self) {
        let now: Vec<Vec<u64>> = (self.waits().into_iter())
            .flat_map(|waiting| {
                let rows = waiting.groups.iter();
                rows.map(|group| numbers_of(waiting, group))
            })
            .collect();
        let asked = self.waits().into_iter().flat_map(|waiting| &waiting.asked);
        self.names.want(asked.flat_map(Asked::names));
        self.waiting_drawn.follow_from_top(&self.waiting_rows, &now);
        self.waiting_rows = now;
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

    pub(crate) fn told(&self, n: u64) -> Option<Shown> {
        let mut waiting = self.waits().into_iter().flat_map(|waiting| &waiting.asked);
        if let Some(asked) = waiting.find(|asked| asked.n == n) {
            return Some(Shown::by_its_row(asked.clone(), Vec::new()));
        }
        let given: Vec<&Given> = (self.given().iter())
            .filter(|given| given.asked.n == n)
            .collect();
        let asked = Asked {
            from: self.held.borrow().origin(n),
            ..given.first()?.asked.clone()
        };
        let answers = given.iter().rev().map(|given| Reply {
            by: self.reader,
            answered: given.answered.clone(),
            at: given.at,
        });
        Some(Shown::by_its_row(asked, answers.collect()))
    }

    pub(crate) fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub(crate) fn takes_ticks(&self, tab: Tab) -> bool {
        tab == Tab::Waiting && self.waits().is_some_and(Waiting::takes_ticks)
    }

    pub(crate) fn walked_in(&self, tab: Tab) -> Option<&'static str> {
        let (id, is_read, rows) = match tab {
            Tab::Waiting => {
                let refused = self.waiting.failed().or(self.waiting.refused());
                let rows = self.waits().map_or(0, |waiting| waiting.groups.len());
                (WAITING_ROWS, refused.is_none(), rows)
            }
            Tab::History => {
                let is_read = self.answers.failed().is_none();
                (ANSWERED_ROWS, is_read, self.groups.len())
            }
        };
        (is_read && rows > 0).then_some(id)
    }

    fn reveal(&self, answer: usize) {
        let is_it = |line: &Line| matches!(line, Line::Answer(at, _) if *at == answer);
        if let Some(line) = self.lines.iter().position(is_it) {
            self.drawn.scroll_to_reveal_item(line);
        }
    }

    pub(crate) fn call_by(&mut self, names: &Names, cx: &mut Context<Self>) {
        if self.names != *names {
            self.names = names.clone();
            self.sort();
            cx.notify();
        }
    }

    fn ticks(&mut self, time: u64, cx: &mut Context<Self>) {
        cx.time_is(time);
        let is_the_same_day = |sorted: u64| design::day(sorted) == design::day(time);
        if self.today.is_some_and(is_the_same_day) {
            return;
        }
        self.today = Some(time);
        self.sort();
        cx.notify();
    }

    fn sort(&mut self) {
        let given = self.answers.rows();
        let asked = given.iter().map(|given| &given.asked);
        self.names.want(asked.flat_map(Asked::names));
        let day = |given: &Given| given.at.map(|at| day_of(at, self.today));
        self.groups = alike::answers(&self.names, given, day);
        let mut lines = Vec::new();
        let mut shown = None;
        for (at, group) in self.groups.iter().enumerate() {
            let of = day(&given[group.first()]).filter(|of| shown.as_ref() != Some(of));
            if let Some(of) = of {
                lines.push(Line::Day(of.clone()));
                shown = Some(of);
            }
            lines.push(Line::Answer(at, group.clone()));
        }
        lines.extend(self.answers.goes_on().then_some(Line::More));
        let key = |line: &Line| match line {
            Line::Day(day) => Key::Day(day.clone()),
            Line::Answer(_, group) => {
                let members = group.members.iter();
                Key::Answer(members.map(|at| given[*at].asked.n).collect())
            }
            Line::More => Key::More,
        };
        let keys: Vec<Key> = lines.iter().map(key).collect();
        self.drawn.follow_from_top(&self.keys, &keys);
        (self.lines, self.keys) = (lines, keys);
    }
}

const WAITING_ROWS: &str = "approval-waiting";
const ANSWERED_ROWS: &str = "approval-history";

fn day_of(at: u64, now: Option<u64>) -> String {
    let day = design::day(at);
    let today = now.is_some_and(|now| design::day(now) == day);
    match today {
        true => say!(today).to_owned(),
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
    let page = design::page("approvals-page", say!(approvals), Nav::Child, ladder, theme);
    let Some(lists) = view.listed().filter(|lists| lists.is_counted) else {
        return page.child(unlisted(view, ladder, theme, cx));
    };
    let list = match view.tab {
        Tab::Waiting => waiting_list(view, &lists, ladder, theme, cx),
        Tab::History => history_list(view, &lists, ladder, theme, cx),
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
    let review = design::button("approval-review", say!(review), ladder, theme, review)
        .kind(design::Kind::Primary);
    let clear = view.answering.batch().is_none().then(|| {
        let clear = cx.listener(|view: &mut Requests, _: &ClickEvent, window, cx| {
            view.clear(window, cx);
        });
        design::button("approval-clear", say!(clear), ladder, theme, clear)
            .kind(design::Kind::Quiet)
    });
    div()
        .id("approval-gathered-bar")
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .px(space::BLOCK)
        .py(space::MD)
        .border_t_1()
        .border_color(theme.border)
        .child(
            design::beside(div())
                .font_weight(FontWeight::MEDIUM)
                .child(said),
        )
        .children(clear)
        .child(review)
}

fn unlisted(view: &Requests, ladder: &Ladder, theme: &Theme, cx: &App) -> AnyElement {
    let Some(nobody) = view.nobody() else {
        return reading(ladder, theme);
    };
    let yours = say!(requests_that_wait_for_you);
    let screen = nobody.screen("approvals-nobody", "circle-check", yours, ladder, theme, cx);
    screen.into_any_element()
}

fn reading(ladder: &Ladder, theme: &Theme) -> AnyElement {
    design::coming("approvals-list-reading", say!(reading), ladder, theme)
        .rows(design::Lead::Nothing, design::placeholder::PAGE)
        .build()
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
    let bar = design::composite("approval-tabs", Role::TabList, say!(requests))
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
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(design::grouped(count as u64))
        });
        let drawn = design::tab(tab.id(), tab.label(), selected, ladder, theme, pick)
            .gap(space::XS)
            .children(count);
        bar = bar.child(items.placed(index, drawn, Role::Tab));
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
    let nothing = design::empty_state(id, "circle-check", title, hint, ladder, theme);
    match ladder.narrow {
        true => ui::body("approvals-nothing").child(nothing),
        false => nothing,
    }
    .into_any_element()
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
        return reading(ladder, theme);
    };
    if waiting.asked.is_empty() {
        let words = (
            say!(nothing_waits_for_you),
            say!(request_someone_asks_you_to),
        );
        return none(name, words, ladder, theme);
    }
    let ticks = waiting.takes_ticks();
    let held = waiting.groups.iter().map(|group| {
        let numbers = numbers_of(waiting, group);
        let (n, alone) = (numbers[0], group.is_alone());
        let every = numbers.clone();
        let tick =
            cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| view.tick(&every, cx));
        let open = cx.listener(
            move |view: &mut Requests, _: &ClickEvent, _, cx| match alone {
                true => view.go(Screen::Picked(n), cx),
                false => view.gather(&numbers, cx),
            },
        );
        let row = Presses::of(n.to_string());
        let ticks = ticks && waiting.asked[group.first()].asks.decision().is_none();
        let row = match (ticks, view.answering.is_sending()) {
            (false, _) => row,
            (true, true) => row.idle(),
            (true, false) => row.press(tick),
        };
        row.lead(open)
    });
    let moved = cx.processor(|view: &mut Requests, stand: Stand, _, cx| {
        let lists = view.lists.as_ref().map(Entity::get);
        if let Some(lists) = lists.filter(|_| stand.is_by_keys()) {
            lists.waiting_drawn.scroll_to_reveal_item(stand.at());
        }
        view.waiting_stand = stand;
        cx.notify();
    });
    let stand = &view.waiting_stand;
    let (rows, made) = design::rows(name, say!(waiting), stand, held.collect(), moved);
    let (ladder, theme) = (*ladder, *theme);
    let paint = cx.processor(move |view: &mut Requests, at: usize, _, cx| {
        let lists = view.lists.as_ref().map(Entity::get);
        let row = lists.as_ref().and_then(|lists| {
            let waiting = lists.waits()?;
            let row = (at, waiting.groups.get(at)?);
            Some(waiting_row(view, waiting, row, &made, cx, &ladder, &theme))
        });
        row.map_or_else(|| div().into_any_element(), IntoElement::into_any_element)
    });
    let paint = move |at: usize, window: &mut Window, app: &mut App| paint(at, window, app);
    let waits = list("approval-waiting-lines", lists.waiting_drawn.clone(), paint)
        .flex_1()
        .min_h(px(0.));
    rows.flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(waits)
        .into_any_element()
}

fn numbers_of(waiting: &Waiting, group: &Group) -> Vec<u64> {
    let members = group.members.iter();
    members.map(|at| waiting.asked[*at].n).collect()
}

fn waiting_row(
    view: &Requests,
    waiting: &Waiting,
    (at, group): (usize, &Group),
    made: &Rows,
    app: &App,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let names = view.names();
    let first = &waiting.asked[group.first()];
    let numbers = numbers_of(waiting, group);
    let n = first.n;
    let tick = (first.asks.decision().is_none() && waiting.takes_ticks()).then(|| {
        let on = numbers.iter().all(|n| view.answering.is_ticked(*n));
        let label = words::tick(numbers.len(), headline(&group.why));
        let id = format!("approval-tick-{n}");
        let enabled = !view.answering.is_sending();
        let tick = design::tick_box(id, label, on, enabled, ladder, theme, made.click(at, 0));
        made.made(at, 0, tick, Role::CheckBox).flex_none()
    });
    let age = first.at.map(|at| {
        div()
            .flex_none()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(design::aged("ago", at, design::ago))
    });
    let said = headline(&group.why).to_owned();
    let why = design::wraps(div().flex().items_start().gap(space::SM), ladder)
        .child(two_lines(design::beside(div()), ladder).child(said.clone()))
        .children(age);
    let stopped = stopped(view, &numbers);
    let does = does(names, waiting, group);
    let from = first.from.as_deref();
    let from = from.and_then(|link| view.origins.label(link));
    let since = first.at;
    let since = since.and_then(|at| app.timed(move |now| design::ago_in_words(now, at)));
    let rest = design::heard(
        stopped
            .iter()
            .map(|(_, said, _)| said.clone())
            .chain([words::byline(names, first.asker)])
            .chain(from.map(str::to_owned))
            .chain(since)
            .chain(does.iter().map(Does::heard)),
    );
    let stopped = stopped.map(|(n, said, tone)| {
        let id = format!("approval-waiting-refused-{n}");
        design::status(id, said, tone, theme).text_type(ladder.secondary)
    });
    let id = match group.is_alone() {
        true => format!("approval-waiting-{n}"),
        false => format!("approval-alike-{n}"),
    };
    let open = view.screen.request();
    let opened = open.is_some_and(|open| numbers.contains(&open));
    let members = group.members.iter().map(|at| &waiting.asked[*at]);
    let accounts: Vec<u64> = members.flat_map(|asked| asked.asks.accounts()).collect();
    let does = does.iter().map(|does| does.drawn(ladder, theme));
    let does = does.map(|does| view.once_named(does, accounts.iter().copied()));
    let words = div()
        .id(id)
        .w_full()
        .flex()
        .flex_col()
        .gap(space::XS)
        .py(space::MD)
        .child(why)
        .children(does)
        .children(stopped)
        .child(ui::by_in_a_row(view, first.asker, from, ladder, theme));
    let words = design::pressed(words, ladder)
        .when_some(alone(view, n, group), |words, address| {
            words.resource(address)
        })
        .aria_label(said.clone())
        .aria_description(rest)
        .when(opened, |words| words.aria_current(AriaCurrent::True));
    let place = usize::from(tick.is_some());
    let row = div()
        .id(format!("approval-row-{n}"))
        .when(ladder.touch, Stateful::detent)
        .w_full()
        .flex()
        .items_start()
        .gap(space::SM)
        .map(|row| design::wraps(row, ladder))
        .px(space::BLOCK)
        .border_b_1()
        .border_color(theme.border)
        .when(made.is_lit(at), |row| row.bg(theme.hover))
        .when(opened, |row| row.bg(theme.accent_soft))
        .children(tick.map(|tick| tick.when(!ladder.touch, |tick| tick.mt(space::SM))))
        .child(design::beside(made.press(at, place, words, Role::Button)));
    made.row(at, said, row)
}

fn stopped(view: &Requests, numbers: &[u64]) -> Option<(u64, String, Tone)> {
    let stops = numbers.iter().filter_map(|n| {
        let stop = view.answering.stop_of(*n)?;
        Some((*n, stop.stands))
    });
    let stops: Vec<(u64, Stands)> = stops.collect();
    let (n, stands) = *stops.first()?;
    let (word, tone) = words::stands(stands);
    let said = match numbers.len() {
        1 => design::capital(word),
        of => {
            let alike = stops.iter().filter(|(_, other)| *other == stands);
            say!(alike_of_all_and_word, alike = alike.count(), all = of, word)
        }
    };
    Some((n, said, tone))
}

fn two_lines(words: Div, ladder: &Ladder) -> Div {
    match ladder.narrow {
        true => words,
        false => words.line_clamp(2),
    }
}

fn acts(names: &Names, asks: &Asks, but: Option<usize>) -> String {
    match asks {
        Asks::Decision(_) => say!(decision).to_owned(),
        Asks::One(said) => words::said_line(names, said, but),
        Asks::Several { ops, .. } => words::operations(ops.len()),
    }
}

struct Does {
    mark: Option<(&'static str, String)>,
    said: String,
    lists_values: bool,
}

impl Does {
    fn of(mark: Option<(&'static str, String)>, said: String) -> Self {
        Self {
            mark,
            said,
            lists_values: false,
        }
    }

    fn heard(&self) -> String {
        match &self.mark {
            Some((_, word)) => format!("{word}: {}", self.said),
            None => self.said.clone(),
        }
    }

    fn drawn(&self, ladder: &Ladder, theme: &Theme) -> Div {
        let said = self.said.clone();
        if self.lists_values {
            return two_lines(div(), ladder)
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(said);
        }
        let mark = self.mark.clone();
        design::wraps(div().flex().items_center().gap(space::XS), ladder)
            .text_type(ladder.secondary)
            .children(mark.map(|(id, word)| ui::tag(id, word, ladder, theme)))
            .child(design::one_line(design::beside(div()), ladder).child(said))
    }
}

fn does(names: &Names, waiting: &Waiting, group: &Group) -> Vec<Does> {
    let first = &waiting.asked[group.first()];
    match (&*first.asks, group.varies) {
        (Asks::Decision(d), _) => d
            .points
            .first()
            .map(|p| Does::of(None, p.today.clone()))
            .into_iter()
            .collect(),
        (Asks::One(said), None) => {
            let vote = said.vote().map(|_| (ui::VOTE, say!(your_vote).to_owned()));
            vec![Does::of(vote, words::said_line(names, said, None))]
        }
        (Asks::One(said), Some(varies)) => {
            let count = words::alike(group.members.len());
            let each = group
                .members
                .iter()
                .map(|at| value(names, &waiting.asked[*at].asks, varies));
            let values = Does {
                lists_values: true,
                ..Does::of(None, each.collect::<Vec<_>>().join(", "))
            };
            let act = words::said_line(names, said, Some(varies));
            vec![Does::of(Some(("approval-alike-count", count)), act), values]
        }
        (Asks::Several { ops, groups }, _) => {
            let count = words::operations(ops.len());
            let mut mark = Some(("approval-operations", count));
            let lines = groups.iter().take(OPS_IN_A_ROW).map(|group| {
                let said = words::said_line(names, &ops[group.first()], group.varies);
                let said = match group.is_alone() {
                    true => said,
                    false => format!("{}: {said}", words::alike(group.members.len())),
                };
                Does::of(mark.take(), said)
            });
            lines.collect()
        }
    }
}

const OPS_IN_A_ROW: usize = 2;

fn value(names: &Names, asks: &Asks, varies: usize) -> String {
    match asks {
        Asks::One(said) => ui::varying_words(names, said, varies),
        Asks::Decision(_) | Asks::Several { .. } => String::new(),
    }
}

fn history_list(
    view: &Requests,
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
        return reading(ladder, theme);
    }
    if lists.answers.count() == 0 {
        let words = (say!(no_answers_yet), say!(request_you_approve_or_decline));
        return none(name, words, ladder, theme);
    }
    let given = lists.given();
    let held = lists.groups.iter().map(|group| {
        let first = &given[group.first()];
        let to = opens(first, group);
        let press = cx.listener(move |view: &mut Requests, _: &ClickEvent, _, cx| view.go(to, cx));
        Presses::of(format!("{}-at-{}", first.asked.n, first.height)).lead(press)
    });
    let moved = cx.processor(|view: &mut Requests, stand: Stand, _, cx| {
        let lists = view.lists.as_ref().map(Entity::get);
        if let Some(lists) = lists.filter(|_| stand.is_by_keys()) {
            lists.reveal(stand.at());
        }
        view.history_stand = stand;
        cx.notify();
    });
    let stand = &view.history_stand;
    let rows = design::rows(name, say!(history), stand, held.collect(), moved);
    let (rows, made) = design::partly(rows, lists.answers.goes_on());
    let (ladder, theme) = (*ladder, *theme);
    let paint = cx.processor(move |view: &mut Requests, at: usize, _, _| {
        let Some(lists) = view.lists.as_ref().map(Entity::get) else {
            return div().into_any_element();
        };
        match lists.lines.get(at) {
            Some(Line::Day(day)) => div()
                .id(format!("approval-day-{day}"))
                .role(Role::Heading)
                .aria_level(2)
                .px(space::BLOCK)
                .pt(space::MD)
                .text_type(ladder.secondary)
                .text_color(theme.muted)
                .child(day.clone())
                .into_any_element(),
            Some(Line::Answer(at, group)) => {
                answered_row(view, &lists, (*at, group), &made, &ladder, &theme).into_any_element()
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
    let answers = list("approval-history-lines", lists.drawn.clone(), paint)
        .flex_1()
        .min_h(px(0.));
    rows.flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(answers)
        .into_any_element()
}

// The address of the one request a row stands for; none for a row of several.
fn alone(view: &Requests, n: u64, group: &Group) -> Option<String> {
    group.is_alone().then(|| view.link_of(n))?
}

fn opens(first: &Given, group: &Group) -> Screen {
    match group.is_alone() {
        true => Screen::Picked(first.asked.n),
        false => Screen::Answered(first.asked.n),
    }
}

fn answered_row(
    view: &Requests,
    lists: &Lists,
    (at, group): (usize, &Group),
    made: &Rows,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let names = view.names();
    let given = lists.given();
    let first = &given[group.first()];
    let (n, height) = (first.asked.n, first.height);
    let to = opens(first, group);
    let (word, tone) = words::answers(&first.answered, group.members.len());
    let answer_id = format!("approval-answer-{n}-at-{height}");
    let answer = design::status(answer_id, word.clone(), tone, theme).text_type(ladder.secondary);
    let does = match (&*first.asked.asks, group.varies) {
        (Asks::Decision(d), _) => crate::decision::outcome(d, &first.answered),
        (Asks::One(_), Some(varies)) => {
            let each = group
                .members
                .iter()
                .map(|at| value(names, &given[*at].asked.asks, varies));
            each.collect::<Vec<_>>().join(", ")
        }
        (asks, _) => acts(names, asks, None),
    };
    let when = words::answered_when(&first.answered, first.at.map(design::clock).as_deref());
    let does = match &first.answered {
        Response::Failed { why } => format!("{does} · {why}"),
        _ => does,
    };
    let open = view.screen.request();
    let mut members = group.members.iter().map(|at| given[*at].asked.n);
    let opened = view.screen == to || members.any(|n| open == Some(n));
    let asker = first.asked.asker;
    let day = first.at.map(|at| day_of(at, lists.today));
    let said = headline(&group.why).to_owned();
    let named = design::heard([said.clone(), word]);
    let rest = design::heard(
        std::iter::once(words::byline(names, asker))
            .chain(when.clone())
            .chain(day)
            .chain([does.clone()]),
    );
    let title = design::wraps(div().flex().items_center().gap(space::MD), ladder)
        .child(design::one_line(design::beside(div()), ladder).child(said))
        .child(answer);
    let does = design::one_line(div(), ladder)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(does);
    let members = group.members.iter().map(|at| &given[*at].asked);
    let accounts = members.flat_map(|asked| asked.asks.accounts());
    let does = view.once_named(does, accounts);
    let suffix = when.map(|when| format!(" · {when}")).unwrap_or_default();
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
        .when(made.is_lit(at), |row| row.bg(theme.hover))
        .when(opened, |row| row.bg(theme.accent_soft))
        .child(title)
        .child(does)
        .child(ui::by(view, asker, &suffix, ladder, theme));
    let row = design::pressed_row(row, ladder)
        .when_some(alone(view, n, group), |row, address| row.resource(address))
        .aria_label(named.clone())
        .aria_description(rest)
        .when(opened, |row| row.aria_current(AriaCurrent::True));
    let place = div().id(format!("approval-answered-row-{n}-at-{height}"));
    let place = place.w_full().child(made.press(at, 0, row, Role::Button));
    made.row(at, named, place)
}

fn more_row(ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    design::row("approval-history-more", ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::reading("reading", say!(reading), theme))
}
