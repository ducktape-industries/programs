//! The list of tasks line by line: what waits on the reader, then each section's head, its tasks and its
//! Show more. `List::lay` lays them as what is held moves, so a draw builds the lines on screen and no
//! others.
use std::collections::HashMap;
use std::rc::Rc;

use view::design::Further;
use view::prelude::*;

use crate::list::{List, Listing};
use crate::sections::{CLOSED, OPEN, Section};
use crate::{Row, Word};

/// What stands under a status heading in this layout.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Fold {
    Shut,
    Reading,
    Open,
}

/// A line of the list, with its place if the arrows walk it.
#[derive(Clone)]
pub(crate) enum Line {
    Asks,
    Head {
        word: Word,
        place: usize,
        fold: Fold,
    },
    LiveHead {
        under_way: Option<u64>,
        at_work: usize,
    },
    DayHead,
    Day,
    State(Section),
    Task {
        section: Section,
        place: usize,
        row: Rc<Row>,
        since: u64,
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
            Line::Head { word, .. } => Key::Head(Section::Of(*word)),
            Line::LiveHead { .. } => Key::Head(Section::Of(Word::Active)),
            Line::DayHead => Key::Head(Section::Finished),
            Line::Day => Key::Day,
            Line::State(section) => Key::State(*section),
            Line::Task { section, row, .. } => Key::Task(*section, row.id),
            Line::More(section) => Key::More(*section),
            Line::Room(_) => Key::Room,
        }
    }
}

/// Where the arrows stand: on a task or a section head by its key, then on what takes its place.
#[derive(Default)]
struct Stand {
    on: Option<Key>,
    place: usize,
    is_by_keys: bool,
}

pub(crate) struct Laid {
    lines: Vec<Line>,
    keys: Vec<Key>,
    walk: Vec<usize>,
    stand: Stand,
    pub(crate) drawn: ListState,
}

impl Default for Laid {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            keys: Vec::new(),
            walk: Vec::new(),
            stand: Stand::default(),
            drawn: ListState::new(0, ListAlignment::Top, px(0.)),
        }
    }
}

impl Laid {
    pub(crate) fn line(&self, at: usize) -> Option<&Line> {
        self.lines.get(at)
    }

    pub(crate) fn item(&self, place: usize) -> Option<&Line> {
        self.line(*self.walk.get(place)?)
    }

    pub(crate) fn count(&self) -> usize {
        self.walk.len()
    }

    pub(crate) fn goes_on(&self) -> bool {
        let more = |key: &Key| matches!(key, Key::More(_));
        self.keys.iter().any(more)
    }

    pub(crate) fn stands_at(&self) -> usize {
        self.stand.place
    }

    pub(crate) fn is_lit(&self, place: usize) -> bool {
        self.stand.is_by_keys && self.stand.place == place
    }

    pub(crate) fn stand_on(&mut self, place: usize, is_by_keys: bool) {
        let on = self.walk.get(place).map(|line| self.keys[*line]);
        self.stand = Stand {
            on,
            place,
            is_by_keys,
        };
    }

    pub(crate) fn walk_to(&mut self, place: usize, fitted: bool) {
        let is_a_step = place.abs_diff(self.stand.place) <= 1;
        self.stand_on(place, true);
        let Some(line) = self.walk.get(place).copied() else {
            return;
        };
        if fitted || is_a_step {
            return self.drawn.scroll_to_reveal_item(line);
        }
        let is_first = place == 0;
        self.drawn.scroll_to(ListOffset {
            item_ix: if is_first { 0 } else { line },
            offset_in_item: px(0.),
        });
    }

    fn lay(&mut self, Laying { lines, walk }: Laying) {
        let keys: Vec<Key> = lines.iter().map(Line::key).collect();
        self.drawn.follow_from_top(&self.keys, &keys);
        (self.lines, self.keys, self.walk) = (lines, keys, walk);
        let stood = self.walk.iter().position(|line| match self.stand.on {
            Some(key) => self.keys[*line] == key,
            None => matches!(self.keys[*line], Key::Task(..)),
        });
        let last = self.walk.len().saturating_sub(1);
        self.stand.place = stood.unwrap_or(self.stand.place.min(last));
    }
}

/// The lines as they are laid one after another.
#[derive(Default)]
struct Laying {
    lines: Vec<Line>,
    walk: Vec<usize>,
}

impl Laying {
    fn next_place(&mut self) -> usize {
        let place = self.walk.len();
        self.walk.push(self.lines.len());
        place
    }

    fn head(&mut self, word: Word, fold: Fold) {
        let place = self.next_place();
        self.lines.push(Line::Head { word, place, fold });
    }

    fn task(&mut self, section: Section, row: &Rc<Row>, since: u64) {
        let place = self.next_place();
        self.lines.push(Line::Task {
            section,
            place,
            row: row.clone(),
            since,
        });
    }

    fn listing<'a>(
        &mut self,
        section: Section,
        listing: &Listing,
        rows: impl Iterator<Item = &'a Rc<Row>>,
    ) {
        let says_how_it_stands = listing.says_how_it_stands();
        self.lines
            .extend(says_how_it_stands.then_some(Line::State(section)));
        rows.for_each(|row| self.task(section, row, row.updated));
        let goes_on = listing.pages.goes_on();
        self.lines.extend(goes_on.then_some(Line::More(section)));
    }
}

impl List {
    pub(crate) fn lay(&mut self) {
        if self.is_summary() && self.live.held() && self.laid.count() > 0 {
            return;
        }
        let mut laying = Laying::default();
        match (self.is_listing(), self.finding.as_ref()) {
            _ if self.is_summary() => self.lay_live(&mut laying),
            (false, _) => {}
            (true, Some(finding)) if finding.found.is_some() => {
                self.lay_the_found(&mut laying);
            }
            (true, _) => self.lay_every_section(&mut laying),
        }
        self.laid.lay(laying);
    }

    fn lay_the_found(&self, laying: &mut Laying) {
        let finding = self.finding.as_ref();
        if let Some(found) = finding.and_then(|finding| finding.found.as_ref()) {
            laying.listing(Section::Found, found, found.pages.rows().iter());
        }
    }

    fn lay_live(&self, laying: &mut Laying) {
        let section = Section::Of(Word::Active);
        if self.live_refusal().is_some() {
            laying.lines.push(Line::State(section));
            return;
        }
        if let Some(rows) = self.live.rows.ready().filter(|rows| !rows.is_empty()) {
            laying.lines.push(Line::LiveHead {
                under_way: self.count_in(Word::Active),
                at_work: rows.len(),
            });
            for row in rows {
                laying.task(section, row, row.updated);
            }
        }
    }

    fn lay_every_section(&self, laying: &mut Laying) {
        let asks = self.yours.failed().is_some() || !self.yours.asks.is_empty();
        laying.lines.extend(asks.then_some(Line::Asks));
        for word in OPEN {
            let count = self.count_in(word);
            let is_left_out = count == Some(0) && word != Word::Active;
            if is_left_out {
                continue;
            }
            self.lay_section(word, laying);
        }
        self.lay_the_day(laying);
        for word in CLOSED {
            self.lay_section(word, laying);
        }
    }

    fn lay_section(&self, word: Word, laying: &mut Laying) {
        let listing = self.section(word);
        let first_page =
            CLOSED.contains(&word) && listing.is_some_and(|list| list.pages.is_loading());
        let fold = match self.is_open(word) {
            false => Fold::Shut,
            true if first_page => Fold::Reading,
            true => Fold::Open,
        };
        laying.head(word, fold);
        if fold != Fold::Open {
            return;
        }
        let says_nothing = word == Word::Active && self.count_in(word) == Some(0);
        if says_nothing {
            return;
        }
        if let Some(listing) = listing {
            let is_yours = |row: &&Rc<Row>| word == Word::Waiting && self.yours.has(row.id);
            let rows = listing.pages.rows().iter().filter(|row| !is_yours(row));
            laying.listing(Section::Of(word), listing, rows);
        }
    }

    pub(crate) fn place_of(&self, task: u32) -> Option<usize> {
        let lists_it = |word| {
            self.section(word)
                .is_some_and(|listing| listing.pages.rows().iter().any(|row| row.id == task))
        };
        (0..self.laid.count()).find(|place| match self.laid.item(*place) {
            Some(Line::Task { row, .. }) => row.id == task,
            Some(Line::Head { word, .. }) => !self.is_open(*word) && lists_it(*word),
            _ => false,
        })
    }

    fn lay_the_day(&self, laying: &mut Laying) {
        let day = &self.finished;
        let holds_any = day.count().is_some_and(|count| count > 0);
        let says_how_it_stands = day.failed().is_some() || day.is_being_read();
        let says_anything = says_how_it_stands || day.count().is_some();
        let section = Section::Finished;
        let above_the_rows = [
            says_anything.then_some(Line::DayHead),
            holds_any.then_some(Line::Day),
            says_how_it_stands.then_some(Line::State(section)),
        ];
        laying.lines.extend(above_the_rows.into_iter().flatten());
        if !holds_any {
            return;
        }
        let shown = day.shown_rows();
        for (row, time) in &shown {
            laying.task(section, row, *time);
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
        let sections = self.sections.iter().filter(|(word, _)| self.is_open(*word));
        let sections = sections.map(|(word, listing)| (Section::Of(*word), listing));
        let came = sections.chain(found).flat_map(|(section, listing)| {
            let turns = listing.turns(cx).into_iter();
            turns.map(move |(task, turn)| (Key::Task(section, task), turn))
        });
        came.collect()
    }
}
