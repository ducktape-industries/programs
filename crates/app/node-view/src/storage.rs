//! The Storage section: each read is one observation of one node; growth comes only from two
//! observations of the same node in this session, and its rate and forecast from two an hour apart.
//! What the node has to count, its state's namespaces and the bytes its workspace takes, is asked for
//! as this node's pane opens and on a press; every other read leaves it out.
use abi::open::Later;
use node_wire::storage::{Ask, NamespacePage, Page, WorkspaceEntry};
use node_wire::tells;
use view::prelude::*;

use crate::{log_refused, unread};

pub(crate) const ROWS: u32 = 20;
const HOUR_MS: u64 = 3_600_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Point {
    pub(crate) at_ms: u64,
    pub(crate) used: Option<u64>,
    pub(crate) available: Option<u64>,
    pub(crate) blob_store: u64,
}

impl Point {
    pub(crate) fn of(page: &Page) -> Point {
        Point {
            at_ms: page.observed_at_ms,
            used: page
                .disk
                .as_ref()
                .map(|disk| disk.total_bytes.saturating_sub(disk.free_bytes)),
            available: page.disk.as_ref().map(|disk| disk.available_bytes),
            blob_store: page.blobs.segment_bytes + page.blobs.framed_bytes,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Growth {
    pub(crate) since_ms: u64,
    pub(crate) elapsed_ms: u64,
    pub(crate) used: Option<i128>,
    pub(crate) blob_store: i128,
    pub(crate) hourly: Option<i128>,
    pub(crate) available_lasts_ms: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Observed {
    pub(crate) page: Page,
    pub(crate) counted: Option<Counted>,
    first: Point,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Counted {
    pub(crate) after: Option<String>,
    pub(crate) rows: NamespacePage,
    pub(crate) workspace: Vec<WorkspaceEntry>,
    pub(crate) at_ms: u64,
    pub(crate) at_height: u64,
}

impl Observed {
    pub(crate) fn next(before: Option<Observed>, page: Page, ask: Ask) -> Observed {
        let before = before.filter(|before| before.page.node_key == page.node_key);
        let first = before
            .as_ref()
            .map_or_else(|| Point::of(&page), |before| before.first);
        let counted = match ask.namespace_limit {
            0 => before.and_then(|before| before.counted),
            _ => Some(Counted {
                after: ask.namespace_after,
                rows: page.namespaces.clone(),
                workspace: page.workspace.clone(),
                at_ms: page.observed_at_ms,
                at_height: page.tip_height,
            }),
        };
        Observed {
            page,
            counted,
            first,
        }
    }

    pub(crate) fn growth(&self) -> Option<Growth> {
        let (first, last) = (self.first, Point::of(&self.page));
        let elapsed_ms = last.at_ms.checked_sub(first.at_ms).filter(|ms| *ms > 0)?;
        let change = |from: Option<u64>, to: Option<u64>| Some(i128::from(to?) - i128::from(from?));
        let used = change(first.used, last.used);
        let hour_seen = used.filter(|_| elapsed_ms >= HOUR_MS);
        let hourly = hour_seen.map(|grew| grew * i128::from(HOUR_MS) / i128::from(elapsed_ms));
        let available_lasts_ms = hour_seen.filter(|grew| *grew > 0).and_then(|grew| {
            let left = i128::from(last.available?) * i128::from(elapsed_ms) / grew;
            Some(u64::try_from(left).unwrap_or(u64::MAX))
        });
        Some(Growth {
            since_ms: first.at_ms,
            elapsed_ms,
            used,
            blob_store: i128::from(last.blob_store) - i128::from(first.blob_store),
            hourly,
            available_lasts_ms,
        })
    }

    pub(crate) fn percent_in_use(&self) -> Option<u8> {
        let disk = self.page.disk.as_ref()?;
        let used = u128::from(disk.total_bytes.saturating_sub(disk.free_bytes));
        let total = u128::from(disk.total_bytes);
        let percent = (used * 100 + total / 2).checked_div(total)?;
        u8::try_from(percent).ok()
    }
}

#[derive(Default)]
pub(crate) struct Storage {
    pub(crate) observed: Reread<Observed>,
    pub(crate) after: Option<String>,
    outdated_count_at_ms: Option<u64>,
    shown: Shown,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Shown {
    #[default]
    Meter,
    Room,
    Pane,
}

#[derive(PartialEq)]
enum Drawn {
    Pane(Option<Box<Observed>>, Option<Error>),
    Room(Option<u64>, Option<Disk>),
    Meter(Option<Disk>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Disk {
    Coming,
    InUse(u8),
}

impl Storage {
    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        let host = cx.host().at_heads();
        cx.reread_showing(
            self,
            |storage| &mut storage.observed,
            Self::drawn,
            move |storage, _| {
                let before = storage.observed.ready().cloned();
                observe(host, before, storage.ask())
            },
            Self::read,
        );
    }

    pub(crate) fn stand(&mut self, shown: Shown, cx: &mut Context<Self>) {
        let opens = shown == Shown::Pane && self.shown != Shown::Pane;
        self.shown = shown;
        let was_asked = !self.observed.is_idle();
        if opens && was_asked && !self.is_counted() {
            self.read(cx);
        }
    }

    pub(crate) fn room(&self) -> Option<u64> {
        let disk = self.observed.ready()?.page.disk.as_ref()?;
        Some(disk.available_bytes)
    }

    pub(crate) fn disk(&self) -> Option<Disk> {
        match self.observed.ready() {
            Some(observed) => observed.percent_in_use().map(Disk::InUse),
            None => self.observed.failed().is_none().then_some(Disk::Coming),
        }
    }

    pub(crate) fn turn_to(&mut self, after: Option<String>, cx: &mut Context<Self>) {
        self.after = after;
        self.observed = unread(&self.observed);
        self.read(cx);
        cx.notify();
    }

    pub(crate) fn recount(&mut self, cx: &mut Context<Self>) {
        self.outdated_count_at_ms = self.counted().map(|counted| counted.at_ms);
        self.read(cx);
        cx.notify();
    }

    pub(crate) fn is_recounting(&self) -> bool {
        let shown = self.counted().map(|counted| counted.at_ms);
        shown.is_some_and(|at_ms| Some(at_ms) == self.outdated_count_at_ms)
    }

    fn counted(&self) -> Option<&Counted> {
        self.observed.ready()?.counted.as_ref()
    }

    /// Why the disk was read and nothing is counted yet, where the node refused the count.
    pub(crate) fn uncounted(&self) -> Option<&Error> {
        match self.counted() {
            Some(_) => None,
            None => self.observed.refused(),
        }
    }

    fn is_counted(&self) -> bool {
        self.counted().is_some_and(|counted| {
            counted.after == self.after && Some(counted.at_ms) != self.outdated_count_at_ms
        })
    }

    pub(crate) fn ask(&self) -> Ask {
        let counts = self.shown == Shown::Pane && !self.is_counted();
        Ask {
            namespace_after: self.after.clone(),
            namespace_limit: if counts { ROWS } else { 0 },
            without_workspace: Later(!counts),
        }
    }

    fn drawn(&self) -> Drawn {
        let observed = self.observed.ready();
        match self.shown {
            Shown::Pane => Drawn::Pane(
                observed.cloned().map(Box::new),
                self.observed.failed().or(self.uncounted()).cloned(),
            ),
            Shown::Room => Drawn::Room(self.room(), self.disk()),
            Shown::Meter => Drawn::Meter(self.disk()),
        }
    }
}

async fn observe(host: Host, before: Option<Observed>, ask: Ask) -> Result<Observed, Error> {
    match host.ask::<Tells<tells::Storage>>(ask.clone()).await {
        Ok(page) => Ok(Observed::next(before, page, ask)),
        Err(refusal) => {
            if before.is_some() {
                log_refused(&host, "the node's storage", &refusal);
            }
            Err(refusal)
        }
    }
}

#[cfg(test)]
mod tests;
