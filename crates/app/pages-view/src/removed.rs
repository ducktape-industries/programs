//! The pages the reader deleted and may bring back: what became of the one she deleted or brought back
//! last, said until she read it, opens a page or puts it away, and the list of them all.
use std::collections::BTreeMap;

use pages_contract::{PROGRAM, PageId, PageRequest, RemovedPage};
use view::Paged;
use view::host::Page;
use view::prelude::*;

use crate::doc::Doc;
use crate::unsent::Saving;
use crate::{Cx, Pages, store, words};

const ROWS: u64 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Became {
    Deleted,
    BroughtBack,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Told {
    pub(crate) page: PageId,
    pub(crate) title: String,
    pub(crate) became: Became,
}

impl Told {
    pub(crate) fn said(&self) -> String {
        match self.became {
            Became::Deleted => words::page_deleted(&self.title),
            Became::BroughtBack => words::page_is_back(&self.title),
        }
    }
}

#[derive(Default)]
pub(crate) struct Removed {
    pub(crate) told: Option<Told>,
    pub(crate) list: Option<Paged<RemovedPage, Pages>>,
    pub(crate) is_unfolded: bool,
    returning: BTreeMap<PageId, Task<()>>,
}

impl Removed {
    pub(crate) fn is_returning(&self, page: PageId) -> bool {
        self.returning.contains_key(&page)
    }
}

impl Pages {
    pub(crate) fn settle_removed(&mut self, cx: Cx) {
        let Some(me) = self.me.filter(|_| self.removed.list.is_none()) else {
            return;
        };
        let list = Paged::new(
            move |reading, after| removed_by(reading.host(), me, after),
            |view: &mut Pages| view.removed.list.as_mut(),
            cx,
        );
        self.removed.list = Some(list);
    }

    pub(crate) fn fold_removed(&mut self, cx: Cx) {
        self.removed.is_unfolded = !self.removed.is_unfolded;
        cx.notify();
    }

    pub(crate) fn more_removed(&mut self, cx: Cx) {
        if let Some(list) = self.removed.list.as_mut() {
            list.more(cx);
        }
    }

    pub(crate) fn dismiss_told(&mut self, cx: Cx) {
        self.removed.told = None;
        cx.notify();
    }

    pub(crate) fn open_told(&mut self, cx: Cx) {
        if let Some(told) = self.removed.told.take() {
            self.open(told.page, cx);
        }
    }

    /// Takes back the deletion told of last. She was reading that page as she deleted it, so it opens
    /// again, unless she went on to another.
    pub(crate) fn undo_delete(&mut self, cx: Cx) {
        if let Some(told) = self.removed.told.clone() {
            self.bring_back(told.page, told.title, true, cx);
        }
    }

    pub(crate) fn bring_back(&mut self, page: PageId, title: String, opens: bool, cx: Cx) {
        if self.removed.is_returning(page) {
            return;
        }
        let host = cx.host();
        let returned = async move {
            let answer = store::bring_back(host.clone(), page).await;
            host.ended(PROGRAM, answer).await
        };
        let returning = cx.hear(returned, move |view, ended, cx| {
            view.removed.returning.remove(&page);
            view.note = words::not_done(&ended);
            if view.note.is_none() {
                view.is_back(page, title, opens, cx);
            }
            cx.notify();
        });
        self.removed.returning.insert(page, returning);
        cx.notify();
    }

    /// The page on the screen is gone. One its reader deleted away from here, by a button on it or with
    /// the folder it stood in, leaves as one deleted here does; of any other it is said.
    pub(crate) fn open_page_went(&mut self, page: PageId, cx: Cx) {
        let (host, me) = (cx.host(), self.me);
        let asked = async move { host.query(pages_contract::ask::RemovedBy { page }).await };
        let went = cx.hear(asked, move |view, by, cx| {
            cx.notify();
            let is_hers = me.is_some() & (by == Ok(me));
            let saved = view.doc.as_ref();
            let saved = saved.filter(|doc| doc.saving == Saving::Saved);
            let title = saved.map(Doc::called).filter(|_| is_hers);
            let Some(title) = title else {
                return view.says_of_the_page(words::GONE.to_owned());
            };
            view.lets_go_of(page, cx);
            let became = Became::Deleted;
            view.removed.told = Some(Told {
                page,
                title,
                became,
            });
        });
        self.open_page.went = Some(went);
    }

    fn is_back(&mut self, page: PageId, title: String, opens: bool, cx: Cx) {
        if opens & self.wanted_page().is_none() {
            self.removed.told = None;
            return self.open(page, cx);
        }
        let became = Became::BroughtBack;
        self.removed.told = Some(Told {
            page,
            title,
            became,
        });
    }
}

async fn removed_by(
    host: Host,
    account: u64,
    after: Option<Vec<u8>>,
) -> Result<Page<RemovedPage>, Error> {
    let list = PageRequest::resume(after, ROWS);
    let removed = host.query(pages_contract::ask::Removed { account, list });
    let removed = removed.await?;
    Ok((removed.items, removed.next))
}
