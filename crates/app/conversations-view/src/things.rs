//! The things outside that messages on screen link by a bare address, as the program has them that keeps such
//! things here (trait `outside`). Its card stands in place of the page beside the message: it is the one thing
//! wherever it is linked, says how it stands now, and opens its page on this network. A sealed room's links are
//! its own, and are asked of nobody.
use std::collections::BTreeSet;

use abi::open::Open;
use conversations_contract::Principal;
use outside_trait::{ASKED_AT_ONCE, Picture, Thing, ask};
use view::Each;
use view::prelude::*;

use crate::{Conversation, words};

#[derive(Default)]
pub(crate) struct Things {
    known: Each<String, Option<Open<Thing>>>,
}

/// What the card of a thing shows, and the link of its page here.
#[derive(Clone, PartialEq)]
pub(crate) struct Card {
    pub(crate) link: String,
    pub(crate) title: String,
    pub(crate) caption: String,
    pub(crate) about: Option<String>,
    pub(crate) picture: Option<Picture>,
}

impl Conversation {
    pub(crate) fn settle_things(&mut self, linked: BTreeSet<String>, cx: &mut Context<Self>) {
        let is_kept = self.outside.program().is_some();
        let linked = match is_kept {
            true => linked,
            false => BTreeSet::new(),
        };
        let ask = |addresses| ask::Things { addresses };
        (self.things.known).follow(&linked, ASKED_AT_ONCE, cx, ask, |chat: &mut Self| {
            &mut chat.things.known
        });
    }

    /// The thing at an address, where it is known here as one.
    pub(crate) fn thing_card(&self, address: &str) -> Option<Card> {
        let thing = self.things.known.heard().get(address)?.clone()?;
        let thing = thing.read()?;
        let tail: Vec<&str> = thing.tail.iter().map(String::as_str).collect();
        let link = ducklink::mint(&self.session.chain_id, self.outside.program()?, &tail)?;
        let who = self.names().member(&Principal::Account(thing.by));
        Some(Card {
            link,
            caption: words::of_a_thing(&thing, &who),
            title: thing.title,
            about: thing.about,
            picture: thing.picture,
        })
    }
}
