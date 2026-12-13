//! Desk's rows as one state machine: what the store holds, what each opening, notice, arrival in
//! the workspace, program's titles and endings, star, clear and placing by hand do to them, and the
//! order they show in. The view hands it the host's events and writes what it answers.
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

use view::methods::{ListRow, SlotShowing, SlotUnread, SlotWindows};

use crate::workspace;

pub(crate) const OPEN: &str = "open/";
pub(crate) const PUSHED: &str = "pushed/";
pub(crate) const ARRIVED: &str = "arrived";
pub(crate) const RETIRED: [&str; 2] = ["group/", "in/"];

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

/// What the store holds at one key, as a change to it reads back.
pub(crate) enum Kept {
    Open(Option<OpenItem>),
    Handled(Option<u64>),
    Arrived(Option<u64>),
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

/// The rows and the newest unread post each item was listed for, as the store holds them by their
/// row's key, the rows whose item the notification centre holds unread notices about
/// (`slot.unread`), and the last workspace arrival Desk has taken in.
#[derive(Default)]
pub(crate) struct Rows {
    pub(crate) open: BTreeMap<String, OpenItem>,
    pub(crate) unread: BTreeSet<String>,
    pub(crate) handled: BTreeMap<String, u64>,
    pub(crate) arrived: Option<u64>,
}

/// What one update asks the store to keep and to drop; `dropped` names store keys.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Writes {
    pub(crate) open: Vec<(String, OpenItem)>,
    pub(crate) handled: Vec<(String, u64)>,
    pub(crate) dropped: Vec<String>,
    pub(crate) arrived: Option<u64>,
}

impl Writes {
    pub(crate) fn is_empty(&self) -> bool {
        self.open.is_empty()
            & self.handled.is_empty()
            & self.dropped.is_empty()
            & self.arrived.is_none()
    }

    fn extend(&mut self, more: Writes) {
        self.open.extend(more.open);
        self.handled.extend(more.handled);
        self.dropped.extend(more.dropped);
        self.arrived = more.arrived.or(self.arrived);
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
            (Some(item), _) => {
                let title = match opened.title.is_empty() {
                    true => item.title.clone(),
                    false => opened.title.clone(),
                };
                let seen = OpenItem {
                    title,
                    ..item.clone()
                };
                if seen != *item {
                    writes.open.push((key.clone(), seen));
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
        if let Some((before, _)) = taken_over {
            writes.dropped.push(before);
        }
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
                writes.extend(self.removed(&key));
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

    pub(crate) fn heard_unread(&mut self, unread: &SlotUnread) {
        self.unread = (unread.items.iter())
            .filter(|row| row.unread > 0)
            .map(|row| open_key(&row.program, &row.item))
            .collect();
    }

    pub(crate) fn is_unread(&self, program: &str, item: &str) -> bool {
        self.unread.contains(&open_key(program, item))
    }

    pub(crate) fn settled(&self, windows: &SlotWindows, unread: Option<&SlotUnread>) -> Writes {
        match unread {
            Some(unread) => self.unread_moved(windows, unread),
            None => Writes::default(),
        }
    }

    pub(crate) fn unread_moved(&self, windows: &SlotWindows, unread: &SlotUnread) -> Writes {
        let mut writes = Writes::default();
        if filer(windows) != Some(windows.here) {
            return writes;
        }
        let items = unread.items.iter().filter(|row| !row.item.is_empty());
        let listed: BTreeMap<String, _> = items
            .map(|row| (pushed_key(&row.program, &row.item), row))
            .collect();
        let mut place = self.next_place();
        for (key, row) in &listed {
            let is_a_new_post = (self.handled.get(key)).is_none_or(|handled| row.posted > *handled);
            if !is_a_new_post {
                continue;
            }
            writes.handled.push((key.clone(), row.posted));
            let open = open_key(&row.program, &row.item);
            if self.open.contains_key(&open) {
                continue;
            }
            let item = OpenItem {
                program: row.program.clone(),
                item: row.item.clone(),
                title: row.title.clone(),
                place,
                favourite: false,
                pushed: false,
            };
            place += 1;
            writes.open.push((open, item));
        }
        writes.dropped = self
            .handled
            .keys()
            .filter(|key| !listed.contains_key(*key))
            .cloned()
            .collect();
        writes
    }

    pub(crate) fn admitted(&self, windows: &SlotWindows, page: &hierarchy::Arrivals) -> Writes {
        let mut writes = Writes::default();
        if filer(windows) != Some(windows.here) {
            return writes;
        }
        let Some(point) = self.arrived else {
            writes.arrived = Some(page.last);
            return writes;
        };
        let fresh: Vec<&hierarchy::Arrival> = (page.arrived.iter())
            .filter(|arrival| arrival.number > point)
            .collect();
        let reached = match (page.arrived.is_empty(), fresh.last()) {
            (true, _) => page.last.max(point),
            (false, Some(arrival)) => arrival.number,
            (false, None) => point,
        };
        let mut place = self.next_place();
        for arrival in fresh {
            let Some((program, item)) = workspace::resource(&arrival.address) else {
                continue;
            };
            let key = open_key(&program, &item);
            let held = self.open.contains_key(&key) | writes.open.iter().any(|(at, _)| *at == key);
            if held {
                continue;
            }
            let row = OpenItem {
                program,
                item,
                title: String::new(),
                place,
                favourite: false,
                pushed: false,
            };
            place += 1;
            writes.open.push((key, row));
        }
        if reached != point {
            writes.arrived = Some(reached);
        }
        writes
    }

    pub(crate) fn starred(&self, program: &str, item: &str, title: &str) -> Writes {
        let key = open_key(program, item);
        let starred = match self.open.get(&key) {
            Some(row) => OpenItem {
                favourite: !row.favourite,
                ..row.clone()
            },
            None => OpenItem {
                program: program.to_owned(),
                item: item.to_owned(),
                title: title.to_owned(),
                place: self.next_place(),
                favourite: true,
                pushed: false,
            },
        };
        Writes {
            open: vec![(key, starred)],
            ..Writes::default()
        }
    }

    pub(crate) fn is_starred(&self, program: &str, item: &str) -> bool {
        (self.open.get(&open_key(program, item))).is_some_and(|row| row.favourite)
    }

    pub(crate) fn cleared(&self) -> Writes {
        Writes {
            dropped: (self.open.iter())
                .filter(|(_, item)| !item.favourite)
                .map(|(key, _)| key.clone())
                .collect(),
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
            self.forget(key);
        }
        if writes.arrived.is_some() {
            self.arrived = writes.arrived;
        }
    }

    fn forget(&mut self, key: &str) {
        self.open.remove(key);
        self.handled.remove(key);
    }

    pub(crate) fn kept(&mut self, key: &str, kept: Kept) {
        match kept {
            Kept::Open(Some(item)) => {
                self.open.insert(key.to_owned(), item);
            }
            Kept::Handled(Some(posted)) => {
                self.handled.insert(key.to_owned(), posted);
            }
            Kept::Arrived(point) => self.arrived = point,
            Kept::Open(None) | Kept::Handled(None) => self.forget(key),
        }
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

pub(crate) fn filer(windows: &SlotWindows) -> Option<u32> {
    let numbers = windows.windows.iter().map(|window| window.window);
    let front = windows
        .front
        .filter(|front| numbers.clone().any(|window| window == *front));
    front.or_else(|| numbers.min())
}
