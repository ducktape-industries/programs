//! The links the shown rows name, read off them once a settle: what follows from them, the names and
//! cards of things, the messages quoted, the pages read, is told by this and walks no row again.
use std::collections::BTreeSet;

use conversations_contract::{Block, Mark, MsgRow};
use ducklink::{ChainId, Link};

use crate::linking::Drawing;
use crate::{Conversation, Pane, links, markup, web_pages};

#[derive(Default)]
pub(crate) struct LinksShown {
    /// Each link that reads as what it names, in the order they stand.
    pub(crate) labelled: Vec<String>,
    /// The bare links whose content shows under their message.
    pub(crate) read: BTreeSet<String>,
    /// The links drawn as cards.
    pub(crate) embedded: BTreeSet<String>,
    /// The messages the cards are of, and those that rows quote.
    pub(crate) messages: BTreeSet<(String, u64)>,
    pub(crate) quoted: BTreeSet<(String, u64)>,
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
        let mut found = LinksShown::default();
        let unsealed = self.room_unsealed();
        let lists_topics = self.draws_topics(Pane::Timeline);
        let shown = self.on_screen();
        for row in shown.iter().flat_map(|shown| shown.rows()) {
            let embeds = markup::embedded_in(self, &row.blocks, Some(&row.author));
            let named_now = embeds.iter().map(|link| self.as_named_now(link));
            found.drawing.of(row, named_now);
            if unsealed {
                match lists_topics && row.thread.is_none() {
                    true => self.links_of_a_topic(row, embeds, &mut found),
                    false => self.links_of_a_row(row, embeds, &mut found),
                }
            }
        }
        for message in self.fold(Pane::Timeline).iter() {
            for link in crate::ui::story::made(self, message) {
                found.drawing.tells(self.as_named_now(link));
                if unsealed {
                    found.embeds(link.clone());
                }
            }
        }
        let chain = &self.session.chain_id;
        let here: Option<ChainId> = chain.parse().ok();
        for row in &self.hosted.rows {
            self.quotes_in(&row.blocks, &mut found);
            for link in bare_links_here(&row.blocks, here.as_ref()) {
                found.labels(link);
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

    /// What a topic's row says of its links (`topics.rs`): how the things they name stand, its newest answer,
    /// and in the words of both what each address leads to. It draws no card, so none is read for one.
    fn links_of_a_topic(&self, row: &MsgRow, embeds: Vec<String>, found: &mut LinksShown) {
        let things = embeds.into_iter();
        let things = things.filter(|link| self.message_linked(link).is_none());
        found.embedded.extend(things);
        let newest = self.newest_answer_at(row.last_reply_seq, row.reply_count);
        let answer = newest.as_ref().and_then(|at| self.quotes.row(at)).flatten();
        let here: Option<ChainId> = self.session.chain_id.parse().ok();
        for said in std::iter::once(row).chain(answer) {
            for link in bare_links_here(&said.blocks, here.as_ref()) {
                found.labels(link);
            }
        }
        found.quoted.extend(newest);
    }

    fn links_of_a_row(&self, row: &MsgRow, embeds: Vec<String>, found: &mut LinksShown) {
        self.quotes_in(&row.blocks, found);
        if web_pages::links_a_page(row) {
            found.linking_pages.insert(row.seq);
        }
        let is_read = !markup::embeds_links(Some(&row.author), self.host_draws_embeds);
        let here: Option<ChainId> = self.session.chain_id.parse().ok();
        for link in bare_links_here(&row.blocks, here.as_ref()) {
            found.labels(link);
            if is_read {
                found.read.insert(link.clone());
            }
        }
        for link in embeds {
            found.embeds(link);
        }
    }
}
