//! The sidebar's rows and groups as one state machine: what the store holds, what each opening the
//! host tells, each notice, each program's titles and endings and each placing by hand do to it,
//! and the order the rows show in. The view hands it the host's events and writes what it answers.
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};

use view::methods::{ListRow, SlotNotice, SlotNotices, SlotShowing, SlotWindows};

pub(crate) const OPEN: &str = "open/";
pub(crate) const PUSHED: &str = "pushed/";
pub(crate) const GROUP: &str = "group/";
pub(crate) const IN: &str = "in/";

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

/// A group the user made: its name, the group it sits in (none at the top) and its place there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Group {
    pub(crate) name: String,
    pub(crate) parent: Option<u64>,
    pub(crate) place: u64,
}

/// Where a row was put by hand: its group (none for Open, whatever group its title names) and its
/// place there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Placed {
    pub(crate) group: Option<u64>,
    pub(crate) place: u64,
}

/// What the store holds at one key, as a change to it reads back.
pub(crate) enum Kept {
    Open(Option<OpenItem>),
    Handled(Option<u64>),
    Group(Option<Group>),
    Placed(Option<Placed>),
}

/// The section a row shows in under Group: Starred, one group, or Open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Starred,
    Group(u64),
    Open,
}

/// Where a dragged row is let go: onto another row, taking its place, or onto a group's head, last
/// in that group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Onto {
    Row(String),
    Group(u64),
}

pub(crate) fn open_key(program: &str, item: &str) -> String {
    format!("{OPEN}{}.{}", hex(program), hex(item))
}

pub(crate) fn pushed_key(program: &str, item: &str) -> String {
    format!("{PUSHED}{}.{}", hex(program), hex(item))
}

pub(crate) fn group_key(id: u64) -> String {
    format!("{GROUP}{id}")
}

pub(crate) fn in_key(open: &str) -> String {
    format!("{IN}{}", open.strip_prefix(OPEN).unwrap_or(open))
}

fn group_id(id: &str) -> Option<u64> {
    id.parse().ok()
}

fn open_of_in(key: &str) -> Option<String> {
    key.strip_prefix(IN).map(|rest| format!("{OPEN}{rest}"))
}

fn hex(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

/// The rows, the newest post handled for each pushed item, the groups and the rows placed by hand,
/// as the store holds them: rows and placings by their row's `open/` key, groups by their id.
#[derive(Default)]
pub(crate) struct Rows {
    pub(crate) open: BTreeMap<String, OpenItem>,
    pub(crate) handled: BTreeMap<String, u64>,
    pub(crate) groups: BTreeMap<u64, Group>,
    pub(crate) placed: BTreeMap<String, Placed>,
}

/// What one update asks the store to keep and to drop; `dropped` names store keys.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Writes {
    pub(crate) open: Vec<(String, OpenItem)>,
    pub(crate) handled: Vec<(String, u64)>,
    pub(crate) groups: Vec<(u64, Group)>,
    pub(crate) placed: Vec<(String, Placed)>,
    pub(crate) dropped: Vec<String>,
}

impl Writes {
    pub(crate) fn is_empty(&self) -> bool {
        let keeps_nothing = self.open.is_empty() & self.handled.is_empty();
        let groups_nothing = self.groups.is_empty() & self.placed.is_empty();
        keeps_nothing & groups_nothing & self.dropped.is_empty()
    }

    fn extend(&mut self, more: Writes) {
        self.open.extend(more.open);
        self.handled.extend(more.handled);
        self.groups.extend(more.groups);
        self.placed.extend(more.placed);
        self.dropped.extend(more.dropped);
    }
}

/// The rows Group shows: the starred, each group's own rows by group id, and Open's, each in its
/// order.
pub(crate) struct Sections<'a> {
    pub(crate) starred: Vec<(&'a String, &'a OpenItem)>,
    pub(crate) grouped: BTreeMap<u64, Vec<(&'a String, &'a OpenItem)>>,
    pub(crate) lit: BTreeSet<u64>,
    pub(crate) open: Vec<(&'a String, &'a OpenItem)>,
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
                writes.open.push((key.clone(), item));
            }
        }
        if let Some((before, _)) = taken_over {
            if let Some(placed) = self.placed.get(&before) {
                writes.placed.push((key, placed.clone()));
                writes.dropped.push(in_key(&before));
            }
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
        let mut dropped = vec![key.to_owned()];
        dropped.extend(self.placed.contains_key(key).then(|| in_key(key)));
        Writes {
            dropped,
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

    pub(crate) fn section(&self, key: &str) -> Option<Section> {
        let item = self.open.get(key)?;
        if item.favourite {
            return Some(Section::Starred);
        }
        let by_hand = (self.placed.get(key))
            .map(|placed| placed.group.filter(|id| self.groups.contains_key(id)));
        let group = match by_hand {
            Some(group) => group,
            None => self.named_by(&item.shown_title()),
        };
        Some(group.map_or(Section::Open, Section::Group))
    }

    fn named_by(&self, title: &str) -> Option<u64> {
        let names_it = |group: &Group| {
            let rest = title.strip_prefix(group.name.as_str());
            rest.is_some_and(|rest| rest.starts_with('/'))
        };
        (self.groups.iter())
            .filter(|(_, group)| names_it(group))
            .max_by(|(left_id, left), (right_id, right)| {
                (left.name.len().cmp(&right.name.len())).then(right_id.cmp(left_id))
            })
            .map(|(id, _)| *id)
    }

    fn order(&self, key: &str, item: &OpenItem) -> u64 {
        self.placed
            .get(key)
            .map_or(item.place, |placed| placed.place)
    }

    pub(crate) fn sections(&self) -> Sections<'_> {
        let mut sections = Sections {
            starred: Vec::new(),
            grouped: BTreeMap::new(),
            lit: BTreeSet::new(),
            open: Vec::new(),
        };
        for (key, item) in &self.open {
            match self.section(key) {
                Some(Section::Starred) => sections.starred.push((key, item)),
                Some(Section::Group(id)) => {
                    if item.pushed {
                        self.light(id, &mut sections.lit);
                    }
                    sections.grouped.entry(id).or_default().push((key, item))
                }
                _ => sections.open.push((key, item)),
            }
        }
        sections
            .starred
            .sort_by_key(|(key, item)| (item.place, (*key).clone()));
        for rows in sections.grouped.values_mut() {
            self.in_order(rows);
        }
        self.in_order(&mut sections.open);
        sections
    }

    fn light(&self, id: u64, lit: &mut BTreeSet<u64>) {
        let mut next = Some(id);
        while let Some(id) = next.filter(|id| lit.insert(*id)) {
            next = self.groups.get(&id).and_then(|group| group.parent);
        }
    }

    fn in_order(&self, rows: &mut [(&String, &OpenItem)]) {
        rows.sort_by_key(|(key, item)| (self.order(key, item), (*key).clone()));
    }

    pub(crate) fn children(&self, parent: Option<u64>) -> Vec<(u64, &Group)> {
        let mut children: Vec<(u64, &Group)> = (self.groups.iter())
            .filter(|(_, group)| group.parent == parent)
            .map(|(id, group)| (*id, group))
            .collect();
        children.sort_by_key(|(id, group)| (group.place, *id));
        children
    }

    pub(crate) fn lands(&self, key: &str, onto: &Onto) -> bool {
        let Some(held) = self.open.get(key) else {
            return false;
        };
        match onto {
            Onto::Row(row) if row == key => false,
            Onto::Row(row) => match self.section(row) {
                Some(Section::Starred) => held.favourite,
                Some(_) => !held.favourite,
                None => false,
            },
            Onto::Group(id) => !held.favourite & self.groups.contains_key(id),
        }
    }

    pub(crate) fn placed_onto(&self, key: &str, onto: &Onto) -> Writes {
        if !self.lands(key, onto) {
            return Writes::default();
        }
        let (into, at) = match onto {
            Onto::Row(row) => match self.section(row) {
                Some(Section::Starred) => return self.placed(key, row),
                Some(section) => (section, Some(row.as_str())),
                None => return Writes::default(),
            },
            Onto::Group(id) => (Section::Group(*id), None),
        };
        let sections = self.sections();
        let members: Vec<&String> = match &into {
            Section::Group(id) => (sections.grouped.get(id).into_iter().flatten())
                .map(|(key, _)| *key)
                .collect(),
            _ => sections.open.iter().map(|(key, _)| *key).collect(),
        };
        let mut places: Vec<u64> = (members.iter())
            .map(|member| self.order(member, &self.open[member.as_str()]))
            .collect();
        let mut keys = members;
        let held = key.to_owned();
        match keys.iter().position(|member| member.as_str() == key) {
            Some(from) => {
                let to = at.and_then(|at| keys.iter().position(|member| member.as_str() == at));
                let to = to.unwrap_or(keys.len() - 1);
                let moved = keys.remove(from);
                keys.insert(to, moved);
            }
            None => {
                places.push(places.last().map_or(0, |last| last + 1));
                let to = at.and_then(|at| keys.iter().position(|member| member.as_str() == at));
                keys.insert(to.unwrap_or(keys.len()), &held);
            }
        }
        let mut writes = Writes::default();
        let mut lowest_free: Option<u64> = None;
        for (row, kept) in keys.into_iter().zip(places) {
            let place = lowest_free.map_or(kept, |lowest_free| kept.max(lowest_free));
            lowest_free = Some(place + 1);
            match row.as_str() == key {
                true => writes.extend(self.put(key, &into, place)),
                false => writes.extend(self.moved_to(row, place)),
            }
        }
        writes
    }

    fn put(&self, key: &str, into: &Section, place: u64) -> Writes {
        let mut writes = Writes::default();
        let item = &self.open[key];
        let group = match into {
            Section::Group(id) => Some(*id),
            _ => None,
        };
        let open_by_its_title = group.is_none() & self.named_by(&item.shown_title()).is_none();
        if !open_by_its_title {
            writes
                .placed
                .push((key.to_owned(), Placed { group, place }));
            return writes;
        }
        writes
            .dropped
            .extend(self.placed.contains_key(key).then(|| in_key(key)));
        if item.place != place {
            let moved = OpenItem {
                place,
                ..item.clone()
            };
            writes.open.push((key.to_owned(), moved));
        }
        writes
    }

    fn moved_to(&self, key: &str, place: u64) -> Writes {
        let mut writes = Writes::default();
        let item = &self.open[key];
        if self.order(key, item) == place {
            return writes;
        }
        match self.placed.get(key) {
            Some(placed) => {
                let moved = Placed {
                    place,
                    ..placed.clone()
                };
                writes.placed.push((key.to_owned(), moved));
            }
            None => {
                let moved = OpenItem {
                    place,
                    ..item.clone()
                };
                writes.open.push((key.to_owned(), moved));
            }
        }
        writes
    }

    pub(crate) fn made(&self, key: &str, group: u64) -> Writes {
        let mut writes = Writes::default();
        if !self.groups.contains_key(&group) {
            return writes;
        }
        let sections = self.sections();
        let members = sections.grouped.get(&group).into_iter().flatten();
        let end = (members.map(|(member, item)| self.order(member, item) + 1))
            .max()
            .unwrap_or(0);
        let placed = Placed {
            group: Some(group),
            place: end,
        };
        writes.placed.push((key.to_owned(), placed));
        writes
    }

    pub(crate) fn next_group(&self) -> u64 {
        (self.groups.last_key_value()).map_or(0, |(highest, _)| highest + 1)
    }

    pub(crate) fn grouped(&self, id: u64, name: &str, parent: Option<u64>) -> Writes {
        let place = (self.children(parent).into_iter())
            .map(|(_, group)| group.place + 1)
            .max()
            .unwrap_or(0);
        let group = Group {
            name: name.to_owned(),
            parent,
            place,
        };
        Writes {
            groups: vec![(id, group)],
            ..Writes::default()
        }
    }

    pub(crate) fn renamed(&self, id: u64, name: &str) -> Writes {
        let name = name.trim();
        let held = (self.groups.get(&id)).filter(|group| !name.is_empty() & (group.name != name));
        let Some(group) = held else {
            return Writes::default();
        };
        let named = Group {
            name: name.to_owned(),
            ..group.clone()
        };
        Writes {
            groups: vec![(id, named)],
            ..Writes::default()
        }
    }

    pub(crate) fn ungrouped(&self, id: u64) -> Writes {
        let mut writes = Writes::default();
        let Some(gone) = self.groups.get(&id) else {
            return writes;
        };
        writes.dropped.push(group_key(id));
        for (child, group) in &self.groups {
            if group.parent == Some(id) {
                let raised = Group {
                    parent: gone.parent,
                    ..group.clone()
                };
                writes.groups.push((*child, raised));
            }
        }
        for (key, placed) in &self.placed {
            if placed.group == Some(id) {
                writes.dropped.push(in_key(key));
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
        for (id, group) in &writes.groups {
            self.groups.insert(*id, group.clone());
        }
        for (key, placed) in &writes.placed {
            self.placed.insert(key.clone(), placed.clone());
        }
        for key in &writes.dropped {
            self.forget(key);
        }
    }

    fn forget(&mut self, key: &str) {
        if let Some(id) = key.strip_prefix(GROUP) {
            if let Some(id) = group_id(id) {
                self.groups.remove(&id);
            }
            return;
        }
        if let Some(open) = open_of_in(key) {
            self.placed.remove(&open);
            return;
        }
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
            Kept::Group(Some(group)) => {
                if let Some(id) = key.strip_prefix(GROUP).and_then(group_id) {
                    self.groups.insert(id, group);
                }
            }
            Kept::Placed(Some(placed)) => {
                if let Some(open) = open_of_in(key) {
                    self.placed.insert(open, placed);
                }
            }
            Kept::Open(None) | Kept::Handled(None) | Kept::Group(None) | Kept::Placed(None) => {
                self.forget(key)
            }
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

fn filer(windows: &SlotWindows) -> Option<u32> {
    let numbers = windows.windows.iter().map(|window| window.window);
    let front = windows
        .front
        .filter(|front| numbers.clone().any(|window| window == *front));
    front.or_else(|| numbers.min())
}
