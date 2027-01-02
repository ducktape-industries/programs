//! The links the shown rows name, read off them once a settle: what follows from them, the names and
//! cards of things, the messages quoted, the pages read, is told by this and walks no row again.
use std::collections::BTreeSet;

use conversations_contract::{Block, Mark, MsgRow};
use ducklink::{ChainId, Link};

use crate::linking::Drawing;
use crate::markup::Words;
use crate::seals::Seal;
use crate::{Conversation, Pane, links, markup, web_pages};

#[derive(Default)]
pub(crate) struct LinksShown {
    /// Each link that reads as what it names, in the order they stand.
    pub(crate) labelled: Vec<String>,
    /// The bare links whose content shows under their message.
    pub(crate) read: BTreeSet<String>,
    /// The links drawn as cards.
    pub(crate) embedded: BTreeSet<String>,
    /// The links in comments that only the program showing the item can place.
    pub(crate) into_owner: BTreeSet<String>,
    /// The messages the cards are of, and those that rows quote.
    pub(crate) messages: BTreeSet<(String, u64)>,
    pub(crate) quoted: BTreeSet<(String, u64)>,
    /// The messages drawn whole in other words' place, by message id.
    pub(crate) whole: BTreeSet<String>,
    /// The messages that link a page of the web.
    pub(crate) linking_pages: BTreeSet<u64>,
    pub(crate) drawing: Drawing,
}

impl LinksShown {
    fn embeds(&mut self, link: String) {
        self.labels(&link);
        self.embedded.insert(link);
    }

    fn labels(&mut self, link: &str) {
        if !self.labelled.iter().any(|labelled| labelled == link) {
            self.labelled.push(link.to_owned());
        }
    }
}

/// The addresses of this network that a message says as they stand, outside code.
fn bare_links_here<'a>(
    blocks: &'a [Block],
    here: Option<&'a ChainId>,
) -> impl Iterator<Item = &'a String> {
    let spans = blocks.iter().filter_map(|block| match block {
        Block::Paragraph(spans) => Some(spans),
        _ => None,
    });
    let said = spans
        .flatten()
        .filter(|span| !span.marks.contains(&Mark::Code));
    let links = said.flat_map(|span| {
        span.marks.iter().filter_map(move |mark| match mark {
            Mark::Link(url) if span.text == *url => Some(url),
            _ => None,
        })
    });
    links.filter(move |url| Link::parse(url).is_ok_and(|link| Some(&link.chain) == here))
}

impl Conversation {
    pub(crate) fn links_shown(&self) -> LinksShown {
        self.links_shown_for(None)
    }

    pub(crate) fn links_shown_for(&self, comments: Option<&str>) -> LinksShown {
        let mut found = LinksShown::default();
        let chain = &self.session.chain_id;
        let here: Option<ChainId> = chain.parse().ok();
        let into_owner = |link: &str| {
            comments.is_some_and(|owner| links::into_program(chain, &self.stored, owner, link))
        };
        let held = (self.room.as_ref()).map_or(Seal::Unknown, |room| self.seal_held(&room.id));
        let unsealed = held == Seal::Open;
        let stands_open = |row: &MsgRow| match held {
            Seal::Open => true,
            Seal::Sealed => row.seq > 0 && !row.is_sealed(),
            Seal::Unknown => false,
        };
        let shown = self.on_screen();
        for row in shown.iter().flat_map(|shown| shown.rows()) {
            let words = markup::words_in(self, &row.blocks, Some(&row.author));
            let cards = words.first().map_or(&[][..], |own| &own.cards[..]);
            let named_now = cards.iter().map(|link| self.as_named_now(link));
            found.drawing.of(row, named_now);
            if !stands_open(row) {
                continue;
            }
            self.links_under_a_row(row, here.as_ref(), &mut found);
            for words in words {
                if !words.of.is_none_or(stands_open) {
                    continue;
                }
                if comments.is_some() {
                    links::each_link(words.blocks, chain, |_, link| {
                        if into_owner(link) {
                            found.into_owner.insert(link.to_owned());
                        }
                    });
                }
                self.links_in(words, here.as_ref(), &mut found);
            }
        }
        for message in self.fold(Pane::Timeline).iter() {
            for link in crate::ui::story::made(self, message) {
                found.drawing.tells(self.as_named_now(link));
                if unsealed {
                    found.embeds(link.clone());
                    if into_owner(link) {
                        found.into_owner.insert(link.clone());
                    }
                }
            }
        }
        for row in &self.hosted.rows {
            for words in markup::words_in(self, &row.blocks, None) {
                let cards = Vec::new();
                self.links_in(Words { cards, ..words }, here.as_ref(), &mut found);
            }
        }
        let embedded = found.embedded.iter();
        found.messages = embedded
            .filter_map(|link| self.message_linked(link))
            .collect();
        found
    }

    fn quotes_in(&self, blocks: &[Block], found: &mut LinksShown) {
        let chain = &self.session.chain_id;
        let quoted = (blocks.iter())
            .filter_map(|block| links::quoted_reference(chain, &self.stored, block))
            .map(|(_, source)| source);
        found.quoted.extend(quoted);
    }

    fn links_under_a_row(&self, row: &MsgRow, here: Option<&ChainId>, found: &mut LinksShown) {
        if web_pages::links_a_page(row) {
            found.linking_pages.insert(row.seq);
        }
        if !markup::embeds_links(Some(&row.author), self.host_draws_embeds) {
            let read = bare_links_here(&row.blocks, here);
            found.read.extend(read.cloned());
        }
    }

    fn links_in(&self, words: Words<'_>, here: Option<&ChainId>, found: &mut LinksShown) {
        match words.of {
            Some(another) => {
                found.whole.insert(another.message_id.clone());
            }
            None => self.quotes_in(words.blocks, found),
        }
        for link in bare_links_here(words.blocks, here) {
            found.labels(link);
        }
        for link in words.cards {
            found.embeds(link);
        }
    }
}
