//! The personal Desk stores membership, star and relative position independently. Only
//! membership can introduce a row. Positions are dense, with the row key breaking ties.
mod changes;

use std::collections::BTreeMap;

use view::methods::{self, PersonalField, PersonalType};
use view::prelude::*;
use view::store::{self, Edits, Fields, Store};

use crate::model::{OPEN, OpenItem, Rows, Writes, open_key};

const MEMBER: &str = "desk/row/";
const STAR: &str = "desk/star/";
const ORDER: &str = "desk/order/";

pub(super) fn fields() -> Vec<PersonalField> {
    vec![
        store::children(MEMBER, PersonalType::TextList),
        store::children(STAR, PersonalType::Flag),
        store::children(ORDER, PersonalType::Text),
    ]
}

fn field(prefix: &str, open: &str) -> String {
    format!("{prefix}{}", open.strip_prefix(OPEN).unwrap_or(open))
}

fn member(row: &OpenItem) -> Vec<u8> {
    methods::encode(&vec![&row.program, &row.item, &row.title])
}

fn named(position: &mut Vec<u8>, key: &str) {
    position.extend_from_slice(key.as_bytes());
}

fn initial(row: &OpenItem, key: &str) -> Vec<u8> {
    let mut rank = row.place.to_be_bytes().to_vec();
    named(&mut rank, key);
    rank
}

fn ordered(position: &[u8]) -> Vec<u8> {
    methods::encode(&abi::hex(position))
}

pub(super) fn imports(old: BTreeMap<String, OpenItem>) -> Fields {
    let mut fields = Fields::new();
    for (key, row) in old {
        if key != open_key(&row.program, &row.item) {
            continue;
        }
        fields.insert(field(MEMBER, &key), member(&row));
        fields.insert(field(STAR, &key), methods::encode(&row.favourite));
        fields.insert(field(ORDER, &key), ordered(&initial(&row, &key)));
    }
    fields
}

#[derive(Default)]
pub(super) struct Desk {
    reading: BTreeMap<String, Reading>,
    ranks: BTreeMap<String, Vec<u8>>,
}

pub(super) struct Loaded {
    pub desk: Desk,
    pub open: BTreeMap<String, OpenItem>,
}

impl Loaded {
    pub async fn read(store: &Store) -> Result<Self, Error> {
        let members = store.scan(MEMBER).await?;
        let stars = store.scan(STAR).await?;
        let positions = store.scan(ORDER).await?;
        Ok(Self::of(members, &stars, &positions))
    }

    fn of(
        members: BTreeMap<String, Vec<String>>,
        stars: &BTreeMap<String, bool>,
        positions: &BTreeMap<String, String>,
    ) -> Self {
        let mut desk = Desk::default();
        let mut open = BTreeMap::new();
        for (name, values) in members {
            let Ok([program, item, title]) = <[String; 3]>::try_from(values) else {
                continue;
            };
            let key = open_key(&program, &item);
            if name != field(MEMBER, &key) {
                continue;
            }
            let favourite = stars.get(&field(STAR, &key)).copied().unwrap_or_default();
            let rank = positions
                .get(&field(ORDER, &key))
                .and_then(|pos| view::design::unhex(pos))
                .filter(|pos| pos.ends_with(key.as_bytes()))
                .unwrap_or_else(|| key.as_bytes().to_vec());
            desk.ranks.insert(key.clone(), rank);
            open.insert(
                key,
                OpenItem {
                    program,
                    item,
                    title,
                    favourite,
                    pushed: false,
                    place: 0,
                },
            );
        }
        desk.project(&mut open);
        Self { desk, open }
    }
}

impl Desk {
    fn project(&self, open: &mut BTreeMap<String, OpenItem>) {
        let mut keys: Vec<_> = self.ranks.iter().collect();
        keys.sort_by(|(a, left), (b, right)| left.cmp(right).then(a.cmp(b)));
        for (index, (key, _)) in keys.into_iter().enumerate() {
            if let Some(row) = open.get_mut(key) {
                row.place = index as u64;
            }
        }
    }

    pub fn edits(&mut self, rows: &Rows, writes: &Writes) -> Edits {
        let mut edits = Edits::new();
        let mut last = self.ranks.values().max().cloned().unwrap_or_default();
        for (key, row) in &writes.open {
            let replaced = writes.dropped.iter().find(|old| {
                rows.open
                    .get(*old)
                    .is_some_and(|old| old.place == row.place)
            });
            let mut taken = replaced.and_then(|old| self.ranks.get(old)).cloned();
            if let Some(position) = &mut taken {
                named(position, key);
            }
            match rows.open.get(key) {
                Some(old) => {
                    if old.favourite != row.favourite {
                        edits.insert(field(STAR, key), Some(methods::encode(&row.favourite)));
                    }
                    if let Some(position) = taken.filter(|_| old.place != row.place) {
                        edits.insert(field(ORDER, key), Some(ordered(&position)));
                        self.ranks.insert(key.clone(), position);
                    }
                }
                None => {
                    let position = match taken {
                        Some(position) => position,
                        None => {
                            last = hierarchy::between(&last, None);
                            named(&mut last, key);
                            last.clone()
                        }
                    };
                    edits.insert(field(MEMBER, key), Some(member(row)));
                    edits.insert(field(STAR, key), Some(methods::encode(&row.favourite)));
                    edits.insert(field(ORDER, key), Some(ordered(&position)));
                    self.ranks.insert(key.clone(), position);
                }
            }
        }
        for key in &writes.dropped {
            if !key.starts_with(OPEN) {
                continue;
            }
            self.ranks.remove(key);
            for prefix in [MEMBER, STAR, ORDER] {
                edits.insert(field(prefix, key), None);
            }
        }
        edits
    }

    pub fn place(&mut self, rows: &mut Rows, key: &str, onto: &str) -> Edits {
        let mut edits = Edits::new();
        if !rows.shares_a_section(key, onto) {
            return edits;
        }
        let favourite = rows.open[key].favourite;
        let mut keys: Vec<_> = rows
            .shown()
            .into_iter()
            .filter(|(_, row)| row.favourite == favourite)
            .map(|(id, _)| id)
            .collect();
        let Some(to) = keys.iter().position(|id| *id == onto) else {
            return edits;
        };
        keys.retain(|id| *id != key);
        let low = to
            .checked_sub(1)
            .and_then(|i| self.ranks.get(keys[i]))
            .map(Vec::as_slice)
            .unwrap_or_default();
        let high = keys
            .get(to)
            .and_then(|id| self.ranks.get(*id))
            .map(Vec::as_slice);
        let mut position = hierarchy::between(low, high);
        named(&mut position, key);
        edits.insert(field(ORDER, key), Some(ordered(&position)));
        self.ranks.insert(key.to_owned(), position);
        self.project(&mut rows.open);
        edits
    }
}

#[derive(Default)]
pub(super) enum Reading {
    #[default]
    Idle,
    Running,
    Again,
}

impl crate::Sidebar {
    pub(super) fn read_store(&mut self, cx: &mut Context<Self>) {
        self.reads += 1;
        self.reading = Reading::Idle;
        self.preferences.start();
        self.read_shape(cx);
        let read = self.reads;
        let store = cx.store();
        let opening = store.personal(fields());
        cx.land(opening, move |view, result, cx| {
            if view.reads != read {
                return;
            }
            let mode = match result {
                Ok(mode) => mode,
                Err(error) => return cx.log_refused("opening Desk settings", &error),
            };
            view.preferences.opened(&cx.store(), mode);
            if mode == store::Sharing::Local {
                view.read_local(cx);
                return;
            }
            let old = async move { store.scan::<OpenItem>(OPEN).await };
            cx.land(old, move |view, old, cx| {
                if view.reads != read {
                    return;
                }
                let old = match old {
                    Ok(old) => old,
                    Err(error) => return cx.log_refused("reading this device's Desk", &error),
                };
                let import = cx.store().import(imports(old));
                cx.land(import, move |view, imported, cx| {
                    if view.reads != read {
                        return;
                    }
                    match imported {
                        Ok(()) => view.reload_desk(cx),
                        Err(error) => cx.log_refused("importing this device's Desk", &error),
                    }
                })
                .detach();
            })
            .detach();
        })
        .detach();
    }

    pub(super) fn reload_desk(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.reading, Reading::Idle) {
            self.reading = Reading::Again;
            return;
        }
        self.reading = Reading::Running;
        let read = self.reads;
        let store = cx.store();
        let opening = !self.loaded;
        let host = cx.host().clone();
        let settings = async move {
            let local = if opening {
                let handled = store.scan::<u64>(crate::PUSHED).await?;
                let arrived = store.get::<u64>(crate::ARRIVED).await?;
                Some((handled, arrived))
            } else {
                None
            };
            let loaded = Loaded::read(&store).await?;
            let now = current_ids(&host, &loaded.open).await;
            Ok::<_, Error>((loaded, local, now))
        };
        cx.land(settings, move |view, result, cx| {
            if view.reads != read {
                return;
            }
            let reading = std::mem::take(&mut view.reading);
            if matches!(reading, Reading::Again) {
                view.reload_desk(cx);
                return;
            }
            let (loaded, local, now) = match result {
                Ok(loaded) => loaded,
                Err(error) => return cx.log_refused("reading personal Desk", &error),
            };
            view.desk = loaded.desk;
            view.rows.open = loaded.open;
            for item in view.rows.open.values_mut() {
                let id = (item.program.clone(), item.item.clone());
                if let Some(title) = view.entry_titles.get(&id) {
                    item.title.clone_from(title);
                }
            }
            let first = local.is_some();
            if let Some((handled, arrived)) = local {
                view.rows.handled = handled;
                view.rows.arrived = arrived;
                view.loaded = true;
            }
            view.fold_renamed(now, cx);
            if first {
                view.settle(cx);
            }
            view.settle_items(cx);
            view.ask_titles(cx);
            view.offer_findable(cx);
            cx.notify();
        })
        .detach();
    }

    pub(super) fn fold_renamed(
        &mut self,
        now: Result<BTreeMap<String, String>, Error>,
        cx: &mut Context<Self>,
    ) {
        match now {
            Ok(now) => {
                let writes = self.rows.renamed(&now);
                self.write(writes, cx);
            }
            Err(error) => cx.log_refused("reading Desk's program ids", &error),
        }
    }

    pub(super) fn store_desk(&mut self, edits: Edits, cx: &mut Context<Self>) {
        if edits.is_empty() {
            return;
        }
        for row in edits.keys().filter_map(|name| changes::row_key(name)) {
            if let Some(reading) = self.desk.reading.get_mut(&row) {
                *reading = Reading::Again;
            }
        }
        self.preferences.save(&cx.store(), edits, Edits::new());
        if matches!(self.reading, Reading::Running) {
            self.reading = Reading::Again;
        }
    }

    pub(super) fn sharing(&self) -> bool {
        self.preferences.mode() == store::Sharing::Personal
    }
}

pub(super) async fn current_ids(
    host: &Host,
    rows: &BTreeMap<String, OpenItem>,
) -> Result<BTreeMap<String, String>, Error> {
    let programs: std::collections::BTreeSet<&String> =
        rows.values().map(|row| &row.program).collect();
    let mut names = view::renamed::Names::default();
    let mut now = BTreeMap::new();
    for program in programs {
        if let Some(current) = names.now(host, program).await? {
            now.insert(program.clone(), current);
        }
    }
    Ok(now)
}

#[cfg(test)]
mod tests;
