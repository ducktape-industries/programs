//! The list of tasks line by line: what waits on the reader, then each section's head, its tasks and its
//! Show more. `List::lay` lays them as what is held moves, so a draw builds the lines on screen and no
//! others.
use std::collections::HashMap;
use std::rc::Rc;

use view::design::Further;
use view::prelude::*;

use crate::age::{self, Age};
use crate::list::{List, Listing};
use crate::sections::{CLOSED, OPEN, Section};
use crate::{Row, Word, words};

/// One line of the list. A task's `place` is its own among all the tasks the arrows walk.
#[derive(Clone)]
pub(crate) enum Line {
    Asks,
    Head(Section),
    Day,
    State(Section),
    Task {
        section: Section,
        place: usize,
        row: Rc<Row>,
        age: Entity<Age>,
    },
    More(Section),
    /// Room under the day's tasks, this many of them, that a hand sliding over its hours moves nothing.
    Room(usize),
}

/// Which line a line is, whatever it says and wherever it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Asks,
    Head(Section),
    Day,
    State(Section),
    Task(Section, u32),
    More(Section),
    Room,
}

impl Key {
    pub(crate) fn id(self) -> String {
        match self {
            Key::Asks => "line-asks".to_owned(),
            Key::Head(section) => format!("line-head-{}", section.named()),
            Key::Day => "line-day".to_owned(),
            Key::State(section) => format!("line-state-{}", section.named()),
            Key::Task(section, task) => format!("line-{}-{task}", section.named()),
            Key::More(section) => format!("line-more-{}", section.named()),
            Key::Room => "line-room".to_owned(),
        }
    }
}

impl Line {
    pub(crate) fn key(&self) -> Key {
        match self {
            Line::Asks => Key::Asks,
            Line::Head(section) => Key::Head(*section),
            Line::Day => Key::Day,
            Line::State(section) => Key::State(*section),
            Line::Task { section, row, .. } => Key::Task(*section, row.id),
            Line::More(section) => Key::More(*section),
            Line::Room(_) => Key::Room,
        }
    }
}

/// Where the arrows stand: on a task by its key, so one that moves keeps them, and once it is gone
/// on the one that took its place.
#[derive(Default)]
struct Stand {
    on: Option<Key>,
    place: usize,
    is_by_keys: bool,
}

pub(crate) struct Laid {
    lines: Vec<Line>,
    keys: Vec<Key>,
    tasks: Vec<usize>,
    stand: Stand,
    pub(crate) drawn: ListState,
}

impl Default for Laid {
    fn default() -> Self {
        let drawn = ListState::new(0, ListAlignment::Top, px(0.));
        drawn.set_scroll_handler(|_, _, _| {});
        Self {
            lines: Vec::new(),
            keys: Vec::new(),
            tasks: Vec::new(),
            stand: Stand::default(),
            drawn,
        }
    }
}

impl Laid {
    pub(crate) fn line(&self, at: usize) -> Option<&Line> {
        self.lines.get(at)
    }

    pub(crate) fn task(&self, place: usize) -> Option<&Rc<Row>> {
        match self.lines.get(*self.tasks.get(place)?)? {
            Line::Task { row, .. } => Some(row),
            _ => None,
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.tasks.len()
    }

    pub(crate) fn goes_on(&self) -> bool {
        let more = |key: &Key| matches!(key, Key::More(_));
        self.keys.iter().any(more)
    }

    pub(crate) fn ages(&self) -> impl Iterator<Item = &Entity<Age>> {
        self.lines.iter().filter_map(|line| match line {
            Line::Task { age, .. } => Some(age),
            _ => None,
        })
    }

    pub(crate) fn stands_at(&self) -> usize {
        self.stand.place
    }

    pub(crate) fn is_lit(&self, place: usize) -> bool {
        self.stand.is_by_keys && self.stand.place == place
    }

    pub(crate) fn is_walked(&self) -> bool {
        self.stand.on.is_some() && !self.tasks.is_empty()
    }

    pub(crate) fn stand_on(&mut self, place: usize, is_by_keys: bool) {
        let on = self.tasks.get(place).map(|line| self.keys[*line]);
        self.stand = Stand {
            on,
            place,
            is_by_keys,
        };
    }

    pub(crate) fn walk_to(&mut self, place: usize) {
        let is_a_step = place.abs_diff(self.stand.place) <= 1;
        self.stand_on(place, true);
        let Some(line) = self.tasks.get(place).copied() else {
            return;
        };
        if is_a_step {
            return self.drawn.scroll_to_reveal_item(line);
        }
        let is_first = place == 0;
        self.drawn.scroll_to(ListOffset {
            item_ix: if is_first { 0 } else { line },
            offset_in_item: px(0.),
        });
    }

    fn lay(&mut self, lines: Vec<Line>) {
        let keys: Vec<Key> = lines.iter().map(Line::key).collect();
        self.drawn.follow_from_top(&self.keys, &keys);
        let places = lines.iter().enumerate();
        let tasks = places.filter(|(_, line)| matches!(line, Line::Task { .. }));
        self.tasks = tasks.map(|(at, _)| at).collect();
        (self.lines, self.keys) = (lines, keys);
        let is_it = |line: &usize| Some(self.keys[*line]) == self.stand.on;
        let stood = self.tasks.iter().position(is_it);
        let last = self.tasks.len().saturating_sub(1);
        self.stand.place = stood.unwrap_or(self.stand.place.min(last));
    }

    fn take_ages(&mut self) -> HashMap<Key, Entity<Age>> {
        let aged = |line: Line| match line {
            Line::Task {
                section, row, age, ..
            } => Some((Key::Task(section, row.id), age)),
            _ => None,
        };
        std::mem::take(&mut self.lines)
            .into_iter()
            .filter_map(aged)
            .collect()
    }
}

/// The lines as they are laid one after another, each age kept with the task it was told of.
struct Laying {
    lines: Vec<Line>,
    ages: HashMap<Key, Entity<Age>>,
    place: usize,
    now: u64,
}

impl Laying {
    fn task(&mut self, section: Section, row: &Rc<Row>, since: u64, cx: &mut Context<List>) {
        let held = self.ages.remove(&Key::Task(section, row.id));
        self.lines.push(Line::Task {
            section,
            place: self.place,
            row: row.clone(),
            age: age::told(held, since, self.now, words::ago, cx),
        });
        self.place += 1;
    }

    fn listing<'a>(
        &mut self,
        section: Section,
        listing: &Listing,
        rows: impl Iterator<Item = &'a Rc<Row>>,
        cx: &mut Context<List>,
    ) {
        let says_how_it_stands = listing.says_how_it_stands();
        self.lines
            .extend(says_how_it_stands.then_some(Line::State(section)));
        rows.for_each(|row| self.task(section, row, row.updated, cx));
        let goes_on = listing.pages.goes_on();
        self.lines.extend(goes_on.then_some(Line::More(section)));
    }
}

impl List {
    pub(crate) fn lay(&mut self, cx: &mut Context<Self>) {
        let mut laying = Laying {
            lines: Vec::new(),
            ages: self.laid.take_ages(),
            place: 0,
            now: self.now.unwrap_or_else(|| self.newest()),
        };
        match (self.is_listing(), self.finding.as_ref()) {
            (false, _) => {}
            (true, Some(finding)) if finding.found.is_some() => {
                self.lay_the_found(&mut laying, cx);
            }
            (true, _) => self.lay_every_section(&mut laying, cx),
        }
        self.laid.lay(laying.lines);
    }

    fn lay_the_found(&self, laying: &mut Laying, cx: &mut Context<Self>) {
        let Some(finding) = &self.finding else {
            return;
        };
        match (finding.shows_the_last_found(), &finding.found) {
            (true, _) => {
                let before = finding.before.iter();
                before.for_each(|row| laying.task(Section::Found, row, row.updated, cx));
            }
            (false, Some(found)) => {
                laying.listing(Section::Found, found, found.pages.rows().iter(), cx);
            }
            (false, None) => {}
        }
    }

    fn lay_every_section(&self, laying: &mut Laying, cx: &mut Context<Self>) {
        let asks = self.yours.failed().is_some() || !self.yours.asks.is_empty();
        laying.lines.extend(asks.then_some(Line::Asks));
        for word in OPEN {
            let count = self.count_in(word);
            let is_left_out = count == Some(0) && word != Word::Active;
            if is_left_out {
                continue;
            }
            let section = Section::Of(word);
            laying.lines.push(Line::Head(section));
            let listing = self.section(word).filter(|_| count != Some(0));
            if let Some(listing) = listing {
                let is_yours = |row: &&Rc<Row>| word == Word::Waiting && self.yours.has(row.id);
                let rows = listing.pages.rows().iter().filter(|row| !is_yours(row));
                laying.listing(section, listing, rows, cx);
            }
        }
        self.lay_the_day(laying, cx);
        for word in CLOSED {
            let section = Section::Of(word);
            laying.lines.push(Line::Head(section));
            if let Some(listing) = self.section(word) {
                laying.listing(section, listing, listing.pages.rows().iter(), cx);
            }
        }
    }

    fn lay_the_day(&self, laying: &mut Laying, cx: &mut Context<Self>) {
        let day = &self.finished;
        let holds_any = day.count().is_some_and(|count| count > 0);
        let says_how_it_stands = day.failed().is_some() || day.is_being_read();
        let says_anything = says_how_it_stands || day.count().is_some();
        let section = Section::Finished;
        let above_the_rows = [
            says_anything.then_some(Line::Head(section)),
            holds_any.then_some(Line::Day),
            says_how_it_stands.then_some(Line::State(section)),
        ];
        laying.lines.extend(above_the_rows.into_iter().flatten());
        if !holds_any {
            return;
        }
        let shown = day.shown_rows();
        for (row, time) in &shown {
            laying.task(section, row, *time, cx);
        }
        let goes_on = !matches!(day.further(), Further::Ended);
        laying.lines.extend(goes_on.then_some(Line::More(section)));
        let is_told = day.told().is_some();
        laying
            .lines
            .extend(is_told.then_some(Line::Room(shown.len())));
    }

    pub(crate) fn came(&self, cx: &App) -> HashMap<Key, usize> {
        let found = self.finding.iter().filter_map(|finding| {
            let found = finding.found.as_ref();
            found.map(|found| (Section::Found, found))
        });
        let sections = self.sections.iter();
        let sections = sections.map(|(word, listing)| (Section::Of(*word), listing));
        let came = sections.chain(found).flat_map(|(section, listing)| {
            let turns = listing.turns(cx).into_iter();
            turns.map(move |(task, turn)| (Key::Task(section, task), turn))
        });
        came.collect()
    }
}
