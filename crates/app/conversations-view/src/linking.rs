//! What links the open conversation's messages itself (conversations' `Linking`), as a task does the message
//! it was asked for in: a card under that message, unless a message shown of its thread already draws one. In a
//! list of topics (`topics.rs`) a topic's row says how all that links its thread stands.
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::{Between, Linking, MsgRow};
use view::prelude::*;

use crate::linked::Walked;
use crate::{Conversation, Pane, place};

#[derive(Default)]
pub(crate) struct Linkings {
    told: Reread<Told>,
    limit: Option<u64>,
    cards: BTreeMap<u64, Vec<String>>,
}

/// What links the messages of the conversation that was asked about.
#[derive(Debug, PartialEq)]
struct Told {
    place: String,
    said: Walked<Linking>,
}

/// The messages on screen and the links they draw a card for, by the message their thread opened on.
#[derive(Default)]
pub(crate) struct Drawing {
    shown: BTreeSet<u64>,
    drawn: BTreeMap<u64, BTreeSet<String>>,
    /// What the agents' stories draw, whichever message they stand under.
    told: BTreeSet<String>,
}

impl Drawing {
    pub(crate) fn of(&mut self, row: &MsgRow, embeds: impl Iterator<Item = String>) {
        if row.deleted {
            return;
        }
        self.shown.insert(row.seq);
        self.drawn.entry(root_of(row)).or_default().extend(embeds);
    }

    pub(crate) fn tells(&mut self, link: String) {
        self.told.insert(link);
    }

    fn wants(&self, linking: &Linking, under: u64, link: &str) -> bool {
        let of_its_thread = self.drawn.get(&linking.root);
        let is_drawn =
            of_its_thread.is_some_and(|drawn| drawn.contains(link)) || self.told.contains(link);
        self.shown.contains(&under) && !is_drawn
    }
}

fn root_of(row: &MsgRow) -> u64 {
    row.thread.unwrap_or(row.seq)
}

impl Conversation {
    pub(crate) fn settle_linking(&mut self, drawing: &Drawing, cx: &mut Context<Self>) {
        self.follow_linking(cx);
        let mut cards: BTreeMap<u64, Vec<String>> = BTreeMap::new();
        let lists_topics = self.draws_topics(Pane::Timeline);
        let is_said = self.host_draws_embeds || lists_topics;
        for linking in self.linking().iter().filter(|_| is_said) {
            let under = match lists_topics {
                true => linking.root,
                false => linking.seq,
            };
            if !drawing.wants(linking, under, &self.as_named_now(&linking.link)) {
                continue;
            }
            let under = cards.entry(under).or_default();
            if !under.contains(&linking.link) {
                under.push(linking.link.clone());
            }
        }
        self.linkings.cards = cards;
    }

    fn linking(&self) -> &[Linking] {
        let here = self.room.as_ref().map(|room| &room.id);
        let told = (self.linkings.told.ready()).filter(|told| Some(&told.place) == here);
        told.map_or(&[], |told| &told.said.items)
    }

    pub(crate) fn as_named_now(&self, link: &str) -> String {
        let named = ducklink::Link::parse(link).ok().and_then(|parsed| {
            let program = self.stored.current_program(&parsed.program);
            let tail: Vec<&str> = parsed.tail.iter().map(String::as_str).collect();
            ducklink::mint(&parsed.chain.authority(), program, &tail)
        });
        named.unwrap_or_else(|| link.to_owned())
    }

    pub(crate) fn linking_under(&self, seq: u64) -> &[String] {
        self.linkings.cards.get(&seq).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn linking_thread(&self, root: u64) -> impl Iterator<Item = &String> {
        let of_it = move |linking: &&Linking| linking.root == root;
        (self.linking().iter())
            .filter(of_it)
            .map(|linking| &linking.link)
    }

    pub(crate) fn linking_shown(&self) -> BTreeSet<String> {
        let threads = self.room.iter().flat_map(|room| room.threads.roots());
        let of_the_threads = threads.flat_map(|root| self.linking_thread(root));
        let of_the_cards = self.linkings.cards.values().flatten();
        of_the_threads.chain(of_the_cards).cloned().collect()
    }

    fn asked_between(&self) -> Vec<Between> {
        let Some(room) = &self.room else {
            return Vec::new();
        };
        let loaded = room.messages.ready();
        let timeline = loaded.and_then(|rows| {
            let (first, last) = (rows.first()?.seq, rows.last()?.seq);
            let ends = room.landed.then(|| last.saturating_add(1));
            Some(Between {
                from: first,
                before: ends,
            })
        });
        let shown = self.shown(Pane::Timeline);
        let of_the_shown = (shown.rows()).filter(|row| row.seq != 0).map(root_of);
        let elsewhere: BTreeSet<u64> = of_the_shown
            .chain(room.threads.roots())
            .filter(|root| !timeline.is_some_and(|timeline| timeline.holds(*root)))
            .collect();
        (timeline.into_iter())
            .chain(elsewhere.into_iter().map(Between::one))
            .collect()
    }

    fn follow_linking(&mut self, cx: &mut Context<Self>) {
        let between = self.asked_between();
        let place = self.room_id();
        let of_another = |told: &Told| told.place != place;
        let moved = self.linkings.told.ready().is_some_and(of_another);
        let asks_nothing = between.is_empty();
        if moved | asks_nothing {
            self.linkings = Linkings::default();
        }
        if asks_nothing {
            return;
        }
        let asked = &mut self.linkings.limit;
        let limit = *asked.get_or_insert_with(|| crate::room::screenful(cx) as u64);
        let asked = conversations_contract::ask::Linking {
            at: place::address(&place),
            between,
            page: chat_contract::PageRequest::first(limit),
        };
        cx.stand(
            self,
            |chat| &mut chat.linkings.told,
            asked,
            move |page| Told {
                place: place.clone(),
                said: Walked {
                    more: page.next.is_some(),
                    items: page.items.iter().filter_map(|one| one.read()).collect(),
                },
            },
            Self::linking_landed,
        );
    }

    fn linking_landed(&mut self, cx: &mut Context<Self>) {
        let more = (self.linkings.told.ready()).is_some_and(|told| told.said.more);
        if more {
            let limit = self.linkings.limit;
            self.linkings.limit = limit.map(|limit| limit.saturating_mul(2));
            self.follow_linking(cx);
        }
    }
}
