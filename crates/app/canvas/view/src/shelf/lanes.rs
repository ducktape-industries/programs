//! A list of the shelf in lanes, one under the other: one line in each, or as many cards beside each
//! other as there is room for. And which line of it the keys are on.
use std::ops::Range;
use std::rc::Rc;

use view::{ListAlignment, ListOffset, ListState, px};

use super::folders::{Line, Listed};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Recent,
    Folders,
    /// What has no head.
    Whole,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lane {
    Head(Part),
    /// The lines that stand in it, by their places among all.
    Lines(Range<usize>),
}

/// A row by its path, a lane of cards by its place in the gallery.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Head(Part),
    Line(Part, String),
    Lines(usize),
}

/// Where the keys are: on a line, or on what came in its place.
#[derive(Default)]
struct Stand {
    on: Option<String>,
    place: usize,
    is_by_keys: bool,
    is_sought: bool,
}

pub struct Lanes {
    columns: usize,
    lines: Vec<Line>,
    lanes: Vec<Lane>,
    keys: Vec<Key>,
    stand: Stand,
    seen: Range<usize>,
    pub drawn: ListState,
}

impl Default for Lanes {
    fn default() -> Lanes {
        Lanes {
            columns: 1,
            lines: Vec::new(),
            lanes: Vec::new(),
            keys: Vec::new(),
            stand: Stand::default(),
            seen: 0..0,
            drawn: ListState::new(0, ListAlignment::Top, px(0.)),
        }
    }
}

impl Lanes {
    pub fn lay(&mut self, parts: Vec<(Part, Vec<Line>)>, columns: usize) {
        let first_in_sight = self.first_in_sight();
        let (mut lanes, mut keys, mut laid) = (Vec::new(), Vec::new(), Vec::new());
        for (part, lines) in parts {
            if (part != Part::Whole) & !lines.is_empty() {
                lanes.push(Lane::Head(part));
                keys.push(Key::Head(part));
            }
            for lane in lines.chunks(columns) {
                keys.push(match columns {
                    1 => Key::Line(part, lane[0].path().to_owned()),
                    _ => Key::Lines(lanes.len()),
                });
                lanes.push(Lane::Lines(laid.len()..laid.len() + lane.len()));
                laid.extend_from_slice(lane);
            }
        }
        let is_as_wide = std::mem::replace(&mut self.columns, columns) == columns;
        match is_as_wide {
            true => self.drawn.follow_from_top(&self.keys, &keys),
            false => self.drawn.reset(keys.len()),
        };
        (self.lines, self.lanes, self.keys) = (laid, lanes, keys);
        if !is_as_wide {
            self.begins_with(first_in_sight);
        }
        self.finds_its_stand();
    }

    pub fn start_over(&mut self) {
        self.keys.clear();
        self.lanes.clear();
        self.drawn.reset(0);
        self.seen = 0..self.seen.len();
        if !self.stand.is_sought {
            self.stand.on = None;
            self.stand.place = 0;
        }
    }

    fn first_in_sight(&self) -> Option<String> {
        let top = self.drawn.logical_scroll_top();
        let is_moved = (top.item_ix > 0) | (top.offset_in_item > px(0.));
        let lanes = self.lanes.get(top.item_ix..).filter(|_| is_moved)?;
        let lines = lanes.iter().find_map(|lane| match lane {
            Lane::Head(_) => None,
            Lane::Lines(lines) => Some(lines.start),
        });
        Some(self.lines[lines?].path().to_owned())
    }

    fn begins_with(&self, path: Option<String>) {
        let place = path.and_then(|path| self.place_of(&path));
        if let Some(lane) = place.and_then(|place| self.lane_of(place)) {
            self.drawn.scroll_to(ListOffset {
                item_ix: lane,
                offset_in_item: px(0.),
            });
        }
    }

    fn finds_its_stand(&mut self) {
        if !self.holds_its_stand() {
            let last = self.lines.len().saturating_sub(1);
            let found = self
                .stand
                .on
                .as_deref()
                .and_then(|path| self.place_of(path));
            self.stand.place = found.unwrap_or(self.stand.place.min(last));
        }
        if !self.lines.is_empty() & std::mem::take(&mut self.stand.is_sought) {
            self.reveal(self.stand.place);
        }
    }

    fn holds_its_stand(&self) -> bool {
        let there = self.lines.get(self.stand.place).map(Line::path);
        there.is_some() & (there == self.stand.on.as_deref())
    }

    pub fn has_its_stand(&self) -> bool {
        let on = self.stand.on.as_deref();
        on.is_some_and(|path| self.place_of(path).is_some())
    }

    fn place_of(&self, path: &str) -> Option<usize> {
        self.lines.iter().position(|line| line.path() == path)
    }

    fn lane_of(&self, place: usize) -> Option<usize> {
        let holds = |lane: &Lane| matches!(lane, Lane::Lines(lines) if lines.contains(&place));
        self.lanes.iter().position(holds)
    }

    pub fn lane(&self, at: usize) -> Option<&Lane> {
        self.lanes.get(at)
    }

    pub fn line(&self, place: usize) -> Option<&Line> {
        self.lines.get(place)
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn count(&self) -> usize {
        self.lines.len()
    }

    pub fn stands_at(&self) -> usize {
        self.stand.place
    }

    pub fn is_lit(&self, place: usize) -> bool {
        self.stand.is_by_keys & (self.stand.place == place)
    }

    pub fn stand_on(&mut self, path: String) {
        self.stand.on = Some(path);
        self.stand.is_sought = true;
    }

    pub fn pressed(&mut self, place: usize, is_by_keys: bool) {
        self.stand.place = place;
        self.stand.on = self.lines.get(place).map(|line| line.path().to_owned());
        self.stand.is_by_keys = is_by_keys;
    }

    pub fn walk_to(&mut self, place: usize) {
        self.pressed(place, true);
        self.reveal(place);
    }

    pub fn is_walked(&mut self) {
        self.stand.is_by_keys = true;
    }

    fn reveal(&self, place: usize) {
        let Some(lane) = self.lane_of(place) else {
            return;
        };
        let is_under_the_first_head = matches!(self.lanes[..lane], [Lane::Head(_)]);
        self.drawn
            .scroll_to_reveal_item(match is_under_the_first_head {
                true => 0,
                false => lane,
            });
    }

    pub fn sees(&mut self, lanes: Range<usize>) -> bool {
        let is_news = self.seen != lanes;
        self.seen = lanes;
        is_news
    }

    pub fn in_sight(&self) -> Vec<Rc<Listed>> {
        let end = self.seen.end.min(self.lanes.len());
        let lanes = self.lanes.get(self.seen.start..end).unwrap_or_default();
        let places = lanes.iter().flat_map(|lane| match lane {
            Lane::Head(_) => 0..0,
            Lane::Lines(lines) => lines.clone(),
        });
        places
            .filter_map(|place| self.lines[place].canvas().cloned())
            .collect()
    }
}

#[cfg(test)]
mod tests;
