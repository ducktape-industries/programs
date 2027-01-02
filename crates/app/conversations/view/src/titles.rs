//! What a conversation is called, the open one and those the agent posts here were written from:
//! the title its program gives the resource (conversations `Label`), and what a place a message
//! link names is called, with its own link (`PlaceLabel`), and which place or message another program's link
//! names (`LinkedAt`); each stands while it shows here.
use std::collections::BTreeMap;

use conversations_contract::{Address, Label, Resource};
use view::prelude::*;

use crate::{Conversation, links, links_shown::LinksShown, words};

type LinkedPlace = (Address, Option<u64>);

#[derive(Default)]
pub(crate) struct Titles {
    by_resource: BTreeMap<String, Reread<Option<Label>>>,
    /// What each place is called, none where its program names nothing there.
    by_place: BTreeMap<String, Reread<Option<String>>>,
    /// The place a program's own link names, with the message number if it names one there.
    by_link: BTreeMap<String, Reread<Option<LinkedPlace>>>,
}

impl Titles {
    pub(crate) fn rest(&mut self) {
        self.by_resource.values_mut().for_each(Reread::rest);
        self.by_place.values_mut().for_each(Reread::rest);
        self.by_link.values_mut().for_each(Reread::rest);
    }
}

impl Conversation {
    /// The title of `place`, or what one without any is called; nothing while it is read.
    pub(crate) fn place_title(&self, place: &str) -> String {
        match self.named(place) {
            Some(title) => title.to_owned(),
            None if self.reads_title(place) => String::new(),
            None => words::UNNAMED_PLACE.to_owned(),
        }
    }

    pub(crate) fn reads_title(&self, place: &str) -> bool {
        let resource = crate::place::resource(place);
        let title = self.titles.by_resource.get(&resource.key());
        title.is_none_or(|title| title.is_idle() || title.is_loading())
    }

    pub(crate) fn named(&self, place: &str) -> Option<&str> {
        let label = self.label_of(&crate::place::resource(place))?.as_ref()?;
        Some(&label.title)
    }

    pub(crate) fn label_of(&self, resource: &Resource) -> Option<&Option<Label>> {
        self.titles.by_resource.get(&resource.key())?.ready()
    }

    pub(crate) fn follow_place_title(&mut self, place: &str, cx: &mut Context<Self>) {
        self.follow_title(crate::place::resource(place), cx);
    }

    pub(crate) fn follow_title(&mut self, resource: Resource, cx: &mut Context<Self>) {
        let (key, landed) = (resource.key(), resource.key());
        cx.stand(
            self,
            move |chat| chat.titles.by_resource.entry(key.clone()).or_default(),
            conversations_contract::ask::Label { resource },
            |label| label,
            move |chat, cx| {
                let title = chat.titles.by_resource.get(&landed);
                if let Some(refusal) = title.and_then(|title| title.refused()) {
                    cx.log_refused("the conversation's title", refusal);
                }
            },
        );
    }

    pub(crate) fn place_name(&self, place: &str) -> Option<&str> {
        self.titles.by_place.get(place)?.ready()?.as_deref()
    }

    pub(crate) fn reads_place_name(&self, place: &str) -> bool {
        let name = self.titles.by_place.get(place);
        name.is_some_and(|name| name.is_idle() || name.is_loading())
    }

    /// The message `link` names: as chat's and conversations' own links write one, or as the link's program
    /// says of any other.
    pub(crate) fn message_linked(&self, link: &str) -> Option<(String, u64)> {
        let chain = &self.session.chain_id;
        match links::link_target(chain, &self.stored, link) {
            Some(target) => Some(target).filter(|(_, seq)| *seq != 0),
            None => {
                let (at, seq) = self.place_linked(link)?;
                Some((crate::place::of_root_key(&at.root_key()), (*seq)?))
            }
        }
    }

    fn place_linked(&self, link: &str) -> Option<&LinkedPlace> {
        self.titles.by_link.get(link)?.ready()?.as_ref()
    }

    pub(crate) fn commented_item(&self, touch: bool) -> Option<Resource> {
        let comments = self.framed && !self.inline && !self.in_a_card && !touch;
        if !comments {
            return None;
        }
        let at = crate::place::address(&self.room.as_ref()?.id);
        let item = self.stored.resource(&at.resource);
        crate::place::room(at).is_none().then_some(item)
    }

    pub(crate) fn links_another_item(&self, link: &str, touch: bool) -> bool {
        let Some(here) = self.commented_item(touch) else {
            return false;
        };
        let target = links::link_target(&self.session.chain_id, &self.stored, link)
            .map(|(place, _)| crate::place::resource(&place))
            .or_else(|| self.place_linked(link).map(|(at, _)| at.resource.clone()));
        let Some(target) = target else {
            return false;
        };
        let there = self.stored.resource(&target);
        here.program == there.program && here != there
    }

    pub(crate) fn reads_which_message(&self, link: &str) -> bool {
        let named = self.titles.by_link.get(link);
        named.is_some_and(|named| named.is_idle() || named.is_loading())
    }

    pub(crate) fn settle_places_linked(&mut self, links: &LinksShown, cx: &mut Context<Self>) {
        let chain = self.session.chain_id.clone();
        for link in links.embedded.union(&links.into_owner) {
            let asks = links.into_owner.contains(link)
                || links::may_name_a_message(&chain, &self.stored, link);
            if asks {
                self.follow_place_linked(link, cx);
            }
        }
    }

    fn follow_place_linked(&mut self, link: &str, cx: &mut Context<Self>) {
        let (key, landed) = (link.to_owned(), link.to_owned());
        let link = link.to_owned();
        cx.stand(
            self,
            move |chat| chat.titles.by_link.entry(key.clone()).or_default(),
            conversations_contract::ask::LinkedAt { link },
            |named| named,
            move |chat, cx| {
                let named = chat.titles.by_link.get(&landed);
                if let Some(refusal) = named.and_then(|named| named.refused()) {
                    cx.log_refused("the place a link names", refusal);
                }
            },
        );
    }

    pub(crate) fn settle_place_names(&mut self, links: &LinksShown, cx: &mut Context<Self>) {
        for (place, _) in &links.messages {
            self.follow_place_name(place, cx);
        }
    }

    pub(crate) fn follow_place_name(&mut self, place: &str, cx: &mut Context<Self>) {
        let at = crate::place::address(place);
        let (key, landed) = (place.to_owned(), place.to_owned());
        cx.stand(
            self,
            move |chat| chat.titles.by_place.entry(key.clone()).or_default(),
            conversations_contract::ask::PlaceLabel { at },
            |label| label.map(|label| label.title),
            move |chat, cx| {
                let name = chat.titles.by_place.get(&landed);
                if let Some(refusal) = name.and_then(|name| name.refused()) {
                    cx.log_refused("the place's name", refusal);
                }
            },
        );
    }
}
