//! Desk's rows as one state machine: what the store holds, what each opening, notice the person was
//! told, program's titles, endings and items, star, clear and placing by hand do to them, and the
//! lines they show as. The view hands it the host's events and writes what it answers.
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSerialize};
use notifications_contract::{Kind, Notice, Strength};
use serde::{Deserialize, Serialize};

use view::design::Lands;
use view::methods::{ItemOf, ListRow, SlotShowing, SlotUnread, SlotUnreadItem, SlotWindows};
use view::stamped::Stamped;

use notifications_contract::Filed;

use crate::read::Unread;
use crate::resources::{Line, Picked};

pub(crate) const OPEN: &str = "open/";
pub(crate) const NOTICED: &str = "noticed";
pub(crate) const FOLLOWS_SHARED: &str = "noticed-shared";
pub(crate) const RETIRED: [&str; 6] = [
    "group/",
    "in/",
    "pushed/",
    "arrived",
    "tidy/",
    "shape/node/01",
];

/// One row the user has: an item they opened or a notice pushed, or, with no item, the app itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct OpenItem {
    pub(crate) program: String,
    pub(crate) item: String,
    pub(crate) title: String,
    pub(crate) place: u64,
    pub(crate) favourite: bool,
    pub(crate) pushed: bool,
    #[serde(default)]
    pub(crate) group: Option<String>,
}

/// A row as this device's store kept it under `open/` before Desk followed the account.
#[derive(BorshSerialize, BorshDeserialize)]
pub(crate) struct KeptRow {
    pub(crate) program: String,
    pub(crate) item: String,
    pub(crate) title: String,
    pub(crate) place: u64,
    pub(crate) favourite: bool,
    pub(crate) pushed: bool,
}

impl From<KeptRow> for OpenItem {
    fn from(kept: KeptRow) -> Self {
        OpenItem {
            program: kept.program,
            item: kept.item,
            title: kept.title,
            place: kept.place,
            favourite: kept.favourite,
            pushed: kept.pushed,
            group: None,
        }
    }
}

/// Whether a program and what is named in it, on Desk, in Workspace, a list or a trail, name the
/// program itself: nothing in it is named.
pub(crate) fn names_an_app(item: &str) -> bool {
    item.is_empty()
}

impl OpenItem {
    pub(crate) fn is_an_app(&self) -> bool {
        names_an_app(&self.item)
    }

    pub(crate) fn shown_group(&self) -> Option<&str> {
        self.group.as_deref().filter(|_| !self.favourite)
    }

    pub(crate) fn picked(&self) -> Picked {
        Picked {
            program: self.program.clone(),
            item: self.item.clone(),
            title: self.shown_title(),
        }
    }

    pub(crate) fn shown_title(&self) -> String {
        let names = [&self.title, &self.item, &self.program];
        let mut named = names.into_iter().filter(|name| !name.is_empty());
        named.next().cloned().unwrap_or_default()
    }
}

/// One line of Desk: the head of a group, or a row, one step in where it shows under one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DeskLine<'a> {
    Head(Line),
    Row {
        key: &'a String,
        row: &'a OpenItem,
        depth: usize,
    },
}

impl DeskLine<'_> {
    pub(crate) fn id(&self) -> String {
        match self {
            DeskLine::Head(head) => head.id(),
            DeskLine::Row { key, .. } => (*key).clone(),
        }
    }

    pub(crate) fn row_key(&self) -> Option<&String> {
        match self {
            DeskLine::Head(_) => None,
            DeskLine::Row { key, .. } => Some(key),
        }
    }

    pub(crate) fn depth_and_whether_it_opens_a_group(&self) -> (usize, bool) {
        match self {
            DeskLine::Head(head) => (0, head.opens_a_group()),
            DeskLine::Row { depth, .. } => (*depth, false),
        }
    }
}

pub(crate) fn open_key(program: &str, item: &str) -> String {
    format!("{OPEN}{}.{}", hex(program), hex(item))
}

pub(crate) fn hex(text: &str) -> String {
    abi::hex(text.as_bytes())
}

/// The rows, the names of the groups folded and the last of the person's notices Desk has read, as
/// the store holds them, whether Desk has read up to the newest since it loaded, whether it goes on
/// from the point the account's devices share (`sharing.rs`), what the centre says shows as new (`slot.unread`)
/// and the involved places lit (`involved.rs`) with the rows they dot, the item each program's notifier told an address belongs to
/// (`slot.items_of`), the id each program renamed since runs under now, as the programs role's
/// `Renames` say, and whether those were heard since Desk last asked for them.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Rows {
    #[serde(skip)]
    pub(crate) open: Stamped<BTreeMap<String, OpenItem>>,
    #[serde(skip)]
    pub(crate) folded_groups: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) unread: Stamped<BTreeSet<String>>,
    #[serde(skip)]
    pub(crate) noticed: Option<u64>,
    #[serde(skip)]
    pub(crate) caught_up: bool,
    #[serde(skip)]
    pub(crate) follows_shared: bool,
    #[serde(with = "view::undrawn")]
    pub(crate) listed_unread: Vec<SlotUnreadItem>,
    pub(crate) involved: Vec<Lit>,
    pub(crate) itemed: BTreeSet<String>,
    pub(crate) told: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(skip)]
    pub(crate) names: BTreeMap<String, String>,
    #[serde(skip)]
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

/// A place the reader is involved in that holds something unread here, and the item it files under.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Lit {
    pub(crate) program: String,
    pub(crate) item: String,
    pub(crate) at: conversations_contract::Address,
}

/// What one update asks the store to keep and to drop; `dropped` names store keys, and `folds`
/// each group folded (true) or unfolded.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Writes {
    pub(crate) open: Vec<(String, OpenItem)>,
    pub(crate) dropped: Vec<String>,
    pub(crate) folds: Vec<(String, bool)>,
    pub(crate) noticed: Option<u64>,
}

impl Writes {
    pub(crate) fn is_empty(&self) -> bool {
        self.open.is_empty()
            & self.dropped.is_empty()
            & self.folds.is_empty()
            & self.noticed.is_none()
    }

    fn extend(&mut self, more: Writes) {
        self.open.extend(more.open);
        self.dropped.extend(more.dropped);
        self.folds.extend(more.folds);
        self.noticed = more.noticed.or(self.noticed);
    }
}

pub(crate) fn tells(strength: Strength, catching_up: bool) -> bool {
    match strength {
        Strength::Ring | Strength::Alert => true,
        Strength::Present => !catching_up,
        Strength::Quiet => false,
    }
}

pub(crate) fn told_the_person(notice: &Notice, catching_up: bool) -> bool {
    tells(notice.strength, catching_up) & matches!(notice.change.kind, Kind::Added)
}

fn dotted(row: &SlotUnreadItem) -> (&str, &str, bool) {
    (&row.program, &row.item, row.unread > 0)
}

impl Rows {
    fn next_place(&self) -> u64 {
        self.open
            .values()
            .map(|item| item.place + 1)
            .max()
            .unwrap_or(0)
    }

    pub(crate) fn current<'a>(&'a self, program: &'a str) -> &'a str {
        self.names.get(program).map_or(program, String::as_str)
    }

    pub(crate) fn key(&self, program: &str, item: &str) -> String {
        open_key(self.current(program), item)
    }

    pub(crate) fn begun_again(self) -> Rows {
        let mut rows = Rows {
            listed_unread: self.listed_unread,
            itemed: self.itemed,
            ..Rows::default()
        };
        rows.mark_unread();
        rows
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
        let program = self.current(program).to_owned();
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
            group: None,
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
        let program = self.current(&opened.program).to_owned();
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
                    group: None,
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
        let frame = self.open.get(&key)?;
        let was_put_there = frame.favourite | frame.group.is_some();
        (!was_put_there).then_some((key, frame))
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

    pub(crate) fn heard_unread(&mut self, unread: SlotUnread) -> bool {
        let heard: Vec<SlotUnreadItem> = (unread.items.into_iter())
            .filter(|row| !row.item.is_empty())
            .collect();
        let dots_the_same = (self.listed_unread.iter().map(dotted)).eq(heard.iter().map(dotted));
        self.listed_unread = heard;
        if !dots_the_same {
            self.mark_unread();
        }
        !dots_the_same
    }

    pub(crate) fn heard_itemed(&mut self, programs: Vec<String>) -> bool {
        let itemed: BTreeSet<String> = programs.into_iter().collect();
        let moved = self.itemed != itemed;
        if moved {
            self.itemed = itemed;
            self.mark_unread();
        }
        moved
    }

    pub(crate) fn items_told(&mut self, program: &str, told: &[ItemOf]) -> bool {
        if told.is_empty() {
            return false;
        }
        let program = self.current(program).to_owned();
        let held = self.told.entry(program).or_default();
        let mut moved = false;
        for row in told {
            let before = held.insert(row.address.clone(), row.item.clone());
            moved |= before.as_ref() != Some(&row.item);
        }
        if moved {
            self.mark_unread();
        }
        moved
    }

    pub(crate) fn heard_involved(&mut self, lit: Vec<Lit>) -> bool {
        let moved = self.involved != lit;
        if moved {
            self.involved = lit;
            self.mark_unread();
        }
        moved
    }

    pub(crate) fn mark_unread(&mut self) {
        let noticed = (self.listed_unread.iter())
            .filter(|row| row.unread > 0)
            .map(|row| (row.program.as_str(), row.item.as_str()));
        let involved = (self.involved.iter()).map(|lit| (lit.program.as_str(), lit.item.as_str()));
        let unread = (noticed.chain(involved))
            .filter_map(|(program, item)| self.dotted_key(program, item))
            .collect();
        *self.unread = unread;
    }

    fn dotted_key(&self, program: &str, item: &str) -> Option<String> {
        let program = self.current(program);
        match self.belongs(program, item)? {
            Belongs::To(item) => Some(open_key(program, &item)),
            Belongs::Nowhere => None,
        }
    }

    pub(crate) fn involved_held(
        &self,
        program: &str,
        item: &str,
    ) -> Vec<conversations_contract::Address> {
        let key = Some(self.key(program, item));
        (self.involved.iter())
            .filter(|lit| self.dotted_key(&lit.program, &lit.item) == key)
            .map(|lit| lit.at.clone())
            .collect()
    }

    pub(crate) fn belongs(&self, program: &str, address: &str) -> Option<Belongs> {
        if !self.itemed.contains(program) {
            return Some(Belongs::To(address.to_owned()));
        }
        let told = |address: &str| self.told.get(program)?.get(address);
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
        let involved = (self.involved.iter()).map(|lit| (&lit.program, &lit.item));
        let mut asked: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (program, address) in stored.chain(listed).chain(involved) {
            let program = self.current(program);
            let is_judged = self.itemed.contains(program) & !address.is_empty();
            if !is_judged {
                continue;
            }
            let told = (self.told.get(program)).and_then(|told| told.get(address));
            let of_program = asked.entry(program.to_owned()).or_default();
            of_program.insert(address.clone());
            if let Some(item) = told.filter(|item| !item.is_empty()) {
                of_program.insert(item.clone());
            }
        }
        asked
    }

    pub(crate) fn keep_told(&mut self, asked: &BTreeMap<String, BTreeSet<String>>) -> bool {
        let held = |told: &BTreeMap<String, BTreeMap<String, String>>| {
            told.values().map(|told| told.len() + 1).sum::<usize>()
        };
        let before = held(&self.told);
        self.told.retain(|program, told| {
            let Some(asked) = asked.get(program) else {
                return false;
            };
            told.retain(|address, _| asked.contains(address));
            true
        });
        held(&self.told) != before
    }

    pub(crate) fn folded(&self) -> Writes {
        let mut writes = Writes::default();
        let mut taken: BTreeMap<String, OpenItem> = BTreeMap::new();
        for (key, row) in &self.open {
            let program = self.current(&row.program).to_owned();
            let item = match (row.is_an_app(), self.belongs(&program, &row.item)) {
                (true, _) => String::new(),
                (false, None) => continue,
                (false, Some(Belongs::Nowhere)) => {
                    writes.dropped.push(key.clone());
                    continue;
                }
                (false, Some(Belongs::To(item))) => item,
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
        writes.open = (taken.into_iter())
            .filter(|(key, row)| self.open.get(key) != Some(row))
            .collect();
        writes
    }

    pub(crate) fn is_unread(&self, program: &str, item: &str) -> bool {
        self.unread.contains(&self.key(program, item))
    }

    pub(crate) fn unread_held(&self, program: &str, item: &str) -> Unread {
        let key = self.key(program, item);
        let held_here = |row: &&SlotUnreadItem| {
            let program = self.current(&row.program);
            match self.belongs(program, &row.item) {
                Some(Belongs::To(item)) => open_key(program, &item) == key,
                _ => false,
            }
        };
        let rows = (self.listed_unread.iter())
            .filter(|row| row.unread > 0)
            .filter(held_here)
            .cloned()
            .collect();
        Unread {
            rows,
            places: self.involved_held(program, item),
        }
    }

    pub(crate) fn started(&self, head: u64) -> Writes {
        Writes {
            noticed: self.noticed.is_none().then_some(head),
            ..Writes::default()
        }
    }

    pub(crate) fn noticed(
        &self,
        windows: &SlotWindows,
        read: Option<u64>,
        told: &[Filed],
    ) -> Writes {
        if filer(windows) != Some(windows.here) {
            return Writes::default();
        }
        Writes {
            open: self.rows_filed(told),
            noticed: read.filter(|read| self.noticed.is_none_or(|point| *read > point)),
            ..Writes::default()
        }
    }

    pub(crate) fn begun(&self, places: &[Filed]) -> Writes {
        Writes {
            open: self.rows_filed(places),
            ..Writes::default()
        }
    }

    fn rows_filed(&self, filed: &[Filed]) -> Vec<(String, OpenItem)> {
        let mut rows: Vec<(String, OpenItem)> = Vec::new();
        let mut place = self.next_place();
        for filed in filed.iter().filter(|filed| !filed.item.is_empty()) {
            let program = self.current(&filed.program).to_owned();
            let item = match self.belongs(&program, &filed.item) {
                Some(Belongs::Nowhere) => continue,
                Some(Belongs::To(item)) => item,
                None => filed.item.clone(),
            };
            let key = open_key(&program, &item);
            let held = self.open.contains_key(&key) | rows.iter().any(|(at, _)| *at == key);
            if held {
                continue;
            }
            let row = OpenItem {
                program,
                item,
                title: filed.title.clone(),
                place,
                favourite: false,
                pushed: false,
                group: None,
            };
            place += 1;
            rows.push((key, row));
        }
        rows
    }

    pub(crate) fn starred(&self, program: &str, item: &str, title: &str) -> Writes {
        let program = self.current(program).to_owned();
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
                group: None,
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

    pub(crate) fn clears(&self) -> bool {
        self.open.values().any(|row| !row.favourite)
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

    pub(crate) fn lands(&self, key: &str, over: &str) -> Option<Lands> {
        if !self.shares_a_section(key, over) {
            return None;
        }
        let order: Vec<&String> = self.shown().into_iter().map(|(key, _)| key).collect();
        let at = |wanted: &str| order.iter().position(|key| key.as_str() == wanted);
        Some(match at(key)? < at(over)? {
            true => Lands::Below,
            false => Lands::Above,
        })
    }

    pub(crate) fn placed(&self, key: &str, onto: &str) -> Writes {
        if !self.shares_a_section(key, onto) {
            return Writes::default();
        }
        let favourite = self.open[key].favourite;
        let section = self.section(favourite);
        let Some(to) = (section.iter()).position(|(held, _)| held.as_str() == onto) else {
            return Writes::default();
        };
        let joins = match favourite {
            true => self.open[key].group.clone(),
            false => self.open[onto].group.clone(),
        };
        self.moved(key, to, joins)
    }

    pub(crate) fn placed_by_the_head(&self, key: &str, group: &str, lands: Lands) -> Writes {
        let section = self.section(false);
        let is_in_it = |(_, row): &(&String, &OpenItem)| row.group.as_deref() == Some(group);
        let first = section.iter().position(is_in_it);
        let last = section.iter().rposition(is_in_it);
        let (Some(first), Some(last)) = (first, last) else {
            return Writes::default();
        };
        let others_in = |rows: &[(&String, &OpenItem)]| {
            (rows.iter())
                .filter(|(held, _)| held.as_str() != key)
                .count()
        };
        let (above, below) = (others_in(&section[..first]), others_in(&section[..=last]));
        let inside = Some(group.to_owned());
        match (lands, self.folded_groups.contains(group)) {
            (Lands::Above, _) => self.moved(key, above, None),
            (Lands::Inside, _) => self.moved(key, below, inside),
            (Lands::Below, false) => self.moved(key, above, inside),
            (Lands::Below, true) => self.moved(key, below, None),
        }
    }

    pub(crate) fn section(&self, favourite: bool) -> Vec<(&String, &OpenItem)> {
        (self.shown().into_iter())
            .filter(|(_, item)| item.favourite == favourite)
            .collect()
    }

    fn moved(&self, key: &str, to: usize, joins: Option<String>) -> Writes {
        let Some(favourite) = self.open.get(key).map(|row| row.favourite) else {
            return Writes::default();
        };
        let section = self.section(favourite);
        let places: Vec<u64> = section.iter().map(|(_, item)| item.place).collect();
        let mut keys: Vec<&String> = section.iter().map(|(key, _)| *key).collect();
        let Some(from) = keys.iter().position(|held| held.as_str() == key) else {
            return Writes::default();
        };
        let held = keys.remove(from);
        keys.insert(to, held);
        let order = keys.into_iter().map(|at| {
            let group = match at.as_str() == key {
                true => joins.clone(),
                false => self.open[at.as_str()].group.clone(),
            };
            (at, group)
        });
        self.laid(order, places)
    }

    pub(crate) fn laid<'a>(
        &self,
        order: impl Iterator<Item = (&'a String, Option<String>)>,
        places: Vec<u64>,
    ) -> Writes {
        let mut writes = Writes::default();
        let mut lowest_free: Option<u64> = None;
        for ((at, group), kept) in order.zip(places) {
            let place = lowest_free.map_or(kept, |lowest_free| kept.max(lowest_free));
            lowest_free = Some(place + 1);
            let item = &self.open[at.as_str()];
            let moved = OpenItem {
                place,
                group,
                ..item.clone()
            };
            if moved != *item {
                writes.open.push((at.clone(), moved));
            }
        }
        writes
    }

    pub(crate) fn group_folded(&self, group: &str, folded: bool) -> Writes {
        let changes = self.folded_groups.contains(group) != folded;
        Writes {
            folds: (changes.then(|| (group.to_owned(), folded)))
                .into_iter()
                .collect(),
            ..Writes::default()
        }
    }

    pub(crate) fn ending_folds(&self, mut writes: Writes) -> Writes {
        let stood = self.groups_after(&Writes::default());
        let stand = self.groups_after(&writes);
        let ended: Vec<(String, bool)> = (self.folded_groups.iter())
            .filter(|group| !(stood.contains(group.as_str()) & stand.contains(group.as_str())))
            .filter(|group| !writes.folds.iter().any(|(named, _)| named == *group))
            .map(|group| (group.clone(), false))
            .collect();
        writes.folds.extend(ended);
        writes
    }

    fn groups_after(&self, writes: &Writes) -> BTreeSet<String> {
        let written: BTreeSet<&String> = (writes.open.iter().map(|(key, _)| key))
            .chain(&writes.dropped)
            .collect();
        let left = (self.open.iter())
            .filter(|(key, _)| !written.contains(key))
            .map(|(_, row)| row);
        left.chain(writes.open.iter().map(|(_, row)| row))
            .filter_map(|row| row.shown_group().map(str::to_owned))
            .collect()
    }

    pub(crate) fn apply(&mut self, writes: &Writes) {
        for (key, item) in &writes.open {
            self.open.insert(key.clone(), item.clone());
        }
        for key in &writes.dropped {
            self.open.remove(key);
        }
        for (group, folded) in &writes.folds {
            match folded {
                true => self.folded_groups.insert(group.clone()),
                false => self.folded_groups.remove(group),
            };
        }
        if writes.noticed.is_some() {
            self.noticed = writes.noticed;
        }
    }

    pub(crate) fn shown(&self) -> Vec<(&String, &OpenItem)> {
        let mut firsts: BTreeMap<&str, (u64, &String)> = BTreeMap::new();
        for (key, row) in &self.open {
            if let Some(group) = row.shown_group() {
                let first = firsts.entry(group).or_insert((row.place, key));
                *first = (*first).min((row.place, key));
            }
        }
        let mut shown: Vec<_> = (self.open.iter())
            .map(|(key, row)| {
                let first = (row.shown_group()).map_or((row.place, key), |group| firsts[group]);
                ((!row.favourite, first, row.place, key), (key, row))
            })
            .collect();
        shown.sort_unstable_by_key(|(order, _)| *order);
        shown.into_iter().map(|(_, shown)| shown).collect()
    }

    pub(crate) fn lines<'a>(&self, shown: &[(&'a String, &'a OpenItem)]) -> Vec<DeskLine<'a>> {
        let mut lines = Vec::new();
        for rows in shown.chunk_by(|(_, row), (_, next)| row.shown_group() == next.shown_group()) {
            let group = rows[0].1.shown_group();
            let folded = group.is_some_and(|group| self.folded_groups.contains(group));
            if let Some(name) = group {
                let is_unread =
                    |(_, row): &(&String, &OpenItem)| self.is_unread(&row.program, &row.item);
                lines.push(DeskLine::Head(Line::Group {
                    name: name.to_owned(),
                    unfolded: !folded,
                    hides_unread: folded & rows.iter().any(is_unread),
                }));
            }
            if folded {
                continue;
            }
            let depth = usize::from(group.is_some());
            lines.extend((rows.iter()).map(|&(key, row)| DeskLine::Row { key, row, depth }));
        }
        lines
    }
}

pub(crate) fn filer(windows: &SlotWindows) -> Option<u32> {
    let numbers = windows.windows.iter().map(|window| window.window);
    let front = windows
        .front
        .filter(|front| numbers.clone().any(|window| window == *front));
    front.or_else(|| numbers.min())
}
