//! The sidebar's rows as one state machine: what the store holds, what each opening the host
//! tells, each notice and each program's titles add to it or end, and the order the rows show in.
//! The view hands it the host's events and writes what it answers.
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

use view::methods::{ListRow, SlotNotice, SlotNotices, SlotShowing, SlotWindows};

pub(crate) const OPEN: &str = "open/";
pub(crate) const PUSHED: &str = "pushed/";

/// One row the user has: an item they opened, or one a notice pushed to them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, Serialize, Deserialize)]
pub(crate) struct OpenItem {
    pub(crate) program: String,
    pub(crate) item: String,
    pub(crate) title: String,
    pub(crate) place: u64,
    pub(crate) favourite: bool,
    pub(crate) pushed: bool,
}

impl OpenItem {
    pub(crate) fn shown_title(&self) -> String {
        match self.title.is_empty() {
            true => self.item.clone(),
            false => self.title.clone(),
        }
    }
}

pub(crate) fn open_key(program: &str, item: &str) -> String {
    format!("{OPEN}{}.{}", hex(program), hex(item))
}

pub(crate) fn pushed_key(program: &str, item: &str) -> String {
    format!("{PUSHED}{}.{}", hex(program), hex(item))
}

fn hex(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

/// The rows and the newest post handled for each pushed item, as the store holds them.
#[derive(Default)]
pub(crate) struct Rows {
    pub(crate) open: BTreeMap<String, OpenItem>,
    pub(crate) handled: BTreeMap<String, u64>,
}

/// What one update asks the store to keep and to drop.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Writes {
    pub(crate) open: Vec<(String, OpenItem)>,
    pub(crate) handled: Vec<(String, u64)>,
    pub(crate) dropped: Vec<String>,
}

impl Writes {
    pub(crate) fn is_empty(&self) -> bool {
        self.open.is_empty() & self.handled.is_empty() & self.dropped.is_empty()
    }
}

impl Rows {
    fn next_place(&self) -> u64 {
        self.open
            .values()
            .map(|item| item.place + 1)
            .max()
            .unwrap_or(0)
    }

    pub(crate) fn opened(&self, opened: &SlotShowing) -> Writes {
        let mut writes = Writes::default();
        if opened.item.is_empty() {
            return writes;
        }
        let key = open_key(&opened.program, &opened.item);
        let taken_over = self.taken_over_by(opened);
        match (self.open.get(&key), opened.retitled) {
            (Some(item), retitled) => {
                let title = match opened.title.is_empty() {
                    true => item.title.clone(),
                    false => opened.title.clone(),
                };
                let seen = OpenItem {
                    pushed: item.pushed & retitled,
                    title,
                    ..item.clone()
                };
                if seen != *item {
                    writes.open.push((key, seen));
                }
            }
            (None, true) => {}
            (None, false) => {
                let place = match &taken_over {
                    Some((_, frame)) => frame.place,
                    None => self.next_place(),
                };
                let item = OpenItem {
                    program: opened.program.clone(),
                    item: opened.item.clone(),
                    title: opened.title.clone(),
                    place,
                    favourite: false,
                    pushed: false,
                };
                writes.open.push((key, item));
            }
        }
        writes.dropped.extend(taken_over.map(|(key, _)| key));
        writes
    }

    fn taken_over_by(&self, opened: &SlotShowing) -> Option<(String, &OpenItem)> {
        let turned_from_another_item =
            !opened.retitled & !opened.before.is_empty() & (opened.before != opened.item);
        if !turned_from_another_item {
            return None;
        }
        let key = open_key(&opened.program, &opened.before);
        let frame = self.open.get(&key).filter(|frame| !frame.favourite)?;
        Some((key, frame))
    }

    pub(crate) fn ended(&self, program: &str, items: &[String]) -> Writes {
        let mut writes = Writes::default();
        for item in items {
            let key = open_key(program, item);
            let is_an_unstarred_row = (self.open.get(&key)).is_some_and(|item| !item.favourite);
            if is_an_unstarred_row {
                writes.dropped.push(key);
            }
        }
        writes
    }

    pub(crate) fn titled(&self, program: &str, told: &[ListRow]) -> Writes {
        let mut writes = Writes::default();
        for row in told {
            let key = open_key(program, &row.item);
            let Some(item) = self.open.get(&key) else {
                continue;
            };
            if item.title != row.title {
                let titled = OpenItem {
                    title: row.title.clone(),
                    ..item.clone()
                };
                writes.open.push((key, titled));
            }
        }
        writes
    }

    pub(crate) fn notices_moved(&self, windows: &SlotWindows, notices: &SlotNotices) -> Writes {
        let mut writes = Writes::default();
        if filer(windows) != Some(windows.here) {
            return writes;
        }
        let attended = front(windows);
        let mut newest: BTreeMap<String, &SlotNotice> = BTreeMap::new();
        for row in notices.rows.iter().filter(|row| !row.item.is_empty()) {
            let key = pushed_key(&row.program, &row.item);
            let newer = newest.get(&key).is_none_or(|kept| row.posted > kept.posted);
            if newer {
                newest.insert(key, row);
            }
        }
        let mut place = self.next_place();
        for (key, row) in &newest {
            let is_a_new_push = (self.handled.get(key)).is_none_or(|handled| row.posted > *handled);
            if !is_a_new_push {
                continue;
            }
            writes.handled.push((key.clone(), row.posted));
            let open = open_key(&row.program, &row.item);
            if attended.as_ref() == Some(&open) {
                continue;
            }
            let pushed = match self.open.get(&open) {
                Some(item) if item.pushed => continue,
                Some(item) => OpenItem {
                    pushed: true,
                    ..item.clone()
                },
                None => {
                    let item = OpenItem {
                        program: row.program.clone(),
                        item: row.item.clone(),
                        title: row.title.clone(),
                        place,
                        favourite: false,
                        pushed: true,
                    };
                    place += 1;
                    item
                }
            };
            writes.open.push((open, pushed));
        }
        let looked_at = attended.and_then(|key| Some((self.open.get(&key)?, key)));
        if let Some((item, key)) = looked_at.filter(|(item, _)| item.pushed) {
            let seen = OpenItem {
                pushed: false,
                ..item.clone()
            };
            writes.open.push((key, seen));
        }
        writes.dropped = self
            .handled
            .keys()
            .filter(|key| !newest.contains_key(*key))
            .cloned()
            .collect();
        writes
    }

    pub(crate) fn starred(&self, key: &str) -> Writes {
        let Some(item) = self.open.get(key) else {
            return Writes::default();
        };
        let flipped = OpenItem {
            favourite: !item.favourite,
            ..item.clone()
        };
        Writes {
            open: vec![(key.to_owned(), flipped)],
            ..Writes::default()
        }
    }

    pub(crate) fn removed(&self, key: &str) -> Writes {
        Writes {
            dropped: vec![key.to_owned()],
            ..Writes::default()
        }
    }

    pub(crate) fn shares_a_section(&self, key: &str, other: &str) -> bool {
        let (Some(held), Some(under)) = (self.open.get(key), self.open.get(other)) else {
            return false;
        };
        (key != other) & (held.favourite == under.favourite)
    }

    pub(crate) fn placed(&self, key: &str, onto: &str) -> Writes {
        let mut writes = Writes::default();
        if !self.shares_a_section(key, onto) {
            return writes;
        }
        let favourite = self.open[key].favourite;
        let section: Vec<(&String, &OpenItem)> = (self.shown().into_iter())
            .filter(|(_, item)| item.favourite == favourite)
            .collect();
        let places: Vec<u64> = section.iter().map(|(_, item)| item.place).collect();
        let mut keys: Vec<&String> = section.iter().map(|(key, _)| *key).collect();
        let from = keys.iter().position(|held| held.as_str() == key);
        let to = keys.iter().position(|held| held.as_str() == onto);
        let (Some(from), Some(to)) = (from, to) else {
            return writes;
        };
        let held = keys.remove(from);
        keys.insert(to, held);
        let mut lowest_free: Option<u64> = None;
        for (key, kept) in keys.into_iter().zip(places) {
            let place = lowest_free.map_or(kept, |lowest_free| kept.max(lowest_free));
            lowest_free = Some(place + 1);
            let item = &self.open[key.as_str()];
            if item.place != place {
                let moved = OpenItem {
                    place,
                    ..item.clone()
                };
                writes.open.push((key.clone(), moved));
            }
        }
        writes
    }

    pub(crate) fn apply(&mut self, writes: &Writes) {
        for (key, item) in &writes.open {
            self.open.insert(key.clone(), item.clone());
        }
        for (key, posted) in &writes.handled {
            self.handled.insert(key.clone(), *posted);
        }
        for key in &writes.dropped {
            self.open.remove(key);
            self.handled.remove(key);
        }
    }

    pub(crate) fn kept(&mut self, key: &str, open: Option<OpenItem>, handled: Option<u64>) {
        match open {
            Some(item) => self.open.insert(key.to_owned(), item),
            None => self.open.remove(key),
        };
        match handled {
            Some(posted) => self.handled.insert(key.to_owned(), posted),
            None => self.handled.remove(key),
        };
    }

    pub(crate) fn shown(&self) -> Vec<(&String, &OpenItem)> {
        let mut shown: Vec<_> = self.open.iter().collect();
        shown.sort_by(|(left_key, left), (right_key, right)| {
            right
                .favourite
                .cmp(&left.favourite)
                .then(left.place.cmp(&right.place))
                .then(left_key.cmp(right_key))
        });
        shown
    }
}

pub(crate) fn front(windows: &SlotWindows) -> Option<String> {
    let front = windows.front?;
    let window = windows
        .windows
        .iter()
        .find(|window| window.window == front)?;
    let pane = window.panes.get(window.front_pane as usize)?;
    Some(open_key(&pane.program, &pane.item))
}

fn filer(windows: &SlotWindows) -> Option<u32> {
    let numbers = windows.windows.iter().map(|window| window.window);
    let front = windows
        .front
        .filter(|front| numbers.clone().any(|window| window == *front));
    front.or_else(|| numbers.min())
}
