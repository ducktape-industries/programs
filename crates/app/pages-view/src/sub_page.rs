//! A page made inside another: its link stands in the page at once, and the edit that first saves
//! the link makes the page first, under the page the link stands in: one write where the network
//! runs a bulk, else two in turn. The page opens once the program's copy holds its link.
use std::collections::BTreeSet;

use pages_contract::PageId;
use view::prelude::*;
use view::wire::{Mark, TextMark, TextRange};

use crate::block::Kind;
use crate::edit::Target;
use crate::inline::Inline;
use crate::sync::{Sync, Tree};
use crate::unsent::{Key, Saving};
use crate::{Pages, store, words};

pub(crate) type Unmade = BTreeSet<PageId>;

impl Pages {
    pub(crate) fn sub_page_from(&mut self, after: u64, cx: &mut Context<Self>) {
        let Some(key) = self.open_key() else { return };
        let named = store::random(cx.host());
        cx.land(named, move |view, named, cx| {
            match named {
                Ok(named) => view.link_unmade(key, after, named >> 1, cx),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            cx.notify();
        })
        .detach();
    }

    fn link_unmade(&mut self, key: Key, after: u64, page: PageId, cx: &mut Context<Self>) {
        let Some(url) = self.link(page) else { return };
        let Some(doc) = self.held(key) else { return };
        let Some(row) = doc.add_after(after, Kind::Paragraph) else {
            return;
        };
        let Some(row) = doc.row_mut(row) else { return };
        let mut link = Inline::plain(words::UNTITLED);
        link.marks.push(TextMark {
            range: TextRange::from(0..words::UNTITLED.len()),
            mark: Mark::Link(url),
        });
        row.block.inline = link.clone();
        let mut field = view::TextField::default();
        field.reset_with(link.text, link.tokens, link.marks);
        row.field = field;
        row.asked = None;
        doc.saving = Saving::Edited;
        self.unmade.insert(page);
        self.unfolded.insert(key.1);
        self.save_page(key, cx);
    }

    fn unmade_in(&mut self, key: Key, tree: fn(&Sync) -> &Tree) -> Vec<PageId> {
        let links: Vec<(PageId, String)> = (self.unmade.iter())
            .filter_map(|page| Some((*page, self.link(*page)?)))
            .collect();
        let Some(doc) = self.held(key) else {
            return Vec::new();
        };
        let tree = tree(&doc.sync);
        (links.into_iter())
            .filter(|(_, url)| tree.links_to(url))
            .map(|(page, _)| page)
            .collect()
    }

    pub(crate) fn makes(&mut self, key: Key) -> Vec<pages_contract::Op> {
        let pages = self.unmade_in(key, |sync| &sync.shadow);
        let Some(place) = self.held(key).map(|doc| doc.page.place.clone()) else {
            return Vec::new();
        };
        (pages.into_iter())
            .map(|page| pages_contract::Op::CreatePage {
                page,
                place: place.clone(),
                parent: Some(key.1),
                title: words::UNTITLED.to_owned(),
            })
            .collect()
    }

    pub(crate) fn made(&mut self, key: Key, cx: &mut Context<Self>) {
        let made = self.unmade_in(key, |sync| &sync.heard);
        for page in &made {
            self.unmade.remove(page);
        }
        let reader_stayed = self.is_open(key) & self.opening.is_none();
        let opens = made.last().filter(|_| reader_stayed);
        if let Some(page) = opens {
            self.go(Target::Page(*page), cx);
        }
    }
}
