//! Desk: the reader's one list of rows, and what a person, a program and a notice do to it. It is
//! ready once this device's store and the account's shared rows are both read, and nothing writes
//! it before: an opening told earlier waits, as a write over rows not yet known would undo them.
use std::collections::BTreeMap;

use files_sealed::settings::Value;
use serde::{Deserialize, Serialize};
use view::methods::{
    CloseSlotItem, ItemsOf, SlotItem, SlotItemsOf, SlotShowing, TitleAsk, refusal,
};
use view::prelude::*;
use view::store::Store;
use view::{Task, design};

use crate::model::{NOTICED, OPEN, OpenItem, Rows, Writes};
use crate::render::desk_spots;
use crate::resources::Picked;
use crate::titles::name_as_told;
use crate::{Sidebar, fits, shape};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Desk {
    pub(crate) rows: Rows,
    #[serde(skip)]
    pub(crate) loaded: bool,
    #[serde(skip)]
    pub(crate) reading: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) reading_point: Option<Task<()>>,
    pub(crate) limit: u32,
    pub(crate) rests_for: Option<(String, Option<u64>)>,
    #[serde(skip)]
    pub(crate) came: design::Arrivals<String>,
    #[serde(skip)]
    openings: Vec<(SlotShowing, bool)>,
    #[serde(skip)]
    judging: BTreeMap<String, (Vec<String>, Task<()>)>,
}

impl Desk {
    pub(crate) fn begun_again(mut self, nobody_read_it: bool) -> Desk {
        let told = std::mem::take(&mut self.rows.told);
        let mut desk = Desk {
            rows: self.rows.begun_again(),
            ..Desk::default()
        };
        if nobody_read_it {
            desk.openings = self.openings;
            desk.judging = self.judging;
            desk.rows.told = told;
        }
        desk
    }
}

/// Where Desk and what stands around it were last drawn.
#[derive(Clone, Copy, Default)]
pub(crate) struct DeskDrawn {
    pub(crate) now: Bounds<Pixels>,
    pub(crate) whole: Bounds<Pixels>,
    pub(crate) head: Bounds<Pixels>,
    pub(crate) modes: Bounds<Pixels>,
}

pub(crate) struct DeskSpan {
    pub(crate) from: f32,
    pub(crate) least: f32,
    pub(crate) most: f32,
}

/// The row whose preview shows beside it, and what the preview shows.
pub(crate) struct Previewing {
    pub(crate) key: String,
    pub(crate) shown: Shown,
    _reading: Task<()>,
}

/// What a preview shows: its program is asked, its answer, or no answer it gave.
pub(crate) enum Shown {
    Reading,
    Read(view::preview::Preview),
    Unread,
}

impl Sidebar {
    pub(crate) fn desk_is_the_readers(&self) -> bool {
        self.desk_ready() & (self.reader.account == self.whose.account())
    }

    pub(crate) fn desk_ready(&self) -> bool {
        let rows_read = self.shared.loaded();
        rows_read & self.desk.loaded
    }

    pub(crate) fn opened(&mut self, opened: SlotShowing, looked: bool, cx: &mut Context<Self>) {
        self.desk.openings.push((opened, looked));
        cx.notify();
    }

    pub(crate) fn take_openings(&mut self, cx: &mut Context<Self>) {
        if !self.desk_ready() {
            return;
        }
        for (opened, looked) in std::mem::take(&mut self.desk.openings) {
            let opened = self.titled_as_known(opened);
            let writes = match looked {
                true => self.desk.rows.looked(&opened),
                false => self.desk.rows.opened(&opened),
            };
            self.write(writes, cx);
        }
    }

    pub(crate) fn write_filed(&mut self, mut writes: Writes, cx: &mut Context<Self>) -> bool {
        let rows = writes.open.iter_mut().map(|(_, row)| row);
        name_as_told(&self.entry_titles, rows);
        self.write(writes, cx)
    }

    pub(crate) fn write(&mut self, writes: Writes, cx: &mut Context<Self>) -> bool {
        self.write_with(writes, Vec::new(), cx)
    }

    pub(crate) fn write_with(
        &mut self,
        writes: Writes,
        more: Vec<(String, Value)>,
        cx: &mut Context<Self>,
    ) -> bool {
        let nothing = writes.is_empty() & more.is_empty();
        if nothing | !self.desk_ready() {
            return false;
        }
        let writes = self.desk.rows.ending_folds(writes);
        let store = cx.store();
        for key in writes.dropped.iter().filter(|key| !key.starts_with(OPEN)) {
            store.remove(key);
        }
        if let Some(point) = writes.noticed {
            store.set(NOTICED, &point);
            self.desk.rows.noticed = Some(point);
        }
        self.share_writes(&writes, more, cx);
        self.desk.rows.apply(&writes);
        self.name_apps_as_the_rail_does();
        cx.notify();
        true
    }

    pub(crate) fn put_on_desk(&mut self, item: &Picked, cx: &mut Context<Self>) {
        if self.has_ended(&item.program, &item.item) {
            return;
        }
        let writes = self
            .desk
            .rows
            .raised(&item.program, &item.item, &item.title);
        self.write(writes, cx);
    }

    pub(crate) fn has_on_desk(&self, program: &str) -> bool {
        let key = self.desk.rows.key(program, "");
        self.desk.rows.open.contains_key(&key)
    }

    pub(crate) fn turn_on_desk(&mut self, program: &str, cx: &mut Context<Self>) {
        match self.has_on_desk(program) {
            true => {
                self.remove(&self.desk.rows.key(program, ""), cx);
            }
            false => self.put_on_desk(&self.app(program), cx),
        }
    }

    pub(crate) fn star(
        &mut self,
        program: &str,
        item: &str,
        title: &str,
        cx: &mut Context<Self>,
    ) -> bool {
        let writes = self.desk.rows.starred(program, item, title);
        self.write(writes, cx)
    }

    pub(crate) fn remove(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(item) = self.desk.rows.open.get(key).cloned() else {
            return false;
        };
        let stood = desk_spots(&self.desk.rows.lines(&self.desk.rows.shown()));
        let writes = self.desk.rows.removed(key);
        let wrote = self.write(writes, cx);
        if wrote {
            self.pick_beside_what_went(&stood);
            self.close_item(item, cx);
        }
        wrote
    }

    pub(crate) fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let writes = self.desk.rows.cleared();
        let closed: Vec<OpenItem> = (writes.dropped.iter())
            .filter_map(|key| self.desk.rows.open.get(key).cloned())
            .collect();
        let tidy = self.tidy_of_what_is_cleared();
        if !self.write_with(writes, tidy, cx) {
            return;
        }
        for item in closed {
            self.close_item(item, cx);
        }
        self.focus_desk(window);
    }

    pub(crate) fn close_item(&self, item: OpenItem, cx: &mut Context<Self>) {
        if item.is_an_app() {
            return;
        }
        cx.host().notify::<CloseSlotItem>(SlotItem {
            program: item.program,
            item: item.item,
        });
    }

    pub(crate) fn fold_desk(&mut self, cx: &mut Context<Self>) {
        self.desk_folded = !self.desk_folded;
        shape::keep_desk_folded(&cx.store(), self.desk_folded);
        cx.notify();
    }

    pub(crate) fn fold_group(&mut self, group: &str, folded: bool, cx: &mut Context<Self>) -> bool {
        let writes = self.desk.rows.group_folded(group, folded);
        let wrote = self.write(writes, cx);
        if wrote {
            self.carrying.rest();
        }
        wrote
    }

    pub(crate) fn desk_shows(&self, cx: &App) -> u32 {
        self.desk.limit.max(fits(cx))
    }

    pub(crate) fn desk_span(&self, column: Pixels, row: Pixels) -> DeskSpan {
        let drawn = self.desk_drawn;
        let above = drawn.whole.top() - drawn.now.top();
        let below = drawn.modes.bottom() - drawn.whole.bottom();
        let least = f32::from(drawn.head.bottom() - drawn.whole.top() + row);
        let most = f32::from(column - above - below - row * self.rows_under_desk()).max(least);
        let from = (self.desk_height).unwrap_or(f32::from(drawn.whole.size.height));
        DeskSpan {
            from: from.min(most),
            least,
            most,
        }
    }

    pub(crate) fn size_desk(&mut self, column: Pixels, row: Pixels, moved: f32, store: &Store) {
        let span = self.desk_span(column, row);
        let height = (span.from + moved).min(span.most).max(span.least);
        self.desk_height = Some(height);
        shape::keep_desk_height(store, height);
    }

    pub(crate) fn judge_items(&mut self, cx: &mut Context<Self>) {
        let folded = self.desk.rows.folded();
        self.write(folded, cx);
        let asked = self.desk.rows.addresses_to_judge();
        if self.desk.rows.keep_told(&asked) {
            cx.notify();
        }
        let asked: BTreeMap<String, Vec<String>> = (asked.into_iter())
            .map(|(program, addresses)| (program, addresses.into_iter().collect()))
            .collect();
        (self.desk.judging)
            .retain(|program, (addresses, _)| asked.get(program) == Some(&*addresses));
        for (program, addresses) in asked {
            if self.desk.judging.contains_key(&program) {
                continue;
            }
            let ask = TitleAsk {
                program: program.clone(),
                items: addresses.clone(),
            };
            let heard = program.clone();
            let judging = cx.follow::<SlotItemsOf>(ask, move |view, told, cx| {
                view.items_heard(&heard, told, cx)
            });
            self.desk.judging.insert(program, (addresses, judging));
        }
    }

    fn items_heard(&mut self, program: &str, told: Result<ItemsOf, Error>, cx: &mut Context<Self>) {
        match told {
            Ok(told) => {
                if self.desk.rows.items_told(program, &told.rows) {
                    cx.notify();
                }
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("a program's items", &refused),
        }
    }

    /// The hand went to a row, whose preview shows as it does, once until the hand leaves it. A row that
    /// came under a hand at rest, as rows above it came or went, shows none.
    pub(crate) fn hand_goes_to(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.hand_at.as_deref() != Some(key) {
            self.hand_at = Some(key.to_owned());
            cx.notify();
            self.preview(key, cx);
        }
    }

    pub(crate) fn hand_leaves(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.hand_at.take_if(|at| at == key).is_some() {
            cx.notify();
        }
    }

    pub(crate) fn preview(&mut self, key: &str, cx: &mut Context<Self>) {
        let already = (self.previewing.as_ref()).is_some_and(|previewing| previewing.key == key);
        if already {
            return;
        }
        let item = (self.desk.rows.open.get(key)).filter(|item| !item.is_an_app());
        let link = item.and_then(|item| self.item_link(item));
        let Some(link) = link.and_then(|link| ducklink::Link::parse(&link).ok()) else {
            return self.close_preview(cx);
        };
        let host = cx.host().clone();
        let lines = u64::from(fits(cx));
        let asked = key.to_owned();
        let read = async move { Ok::<_, Error>(view::preview::read(&host, &link, lines).await) };
        let reading = cx.land(read, move |view, read, cx| {
            let previewing = view.previewing.as_mut();
            let Some(previewing) = previewing.filter(|previewing| previewing.key == asked) else {
                return;
            };
            previewing.shown = read.ok().flatten().map_or(Shown::Unread, Shown::Read);
            cx.notify();
        });
        self.previewing = Some(Previewing {
            key: key.to_owned(),
            shown: Shown::Reading,
            _reading: reading,
        });
        cx.notify();
    }

    pub(crate) fn close_preview(&mut self, cx: &mut Context<Self>) {
        if self.previewing.take().is_some() {
            cx.notify();
        }
    }
}
