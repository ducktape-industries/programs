//! The list of tasks line by line: those that wait on the reader, the axis, then each status's head,
//! its tasks and its Show more. `List::lay` lays them as what is held moves, so a draw builds the
//! lines on screen and no others.
use std::collections::HashMap;
use std::rc::Rc;

use view::prelude::*;

use crate::Row;
use crate::age::{self, Age};
use crate::list::{List, Listing};
use crate::sections::{ORDER, Section};

/// One line of the list. A task's `place` is its own among all the tasks the arrows walk.
#[derive(Clone)]
pub(crate) enum Line {
    Head(Section),
    Axis,
    State(Section),
    Task {
        section: Section,
        place: usize,
        row: Rc<Row>,
        age: Entity<Age>,
    },
    More(Section),
}

/// Which line a line is, whatever it says and wherever it stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Key {
    Head(Section),
    Axis,
    State(Section),
    Task(Section, u32),
    More(Section),
}

impl Key {
    pub(crate) fn id(self) -> String {
        match self {
            Key::Head(section) => format!("line-head-{}", section.named()),
            Key::Axis => "line-axis".to_owned(),
            Key::State(section) => format!("line-state-{}", section.named()),
            Key::Task(section, task) => format!("line-{}-{task}", section.named()),
            Key::More(section) => format!("line-more-{}", section.named()),
        }
    }
}

impl Line {
    pub(crate) fn key(&self) -> Key {
        match self {
            Line::Head(section) => Key::Head(*section),
            Line::Axis => Key::Axis,
            Line::State(section) => Key::State(*section),
            Line::Task { section, row, .. } => Key::Task(*section, row.id),
            Line::More(section) => Key::More(*section),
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

    pub(crate) fn task(&self, place: usize) -> Option<(Section, &Rc<Row>)> {
        match self.lines.get(*self.tasks.get(place)?)? {
            Line::Task { section, row, .. } => Some((*section, row)),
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
        self.stand.is_by_keys & (self.stand.place == place)
    }

    pub(crate) fn is_walked(&self) -> bool {
        self.stand.on.is_some() & !self.tasks.is_empty()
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

fn since(section: Section, row: &Row) -> u64 {
    match (section, &row.wait) {
        (Section::Yours, Some(wait)) => wait.since,
        _ => row.updated,
    }
}

impl List {
    pub(crate) fn lay(&mut self, cx: &mut Context<Self>) {
        let mut ages = self.laid.take_ages();
        let now = self.now.unwrap_or_else(|| self.newest());
        let mut place = 0;
        let mut lines = Vec::new();
        let mut list = |section: Section, listing: &Listing, lines: &mut Vec<Line>| {
            let pages = &listing.pages;
            lines.extend(listing.says_how_it_stands().then_some(Line::State(section)));
            for row in pages.rows() {
                let held = ages.remove(&Key::Task(section, row.id));
                lines.push(Line::Task {
                    section,
                    place,
                    row: row.clone(),
                    age: age::told(held, since(section, row), now, cx),
                });
                place += 1;
            }
            lines.extend(pages.goes_on().then_some(Line::More(section)));
        };
        if self.is_listing() {
            if let Some(yours) = self.yours.as_ref().filter(|yours| yours.has_any()) {
                lines.push(Line::Head(Section::Yours));
                if !self.yours_folded {
                    list(Section::Yours, yours, &mut lines);
                }
            }
            lines.push(Line::Axis);
            for word in ORDER {
                let section = Section::Of(word);
                lines.push(Line::Head(section));
                if let Some(listing) = self.section(word) {
                    list(section, listing, &mut lines);
                }
            }
        }
        self.laid.lay(lines);
    }

    pub(crate) fn came(&self, cx: &App) -> HashMap<Key, usize> {
        let yours = self.yours.iter().map(|yours| (Section::Yours, yours));
        let sections = self.sections.iter();
        let sections = sections.map(|(word, listing)| (Section::Of(*word), listing));
        let came = yours.chain(sections).flat_map(|(section, listing)| {
            let turns = listing.turns(cx).into_iter();
            turns.map(move |(task, turn)| (Key::Task(section, task), turn))
        });
        came.collect()
    }
}
