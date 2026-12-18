//! Desk's rows as one state machine: what the store holds, what each opening, notice, arrival in
//! the workspace, program's titles, endings and items, star, clear and placing by hand do to them,
//! and the order they show in. The view hands it the host's events and writes what it answers.
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

use view::methods::{
    ItemOf, ListRow, SlotItem, SlotShowing, SlotUnread, SlotUnreadItem, SlotWindows,
};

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

fn pushed_of(key: &str) -> Option<(String, String)> {
    let (program, item) = key.strip_prefix(PUSHED)?.split_once('.')?;
    Some((unhex(program)?, unhex(item)?))
}

fn unhex(text: &str) -> Option<String> {
    let pairs = (0..text.len()).step_by(2).map(|at| {
        let pair = text.get(at..at + 2)?;
        u8::from_str_radix(pair, 16).ok()
    });
    String::from_utf8(pairs.collect::<Option<Vec<u8>>>()?).ok()
}

/// The rows and the newest unread post each address was listed for, as the store holds them, the
/// last workspace arrival taken in, what the centre holds unread (`slot.unread`) with the rows it
/// dots, the item each program's notifier told an address belongs to (`slot.items_of`), the id
/// each program renamed since runs under now, as the programs role's `Renames` say, and whether
/// those were heard since Desk last asked for them.
#[derive(Default)]
pub(crate) struct Rows {
    pub(crate) open: BTreeMap<String, OpenItem>,
    pub(crate) unread: BTreeSet<String>,
    pub(crate) handled: BTreeMap<String, u64>,
    pub(crate) arrived: Option<u64>,
    pub(crate) listed_unread: Vec<SlotUnreadItem>,
    pub(crate) itemed: BTreeSet<String>,
    pub(crate) told: BTreeMap<(String, String), String>,
    pub(crate) names: BTreeMap<String, String>,
    pub(crate) heard_renames: bool,
}

/// Where an address of a program belongs, as that program's notifier told it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Belongs {
    /// To this item, which the notifier names as an item of its own.
    To(String),
    /// To none of the program's items.
    Nowhere,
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

    pub(crate) fn current(&self, program: &str) -> String {
        self.names
            .get(program)
            .map_or(program, String::as_str)
            .to_owned()
    }

    pub(crate) fn key(&self, program: &str, item: &str) -> String {
        open_key(&self.current(program), item)
    }

    pub(crate) fn renames_heard(&mut self, names: BTreeMap<String, String>) {
        self.names = names;
        self.heard_renames = true;
        self.mark_unread();
    }

    pub(crate) fn front(&self, windows: &SlotWindows) -> Option<String> {
        let front = windows.front?;
        let window = windows
            .windows
            .iter()
            .find(|window| window.window == front)?;
        let pane = window.panes.get(window.front_pane as usize)?;
        Some(self.key(&pane.program, &pane.item))
    }

    pub(crate) fn opened(&self, opened: &SlotShowing) -> Writes {
        self.showed(opened, true)
    }

    pub(crate) fn looked(&self, opened: &SlotShowing) -> Writes {
        self.showed(opened, false)
    }

    pub(crate) fn raised(&self, program: &str, item: &str, title: &str) -> Writes {
        let program = self.current(program);
        let key = open_key(&program, item);
        if self.open.contains_key(&key) {
            return Writes::default();
        }
        let row = OpenItem {
            program,
            item: item.to_owned(),
            title: title.to_owned(),
            place: self.next_place(),
            favourite: false,
            pushed: false,
        };
        Writes {
            open: vec![(key, row)],
            ..Writes::default()
        }
    }

    fn showed(&self, opened: &SlotShowing, adds: bool) -> Writes {
        let mut writes = Writes::default();
        if opened.item.is_empty() {
            return writes;
        }
        let program = self.current(&opened.program);
        let key = open_key(&program, &opened.item);
        let taken_over = self.taken_over_by(opened).filter(|_| adds);
        match (self.open.get(&key), opened.retitled | !adds) {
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
                    program,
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
        let key = self.key(&opened.program, &opened.before);
        let frame = self.open.get(&key).filter(|frame| !frame.favourite)?;
        Some((key, frame))
    }

    pub(crate) fn ended(&self, program: &str, items: &[String]) -> Writes {
        let mut writes = Writes::default();
        for item in items {
            let key = self.key(program, item);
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
            let key = self.key(program, &row.item);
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
        self.listed_unread = (unread.items.iter())
            .filter(|row| !row.item.is_empty())
            .cloned()
            .collect();
        self.mark_unread();
    }

    pub(crate) fn heard_itemed(&mut self, programs: Vec<String>) {
        self.itemed = programs.into_iter().collect();
        self.mark_unread();
    }

    pub(crate) fn items_told(&mut self, program: &str, told: &[ItemOf]) {
        let program = self.current(program);
        for row in told {
            let address = (program.clone(), row.address.clone());
            self.told.insert(address, row.item.clone());
        }
        self.mark_unread();
    }

    fn mark_unread(&mut self) {
        self.unread = (self.listed_unread.iter())
            .filter(|row| row.unread > 0)
            .filter_map(|row| {
                let program = self.current(&row.program);
                match self.belongs(&program, &row.item)? {
                    Belongs::To(item) => Some(open_key(&program, &item)),
                    Belongs::Nowhere => None,
                }
            })
            .collect();
    }

    pub(crate) fn belongs(&self, program: &str, address: &str) -> Option<Belongs> {
        if !self.itemed.contains(program) {
            return Some(Belongs::To(address.to_owned()));
        }
        let told = |address: &str| self.told.get(&(program.to_owned(), address.to_owned()));
        let item = told(address)?;
        if item.is_empty() {
            return Some(Belongs::Nowhere);
        }
        let named_as_its_own_item = told(item) == Some(item);
        named_as_its_own_item.then(|| Belongs::To(item.clone()))
    }

    pub(crate) fn addresses_to_judge(&self) -> BTreeMap<String, BTreeSet<String>> {
        let stored = self.open.values().map(|row| (&row.program, &row.item));
        let listed = (self.listed_unread.iter()).map(|row| (&row.program, &row.item));
        let mut asked: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (program, address) in stored.chain(listed) {
            let program = self.current(program);
            if !self.itemed.contains(&program) {
                continue;
            }
            let told = self.told.get(&(program.clone(), address.clone()));
            let of_program = asked.entry(program).or_default();
            of_program.insert(address.clone());
            if let Some(item) = told.filter(|item| !item.is_empty()) {
                of_program.insert(item.clone());
            }
        }
        asked
    }

    pub(crate) fn keep_told(&mut self, asked: &BTreeMap<String, BTreeSet<String>>) {
        self.told.retain(|(program, address), _| {
            (asked.get(program)).is_some_and(|addresses| addresses.contains(address))
        });
    }

    pub(crate) fn folded(&self) -> Writes {
        let mut writes = Writes::default();
        let mut taken: BTreeMap<String, OpenItem> = BTreeMap::new();
        for (key, row) in &self.open {
            let program = self.current(&row.program);
            let item = match self.belongs(&program, &row.item) {
                None => continue,
                Some(Belongs::Nowhere) => {
                    writes.dropped.push(key.clone());
                    continue;
                }
                Some(Belongs::To(item)) => item,
            };
            let onto = open_key(&program, &item);
            if onto == *key {
                continue;
            }
            let held = taken.get(&onto).or_else(|| self.open.get(&onto));
            let merged = match held {
                Some(held) => OpenItem {
                    favourite: held.favourite | row.favourite,
                    place: held.place.min(row.place),
                    ..held.clone()
                },
                None => OpenItem {
                    program,
                    item,
                    ..row.clone()
                },
            };
            taken.insert(onto, merged);
            writes.dropped.push(key.clone());
        }
        let marks = self.handled.iter().filter(|_| self.heard_renames);
        for (key, posted) in marks {
            let Some((program, item)) = pushed_of(key) else {
                continue;
            };
            let moved = pushed_key(&self.current(&program), &item);
            if moved == *key {
                continue;
            }
            if !self.handled.contains_key(&moved) {
                writes.handled.push((moved, *posted));
            }
            writes.dropped.push(key.clone());
        }
        writes.open = (taken.into_iter())
            .filter(|(key, row)| self.open.get(key) != Some(row))
            .collect();
        writes
    }

    pub(crate) fn is_unread(&self, program: &str, item: &str) -> bool {
        self.unread.contains(&self.key(program, item))
    }

    pub(crate) fn unread_held(&self, program: &str, item: &str) -> Vec<SlotItem> {
        let key = self.key(program, item);
        let held_here = |row: &&SlotUnreadItem| {
            let program = self.current(&row.program);
            match self.belongs(&program, &row.item) {
                Some(Belongs::To(item)) => open_key(&program, &item) == key,
                _ => false,
            }
        };
        (self.listed_unread.iter())
            .filter(|row| row.unread > 0)
            .filter(held_here)
            .map(|row| SlotItem {
                program: row.program.clone(),
                item: row.item.clone(),
            })
            .collect()
    }

    pub(crate) fn settled(&self, windows: &SlotWindows, unread: Option<&SlotUnread>) -> Writes {
        match (unread, self.heard_renames) {
            (Some(unread), true) => self.unread_moved(windows, unread),
            _ => Writes::default(),
        }
    }

    pub(crate) fn unread_moved(&self, windows: &SlotWindows, unread: &SlotUnread) -> Writes {
        let mut writes = Writes::default();
        if filer(windows) != Some(windows.here) {
            return writes;
        }
        let items = unread.items.iter().filter(|row| !row.item.is_empty());
        let listed: BTreeMap<String, (String, &SlotUnreadItem)> = items
            .map(|row| {
                let program = self.current(&row.program);
                (pushed_key(&program, &row.item), (program, row))
            })
            .collect();
        let mut place = self.next_place();
        for (key, (program, row)) in &listed {
            let is_a_new_post = (self.handled.get(key)).is_none_or(|handled| row.posted > *handled);
            if !is_a_new_post {
                continue;
            }
            let Some(belongs) = self.belongs(program, &row.item) else {
                continue;
            };
            writes.handled.push((key.clone(), row.posted));
            let Belongs::To(item) = belongs else {
                continue;
            };
            let open = open_key(program, &item);
            let held =
                self.open.contains_key(&open) | writes.open.iter().any(|(at, _)| *at == open);
            if held {
                continue;
            }
            let item = OpenItem {
                program: program.clone(),
                item,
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
            let program = self.current(&program);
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
        let program = self.current(program);
        let key = open_key(&program, item);
        let starred = match self.open.get(&key) {
            Some(row) => OpenItem {
                favourite: !row.favourite,
                ..row.clone()
            },
            None => OpenItem {
                program,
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
        (self.open.get(&self.key(program, item))).is_some_and(|row| row.favourite)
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

pub(crate) fn filer(windows: &SlotWindows) -> Option<u32> {
    let numbers = windows.windows.iter().map(|window| window.window);
    let front = windows
        .front
        .filter(|front| numbers.clone().any(|window| window == *front));
    front.or_else(|| numbers.min())
}
