//! What stands outside the network and is put in a page: an address pasted alone into an empty line, or asked for
//! by Embed, becomes the card of the thing it is here (trait `outside`), and once the program holds it the app
//! reads what the page there says of itself. The page shows the thing's link, which every reader of it has, and
//! the program is given the address, which says more: some are too long for a link, and each opens the very
//! place it was copied at.
use std::collections::{BTreeMap, BTreeSet};

use outside_trait::{Tail, is_an_address};
use pages_contract::{BlockEdit, Show, Style};
use serde::{Deserialize, Serialize};
use view::host::Ended;
use view::methods::Submitted;
use view::prelude::*;

use crate::block::Kind;
use crate::doc::Row;
use crate::focus::Focus;
use crate::{Pages, find, words};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Things {
    /// The program that keeps what stands outside.
    pub(crate) keeper: view::Seat,
    /// The address each card here was made of, by the link it shows.
    given: BTreeMap<String, String>,
    /// The addresses whose pages the app was asked for already.
    #[serde(skip)]
    asked: BTreeSet<String>,
}

/// Who wants the card: the one who pasted an address, which stays a line where it can be none, or the one who
/// asked for it, and is told why not.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wants {
    Pasted,
    Asked,
}

impl Things {
    /// The edits as the program is given them, each card by the address it was made of.
    pub(crate) fn as_given(&self, mut edits: Vec<BlockEdit>) -> Vec<BlockEdit> {
        for link in edits.iter_mut().filter_map(embedded) {
            if let Some(address) = self.given.get(link) {
                link.clone_from(address);
            }
        }
        edits
    }
}

fn embedded(edit: &mut BlockEdit) -> Option<&mut String> {
    match edit {
        BlockEdit::Insert { kind, .. } | BlockEdit::SetKind { kind, .. } => match kind {
            pages_contract::Kind::Embed { link, .. } => Some(link),
            _ => None,
        },
        _ => None,
    }
}

/// The addresses these edits put in a page, in its cards and in its words.
pub(crate) fn addresses(edits: &[BlockEdit]) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for edit in edits {
        match edit {
            BlockEdit::Insert { kind, marks, .. } => {
                found.extend(card_of(kind));
                found.extend(marks.iter().filter_map(|mark| linked(&mark.style)));
            }
            BlockEdit::SetKind { kind, .. } => found.extend(card_of(kind)),
            BlockEdit::Mark {
                style, on: true, ..
            } => found.extend(linked(style)),
            _ => {}
        }
    }
    found.retain(|link| is_an_address(link));
    found
}

fn card_of(kind: &pages_contract::Kind) -> Option<String> {
    match kind {
        pages_contract::Kind::Embed { link, .. } => Some(link.clone()),
        _ => None,
    }
}

fn linked(style: &Style) -> Option<String> {
    match style {
        Style::Link(link) => Some(link.clone()),
        _ => None,
    }
}

/// The address a line is and nothing beside it.
fn is_the_line_of(row: &Row, address: &str) -> bool {
    let is_a_line = row.block.kind == Kind::Paragraph && row.children.is_empty();
    is_a_line && row.block.inline.text.trim() == address
}

impl Pages {
    pub(crate) fn keeps_things(&self) -> bool {
        self.things.keeper.program().is_some()
    }

    /// Makes the card of a line that is an address, once its thing's link is known. A line that is something else
    /// by then stays as it was written.
    pub(crate) fn makes_a_card(
        &mut self,
        row: u64,
        address: &str,
        wants: Wants,
        cx: &mut Context<Self>,
    ) {
        let Some(here) = self.open_key().filter(|_| self.keeps_things()) else {
            return;
        };
        let doc = self.doc.as_ref();
        let is_its_line = doc
            .and_then(|doc| doc.row(row))
            .is_some_and(|row| is_the_line_of(row, address));
        if !is_its_line {
            return;
        }
        let address = address.to_owned();
        let addresses = vec![address.clone()];
        let tails = cx.host().query(outside_trait::ask::Tails { addresses });
        cx.land(tails, move |view, answer, cx| {
            if !view.is_open(here) {
                return;
            }
            let tail = answer.ok().and_then(|tails| tails.into_iter().next());
            let why_not = match tail {
                Some(Tail::Is { tail, is_a_hash }) => {
                    view.card_is_known(row, address, (tail, is_a_hash), cx)
                }
                Some(Tail::Not { why }) => Some(why),
                None => None,
            };
            if let Some(why) = why_not.filter(|_| wants == Wants::Asked) {
                view.says_of_the_page(words::no_card(&why));
                cx.notify();
            }
        })
        .detach();
    }

    /// Why there can be no card, where there can be none.
    fn card_is_known(
        &mut self,
        row: u64,
        address: String,
        (tail, is_a_hash): (Vec<String>, bool),
        cx: &mut Context<Self>,
    ) -> Option<String> {
        let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
        let link = self.things.keeper.mint(&self.chain, &tail)?;
        let is_lost_there = is_a_hash && !self.is_everyones();
        let doc = self.doc.as_mut()?;
        let is_still_its_line = doc
            .row(row)
            .is_some_and(|row| is_the_line_of(row, &address));
        if !is_still_its_line {
            return None;
        }
        if is_lost_there {
            return Some(words::TOO_LONG_FOR_A_PAGE_OF_YOURS.to_owned());
        }
        self.things.given.insert(link.clone(), address);
        let show = Show::Live;
        doc.turn_into(row, Kind::Embed { link, show });
        if self.open_page.focus.row() == Some(row) {
            let below = doc.add_after(row, Kind::Paragraph).unwrap_or(row);
            self.open_page.focus = Focus::on(Some(below));
            self.open_page.pending_focus = Some(find::Place::Block(below));
        }
        self.edited(cx);
        cx.notify();
        None
    }

    /// Has the app read what the pages at the addresses of an edit say of themselves, once the network holds it.
    pub(crate) fn shows_what_is_there(
        &self,
        addresses: BTreeSet<String>,
        answer: &Result<Submitted, Error>,
        cx: &mut Context<Self>,
    ) {
        let is_for_nobody = addresses.is_empty() || !self.keeps_things();
        if is_for_nobody {
            return;
        }
        let (host, answer) = (cx.host(), answer.clone());
        let ended = async move { host.ended(pages_contract::PROGRAM, answer).await };
        cx.hear(ended, move |view: &mut Self, ended, cx| {
            if !matches!(ended, Ended::Applied(_)) {
                return;
            }
            let asked = &mut view.things.asked;
            let new = addresses.into_iter();
            let new: Vec<String> = new.filter(|one| asked.insert(one.clone())).collect();
            let host = cx.host();
            cx.spawn(async move |_, _| outside_view::show(host, new).await)
                .detach();
        })
        .detach();
    }
}
