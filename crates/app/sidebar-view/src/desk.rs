//! Desk's rows follow the account across its approved devices: each row's membership, star, place
//! and group, and each group's fold, are separate fields of the sidebar's shared settings, so a
//! star on one device never undoes a move on another. Shared rows fold under renamed ids.
use std::collections::{BTreeMap, BTreeSet};

use files_sealed::settings::{self, Field, Kind, Seat, Shared, Sharing, Value, WriteMode};
use view::prelude::*;

use crate::model::{OPEN, OpenItem, Writes, hex, open_key};
use crate::tidy;

const PROGRAM: &str = "sidebar";
const ROW: &str = "desk/row/";
const STAR: &str = "desk/star/";
const PLACE: &str = "desk/place/";
const GROUP: &str = "desk/group/";
const FOLDED: &str = "desk/folded/";
const FIELDS: [&str; 4] = [ROW, STAR, PLACE, GROUP];

pub(super) fn fields() -> Vec<Field> {
    let rows = [
        settings::children(ROW, Kind::TextList),
        settings::children(STAR, Kind::Flag),
        settings::children(PLACE, Kind::Number),
        settings::children(GROUP, Kind::Text),
        settings::children(FOLDED, Kind::Text),
    ];
    rows.into_iter().chain(tidy::fields()).collect()
}

fn name(prefix: &str, open: &str) -> String {
    format!("{prefix}{}", open.strip_prefix(OPEN).unwrap_or(open))
}

fn row_fields(key: &str, row: &OpenItem) -> [(String, Value); 4] {
    let member = vec![&row.program, &row.item, &row.title];
    [
        (name(ROW, key), Some(settings::encode(&member))),
        (name(STAR, key), Some(settings::encode(&row.favourite))),
        (name(PLACE, key), Some(settings::encode(&row.place))),
        (name(GROUP, key), row.group.as_ref().map(settings::encode)),
    ]
}

pub(super) fn rows(shared: &Shared) -> BTreeMap<String, OpenItem> {
    let mut open = BTreeMap::new();
    for field in shared.keys(ROW) {
        let member = shared.value::<Vec<String>>(&field);
        let Some([program, item, title]) = member.and_then(|row| <[String; 3]>::try_from(row).ok())
        else {
            continue;
        };
        let key = open_key(&program, &item);
        if field != name(ROW, &key) {
            continue;
        }
        let row = OpenItem {
            favourite: shared.value(&name(STAR, &key)).unwrap_or_default(),
            place: shared.value(&name(PLACE, &key)).unwrap_or_default(),
            group: shared.value(&name(GROUP, &key)),
            program,
            item,
            title,
            pushed: false,
        };
        open.insert(key, row);
    }
    open
}

fn fold_name(group: &str) -> String {
    format!("{FOLDED}{}", hex(group))
}

pub(super) fn folded_groups(shared: &Shared) -> BTreeSet<String> {
    (shared.keys(FOLDED).into_iter())
        .filter_map(|field| {
            let group = shared.value::<String>(&field)?;
            (field == fold_name(&group)).then_some(group)
        })
        .collect()
}

fn edits(writes: &Writes) -> Vec<(String, Value)> {
    let mut edits = BTreeMap::new();
    for key in writes.dropped.iter().filter(|key| key.starts_with(OPEN)) {
        edits.extend(FIELDS.map(|prefix| (name(prefix, key), None)));
    }
    for (key, row) in &writes.open {
        edits.extend(row_fields(key, row));
    }
    for (group, folded) in &writes.folds {
        edits.insert(fold_name(group), folded.then(|| settings::encode(group)));
    }
    edits.into_iter().collect()
}

impl Sharing for crate::Sidebar {
    fn shared(&mut self) -> &mut Shared {
        &mut self.shared
    }

    fn shared_loaded(&mut self, cx: &mut Context<Self>) {
        self.offer_acts(cx);
    }

    fn shared_changed(&mut self, keys: Vec<String>, cx: &mut Context<Self>) {
        if !keys.iter().any(|key| key.starts_with("desk/")) {
            return;
        }
        self.rows.open = rows(&self.shared);
        self.rows.folded_groups = folded_groups(&self.shared);
        for item in self.rows.open.values_mut() {
            let id = (item.program.clone(), item.item.clone());
            if let Some(title) = self.entry_titles.get(&id) {
                item.title.clone_from(title);
            }
        }
        self.ask_titles(cx);
        self.settle_items(cx);
        self.offer(cx);
        self.settle(cx);
        self.settle_undo();
        let tidy_keys = [tidy::TIDIER, tidy::TIDYING, tidy::TIDIED];
        let tidy_moved = (keys.iter()).any(|key| tidy_keys.contains(&key.as_str()));
        if tidy_moved {
            self.tidy_shared(cx);
        }
    }
}

impl crate::Sidebar {
    pub(super) fn share(&mut self, seat: Option<Seat>, cx: &mut Context<Self>) {
        if self.shared_seat.as_ref() == Some(&seat) {
            return;
        }
        self.shared_seat = Some(seat.clone());
        self.tidy.refused = None;
        if let Err(refusal) = Shared::open(self, PROGRAM, fields(), seat, cx) {
            cx.log_refused("opening the shared Desk", &refusal);
        }
    }

    pub(super) fn offer_kept_rows(
        &mut self,
        kept: BTreeMap<String, OpenItem>,
        cx: &mut Context<Self>,
    ) {
        let current = kept
            .iter()
            .filter(|(key, row)| **key == open_key(&row.program, &row.item));
        let first: Vec<_> = current
            .flat_map(|(key, row)| row_fields(key, row))
            .filter(|(_, value)| value.is_some())
            .collect();
        if first.is_empty() {
            return;
        }
        if let Err(refusal) = Shared::edit(self, WriteMode::Initial, first, cx) {
            cx.log_refused("offering this device's Desk", &refusal);
        }
    }

    pub(super) fn share_writes(
        &mut self,
        writes: &Writes,
        more: Vec<(String, Value)>,
        cx: &mut Context<Self>,
    ) {
        let mut edits = edits(writes);
        edits.extend(more);
        if edits.is_empty() {
            return;
        }
        if let Err(refusal) = Shared::edit(self, WriteMode::Edit, edits, cx) {
            cx.log_refused("sharing Desk", &refusal);
        }
    }
}
