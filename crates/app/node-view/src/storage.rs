//! The Storage section: each read is one observation of one node; growth and its forecast come
//! only from two observations of the same node in this session.
use view::methods::ChainStorage;
use view::methods::storage::{Disk, NamespacePage, StorageAsk, StoragePage};
use view::prelude::*;

use crate::{Nodes, Read};

pub(crate) const ROWS: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Point {
    pub(crate) at_ms: u64,
    pub(crate) used: Option<u64>,
    pub(crate) available: Option<u64>,
    pub(crate) workspace: Option<u64>,
    pub(crate) blob_store: u64,
}

impl Point {
    pub(crate) fn of(page: &StoragePage) -> Point {
        let workspace = page
            .workspace
            .iter()
            .map(|entry| entry.allocated_bytes)
            .sum::<Option<u64>>();
        Point {
            at_ms: page.observed_at_ms,
            used: page
                .disk
                .as_ref()
                .map(|disk| disk.total_bytes.saturating_sub(disk.free_bytes)),
            available: page.disk.as_ref().map(|disk| disk.available_bytes),
            workspace,
            blob_store: page.blobs.segment_bytes + page.blobs.framed_bytes,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Growth {
    pub(crate) since_ms: u64,
    pub(crate) elapsed_ms: u64,
    pub(crate) used: Option<i128>,
    pub(crate) workspace: Option<i128>,
    pub(crate) blob_store: i128,
    pub(crate) available_lasts_ms: Option<u64>,
}

#[derive(Default)]
pub(crate) struct Storage {
    pub(crate) latest: Loadable<StoragePage>,
    pub(crate) rows: Option<NamespacePage>,
    pub(crate) after: Option<String>,
    first: Option<(Vec<u8>, Point)>,
    rows_wanted: bool,
    reading: Read,
}

#[derive(PartialEq)]
enum Drawn {
    Refused(Error),
    Page(Option<Box<StoragePage>>, Option<NamespacePage>),
    Disk(Option<Disk>),
}

impl Storage {
    pub(crate) fn observed(&mut self, page: StoragePage, ask: &StorageAsk) {
        let same_node = self
            .first
            .as_ref()
            .is_some_and(|(key, _)| *key == page.node_key);
        if !same_node {
            self.first = Some((page.node_key.clone(), Point::of(&page)));
            self.rows = None;
            self.rows_wanted |= ask.namespace_limit == 0;
        }
        if ask.namespace_limit > 0 {
            match ask.namespace_after == self.after {
                true => self.rows = Some(page.namespaces.clone()),
                false => self.rows_wanted = true,
            }
        }
        self.latest = Loadable::Ready(page);
    }

    fn drawn(&self, whole: bool) -> Drawn {
        match (&self.latest, whole) {
            (Loadable::Failed(refusal), true) => Drawn::Refused(refusal.clone()),
            (latest, true) => Drawn::Page(latest.ready().cloned().map(Box::new), self.rows.clone()),
            (latest, false) => Drawn::Disk(latest.ready().and_then(|page| page.disk.clone())),
        }
    }

    pub(crate) fn growth(&self) -> Option<Growth> {
        let (key, first) = self.first.as_ref()?;
        let page = self.latest.ready().filter(|page| page.node_key == *key)?;
        let last = Point::of(page);
        let elapsed_ms = last.at_ms.checked_sub(first.at_ms).filter(|ms| *ms > 0)?;
        let change = |from: Option<u64>, to: Option<u64>| Some(i128::from(to?) - i128::from(from?));
        let used = change(first.used, last.used);
        let available_lasts_ms = used.filter(|grew| *grew > 0).and_then(|grew| {
            let left = i128::from(last.available?) * i128::from(elapsed_ms) / grew;
            Some(u64::try_from(left).unwrap_or(u64::MAX))
        });
        Some(Growth {
            since_ms: first.at_ms,
            elapsed_ms,
            used,
            workspace: change(first.workspace, last.workspace),
            blob_store: i128::from(last.blob_store) - i128::from(first.blob_store),
            available_lasts_ms,
        })
    }
}

impl Nodes {
    pub(crate) fn read_storage(&mut self, rows: bool, cx: &mut Context<Self>) {
        self.storage.rows_wanted |= rows;
        match std::mem::replace(&mut self.storage.reading, Read::Pending) {
            Read::Idle => {}
            Read::Pending | Read::PendingAgain => {
                self.storage.reading = Read::PendingAgain;
                return;
            }
        }
        let ask = StorageAsk {
            namespace_after: self.storage.after.clone(),
            namespace_limit: match std::mem::take(&mut self.storage.rows_wanted) {
                true => ROWS,
                false => 0,
            },
        };
        let generation = self.generation;
        let reading = cx.host().ask::<ChainStorage>(ask.clone());
        cx.land(reading, move |view, answer, cx| {
            if view.generation != generation {
                return;
            }
            let again = matches!(
                std::mem::replace(&mut view.storage.reading, Read::Idle),
                Read::PendingAgain
            );
            let before = view.storage.drawn(view.shows_this());
            let count_failed = match answer {
                Ok(page) => {
                    view.storage.observed(page, &ask);
                    false
                }
                Err(refusal) => {
                    match view.storage.latest.ready() {
                        Some(_) => cx.log_refused("the node's storage", &refusal),
                        None => view.storage.latest = Loadable::Failed(refusal),
                    }
                    ask.namespace_limit > 0
                }
            };
            if again || view.storage.rows_wanted {
                view.read_storage(false, cx);
            }
            view.storage.rows_wanted |= count_failed;
            if view.storage.drawn(view.shows_this()) != before {
                cx.notify();
            }
        })
        .detach();
    }

    pub(crate) fn storage_page(&mut self, after: Option<String>, cx: &mut Context<Self>) {
        self.storage.after = after;
        self.read_storage(true, cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
