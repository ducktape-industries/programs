//! The seated account's pages with something unsent, each in a record of the device's store with
//! the pages its edits are to make (`view::unsent::Slots`): what a pane that is gone left unsent
//! goes on in this one.
use std::collections::BTreeMap;

use pages_contract::{BlockEdit, PageId};
use view::methods::{decode, encode};
use view::prelude::*;
use view::unsent::{Sends, Slots};

use crate::Pages;
use crate::doc::Doc;
use crate::unsent::Kept;

/// An unsent page, the pages its edits are to make, and what was cut and joined in it.
type Record = (Kept, Vec<PageId>, Vec<BlockEdit>);

/// A record a view from before wrote.
type OlderRecord = (Kept, Vec<PageId>);

impl Pages {
    fn record(&self, doc: &Doc) -> Option<(String, Vec<u8>)> {
        let kept = Kept::of(doc)?;
        let makes: Vec<PageId> = (self.unmade.iter().copied())
            .filter(|page| {
                let link = self.link(*page);
                link.is_some_and(|link| kept.shown.links_to(&link))
            })
            .collect();
        let words = encode(&(kept, makes, doc.sync.acts()));
        Some((doc.page.id.to_string(), words))
    }
}

impl Sends for Pages {
    fn slots(&mut self) -> &mut Slots {
        &mut self.slots
    }

    fn writer(&self) -> Option<u64> {
        self.me
    }

    fn unsent(&self) -> BTreeMap<String, Vec<u8>> {
        let docs = self.doc.iter().chain(self.left.values());
        docs.filter(|doc| doc.by.is_some() & (doc.by == self.me))
            .filter_map(|doc| self.record(doc))
            .collect()
    }

    fn go_on_with(&mut self, _: &str, words: &[u8], cx: &mut Context<Self>) -> bool {
        let older = |_: String| {
            let taken = decode::<OlderRecord>(words);
            taken.map(|(kept, makes)| (kept, makes, Vec::new()))
        };
        let Ok((kept, makes, acts)) = decode::<Record>(words).or_else(older) else {
            return false;
        };
        let doc = kept.doc(acts);
        if doc.by != self.me {
            return false;
        }
        self.unmade.extend(makes);
        self.go_on_with_a_gone_panes(doc, cx);
        true
    }

    fn recorded(&mut self, name: &str, is_recorded: bool) {
        let page = name.parse::<PageId>().ok();
        if let Some(doc) = page.and_then(|page| self.held((self.me, page))) {
            doc.is_recorded = is_recorded;
        }
    }
}
