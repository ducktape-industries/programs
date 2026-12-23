//! The seated account's pages with something unsent, each in a record of the device's store with
//! the pages its edits are to make (`view::unsent::Slots`): what a pane that is gone left unsent
//! goes on in this one.
use std::collections::BTreeMap;

use pages_contract::PageId;
use view::methods::{decode, encode};
use view::prelude::*;
use view::unsent::{Sends, Slots};

use crate::Pages;
use crate::doc::Doc;
use crate::unsent::Kept;

impl Pages {
    fn record(&self, doc: &Doc) -> Option<(String, Vec<u8>)> {
        let kept = Kept::of(doc)?;
        let makes: Vec<PageId> = (self.unmade.iter().copied())
            .filter(|page| {
                let link = self.link(*page);
                link.is_some_and(|link| kept.shown.links_to(&link))
            })
            .collect();
        Some((doc.page.id.to_string(), encode(&(kept, makes))))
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
        let Ok((kept, makes)) = decode::<(Kept, Vec<PageId>)>(words) else {
            return false;
        };
        let doc = kept.doc();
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
