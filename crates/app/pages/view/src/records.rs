//! The seated account's pages with something unsent, each in a record of the device's store with
//! the pages its edits are to make (`view::unsent::Slots`): what a pane that is gone left unsent
//! goes on in this one. A record stands on the page as heard and the edits made on it in parts
//! (`crate::pieces`), so a letter writes no more of a long page than of a short one.
use std::collections::BTreeMap;

use pages_contract::{BlockEdit, PageId};
use view::methods::{decode, encode};
use view::prelude::*;
use view::unsent::{Parts, Sends, Slots};

use crate::doc::Doc;
use crate::unsent::Kept;
use crate::{Pages, pieces};

/// An unsent page, the pages its edits are to make, and edits made in it: beside parts, what was
/// typed since those were made; whole, as a view from before wrote it, what was cut and joined.
type Record = (Kept, Vec<PageId>, Vec<BlockEdit>);

/// A whole record of a view from before that.
type OlderRecord = (Kept, Vec<PageId>);

impl Pages {
    fn record(&self, doc: &Doc) -> Vec<u8> {
        let since = doc.typed_since();
        let links = (self.unmade.iter()).filter_map(|page| Some((*page, self.link(*page)?)));
        let links: Vec<(PageId, String)> = links.collect();
        let shown = (!links.is_empty()).then(|| doc.sync.shows(&since));
        let is_shown = |link: &str| shown.as_ref().is_some_and(|shown| shown.links_to(link));
        let makes: Vec<PageId> = (links.into_iter())
            .filter(|(_, link)| is_shown(link))
            .map(|(page, _)| page)
            .collect();
        encode(&(Kept::bare(doc), makes, since))
    }

    fn go_on_in(&mut self, doc: Doc, makes: Vec<PageId>, cx: &mut Context<Self>) -> bool {
        let is_mine = doc.by == self.me;
        if is_mine {
            self.unmade.extend(makes);
            self.go_on_with_a_gone_panes(doc, cx);
        }
        is_mine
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
        docs.filter(|doc| doc.is_unsent() & doc.by.is_some() & (doc.by == self.me))
            .map(|doc| (doc.page.id.to_string(), self.record(doc)))
            .collect()
    }

    fn parts(&mut self, name: &str) -> Parts {
        let page = name.parse::<PageId>().ok();
        let doc = page.and_then(|page| self.held((self.me, page)));
        doc.map_or_else(Parts::new, Doc::parts)
    }

    fn go_on_with(&mut self, _: &str, words: &[u8], cx: &mut Context<Self>) -> bool {
        let older = |_: String| {
            let taken = decode::<OlderRecord>(words);
            taken.map(|(kept, makes)| (kept, makes, Vec::new()))
        };
        let taken = decode::<Record>(words).or_else(older);
        taken.is_ok_and(|(kept, makes, acts)| self.go_on_in(kept.doc(acts), makes, cx))
    }

    fn go_on_with_parts(
        &mut self,
        _: &str,
        words: &[u8],
        parts: &BTreeMap<String, Vec<u8>>,
        cx: &mut Context<Self>,
    ) -> bool {
        let said = decode::<Record>(words).ok().zip(pieces::read(parts));
        said.is_some_and(|((kept, makes, since), stood_on)| {
            self.go_on_in(kept.doc_on(stood_on, &since), makes, cx)
        })
    }

    fn recorded(&mut self, name: &str, is_recorded: bool) {
        let page = name.parse::<PageId>().ok();
        if let Some(doc) = page.and_then(|page| self.held((self.me, page))) {
            doc.is_recorded = is_recorded;
        }
    }
}
