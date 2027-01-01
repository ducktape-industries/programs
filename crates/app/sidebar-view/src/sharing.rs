//! Desk's rows follow the account across its approved devices: each row's membership (an item's
//! and an app's in families of their own), star, place and group, and each group's fold, are
//! separate shared settings, so a star on one device never undoes a move on another.
use std::collections::{BTreeMap, BTreeSet};

use files_sealed::settings::{self, Edits, Field, Kind, Seat, Shared, Sharing, Value, Write};
use view::prelude::*;

use crate::model::{FOLLOWS_SHARED, NOTICED, OPEN, OpenItem, Writes, hex, open_key};
use crate::{choices, tidy};

const PROGRAM: &str = "sidebar";
pub(crate) const ROW: &str = "desk/row/";
pub(crate) const APP_ROW: &str = "desk/app/";
const STAR: &str = "desk/star/";
const PLACE: &str = "desk/place/";
const GROUP: &str = "desk/group/";
const FOLDED: &str = "desk/folded/";
const FIELDS: [&str; 4] = [ROW, STAR, PLACE, GROUP];
const APP_FIELDS: [&str; 5] = [APP_ROW, ROW, STAR, PLACE, GROUP];
const TAKEN_IN: &str = "desk/noticed";

pub(super) fn fields() -> Vec<Field> {
    let rows = [
        settings::children(ROW, Kind::TextList),
        settings::children(APP_ROW, Kind::TextList).joins_with(ROW),
        settings::children(STAR, Kind::Flag).joins_with(ROW),
        settings::children(PLACE, Kind::Number).joins_with(ROW),
        settings::children(GROUP, Kind::Text).joins_with(ROW),
        settings::children(FOLDED, Kind::Text).joins_with(ROW),
        settings::field(TAKEN_IN, Kind::Number),
    ];
    let of_the_app = [choices::field()];
    (rows.into_iter())
        .chain(tidy::fields())
        .chain(of_the_app)
        .collect()
}

fn name(prefix: &str, open: &str) -> String {
    format!("{prefix}{}", open.strip_prefix(OPEN).unwrap_or(open))
}

fn row_fields(key: &str, row: &OpenItem) -> [(String, Value); 4] {
    let (family, member) = match row.is_an_app() {
        true => (APP_ROW, vec![&row.program, &row.title]),
        false => (ROW, vec![&row.program, &row.item, &row.title]),
    };
    [
        (name(family, key), Some(settings::encode(&member))),
        (name(STAR, key), Some(settings::encode(&row.favourite))),
        (name(PLACE, key), Some(settings::encode(&row.place))),
        (name(GROUP, key), row.group.as_ref().map(settings::encode)),
    ]
}

fn dropped_fields(key: &str) -> impl Iterator<Item = (String, Value)> {
    let is_an_app = key.ends_with('.');
    let families: &[&str] = match is_an_app {
        true => &APP_FIELDS,
        false => &FIELDS,
    };
    (families.iter()).map(move |prefix| (name(prefix, key), None))
}

fn member(shared: &Shared, field: &str) -> Option<[String; 3]> {
    let words = shared.value::<Vec<String>>(field)?;
    if !field.starts_with(APP_ROW) {
        return <[String; 3]>::try_from(words).ok();
    }
    let [program, label] = <[String; 2]>::try_from(words).ok()?;
    Some([program, String::new(), label])
}

pub(super) fn rows(shared: &Shared) -> BTreeMap<String, OpenItem> {
    let mut open = BTreeMap::new();
    for field in (shared.keys(ROW).into_iter()).chain(shared.keys(APP_ROW)) {
        let Some([program, item, title]) = member(shared, &field) else {
            continue;
        };
        let key = open_key(&program, &item);
        let is_named_for_it = [ROW, APP_ROW].iter().any(|of| field == name(of, &key));
        if !is_named_for_it {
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

fn row_moved(key: &str, was: &OpenItem, row: &OpenItem) -> Vec<(String, Value)> {
    let was = row_fields(key, was);
    let now = row_fields(key, row).into_iter().zip(was);
    now.filter(|(now, was)| now != was)
        .map(|(now, _)| now)
        .collect()
}

pub(crate) fn edits(rows: &BTreeMap<String, OpenItem>, writes: &Writes) -> Edits {
    let mut set = BTreeMap::new();
    let mut added = BTreeMap::new();
    for key in writes.dropped.iter().filter(|key| key.starts_with(OPEN)) {
        set.extend(dropped_fields(key));
    }
    for (key, row) in &writes.open {
        if let Some(was) = rows.get(key) {
            set.extend(row_moved(key, was, row));
            continue;
        }
        let [member, star, place, group] = row_fields(key, row);
        set.extend([member]);
        if row.favourite {
            set.extend([star]);
        }
        added.extend([place]);
        if row.group.is_some() {
            added.extend([group]);
        }
    }
    for (group, folded) in &writes.folds {
        set.insert(fold_name(group), folded.then(|| settings::encode(group)));
    }
    let (set, added) = (set.into_iter().collect(), added.into_iter().collect());
    vec![(Write::Edit, set), (Write::Add, added)]
}

impl Sharing for crate::Sidebar {
    fn shared(&mut self) -> &mut Shared {
        &mut self.shared
    }

    fn shared_loaded(&mut self, cx: &mut Context<Self>) {
        if !self.desk_ready() {
            return;
        }
        self.take_shared_rows();
        cx.notify();
    }

    fn shared_changed(&mut self, keys: Vec<String>, cx: &mut Context<Self>) {
        if keys.iter().any(|key| choices::is_choice(key)) {
            self.settle_choices(cx);
        }
        let of_desk = keys.iter().any(|key| key.starts_with("desk/"));
        if !(of_desk & self.desk_ready()) {
            return;
        }
        for key in keys.iter().filter(|key| key.starts_with(ROW)) {
            if let Some([program, item, title]) = member(&self.shared, key) {
                self.title_arrived(&program, &item, &title, cx);
            }
        }
        self.take_shared_rows();
        let tidy_keys = [tidy::TIDIER, tidy::TIDYING, tidy::TIDIED];
        let tidy_moved = (keys.iter()).any(|key| tidy_keys.contains(&key.as_str()));
        if tidy_moved {
            self.tidy_shared();
        }
        self.follow_shared_point(cx);
        cx.notify();
    }

    fn shared_settled(&mut self, cx: &mut Context<Self>) {
        if !self.desk.loaded {
            return;
        }
        self.settle_choices(cx);
        let point = self.shared.value::<u64>(TAKEN_IN);
        if self.shared.found_at_joining(ROW) == Some(true) {
            self.keep_following_the_shared_point(cx);
            self.desk.rows.caught_up = false;
            self.read_notices_after(point, cx);
        }
        self.follow_shared_point(cx);
        if let (None, Some(own)) = (point, self.shared_point(None)) {
            self.share_edits(vec![(Write::Edit, vec![own])], cx);
        }
        cx.notify();
    }
}

impl crate::Sidebar {
    pub(super) fn take_shared_rows(&mut self) {
        *self.desk.rows.open = rows(&self.shared);
        self.desk.rows.folded_groups = folded_groups(&self.shared);
        let titled = (self.desk.rows).titled(|program, item| self.title_said(program, item));
        self.desk.rows.open.extend(titled.open);
        self.name_apps_as_the_rail_does();
    }

    fn keep_following_the_shared_point(&mut self, cx: &mut Context<Self>) {
        self.desk.rows.follows_shared = true;
        cx.store().set(FOLLOWS_SHARED, &true);
    }

    pub(super) fn follow_shared_point(&mut self, cx: &mut Context<Self>) {
        if !self.desk.loaded | !self.shared.settled() {
            return;
        }
        let has_taken_in_its_own = self.desk.rows.caught_up & self.shared.has_joined();
        if has_taken_in_its_own & !self.desk.rows.follows_shared {
            self.keep_following_the_shared_point(cx);
        }
        let point = self.shared.value::<u64>(TAKEN_IN);
        if self.desk.rows.follows_shared & (point > self.desk.rows.noticed) {
            self.read_notices_after(point, cx);
        }
    }

    fn read_notices_after(&mut self, point: Option<u64>, cx: &mut Context<Self>) {
        self.desk.rows.noticed = point;
        match point {
            Some(point) => cx.store().set(NOTICED, &point),
            None => cx.store().remove(NOTICED),
        }
        cx.notify();
    }

    fn shared_point(&self, read: Option<u64>) -> Option<(String, Value)> {
        let point = read.max(self.desk.rows.noticed)?;
        let is_ahead = Some(point) > self.shared.value::<u64>(TAKEN_IN);
        (self.shared.has_joined() & is_ahead)
            .then(|| (TAKEN_IN.to_owned(), Some(settings::encode(&point))))
    }

    pub(super) fn share(&mut self, seat: Option<Seat>, cx: &mut Context<Self>) {
        if self.shared_seat == seat {
            return;
        }
        self.shared_seat = seat;
        if self.desk.loaded {
            self.open_shared(cx);
        }
    }

    pub(super) fn open_shared(&mut self, cx: &mut Context<Self>) {
        self.tidy.refused = None;
        let seat = self.shared_seat.clone();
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
        if let Err(refusal) = Shared::edit(self, Write::Offer, first, cx) {
            cx.log_refused("offering this device's Desk", &refusal);
        }
    }

    pub(super) fn share_writes(
        &mut self,
        writes: &Writes,
        mut more: Vec<(String, Value)>,
        cx: &mut Context<Self>,
    ) {
        let is_new = |(key, _): &(String, OpenItem)| !self.desk.rows.open.contains_key(key);
        let leaves = writes.dropped.iter().any(|key| key.starts_with(OPEN));
        let changes_which_rows = leaves || writes.open.iter().any(is_new);
        if changes_which_rows {
            more.extend(self.shared_point(writes.noticed));
        }
        let mut edits = edits(&self.desk.rows.open, writes);
        edits.push((Write::Edit, more));
        edits.retain(|(_, items)| !items.is_empty());
        if !edits.is_empty() {
            self.share_edits(edits, cx);
        }
    }

    pub(super) fn share_edits(&mut self, edits: Edits, cx: &mut Context<Self>) {
        if let Err(refusal) = Shared::edits(self, edits, cx) {
            cx.log_refused("sharing with the account's devices", &refusal);
        }
    }
}
