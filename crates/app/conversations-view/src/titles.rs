//! What a conversation is called, the open one and those the agent posts here were written from:
//! the title its program gives the resource (conversations `Label`), and what a place a message
//! link names is called, with its own link (`PlaceLabel`); each stands while it shows here.
use std::collections::BTreeMap;

use conversations_contract::{Address, Resource};
use view::prelude::*;

use crate::{Conversation, links_shown::LinksShown, words};

#[derive(Default)]
pub(crate) struct Titles {
    by_resource: BTreeMap<String, Reread<Option<String>>>,
    by_place: BTreeMap<String, Reread<Option<PlaceName>>>,
}

/// What a place is called and the link its resource's program gives it there.
#[derive(PartialEq)]
pub(crate) struct PlaceName {
    /// The place's name.
    pub(crate) title: String,
    /// The program's own link to the place, for a part of a resource.
    pub(crate) link: Option<String>,
}

impl Titles {
    pub(crate) fn rest(&mut self) {
        self.by_resource.values_mut().for_each(Reread::rest);
        self.by_place.values_mut().for_each(Reread::rest);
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
        self.title_of(&crate::place::resource(place))?.as_deref()
    }

    pub(crate) fn title_of(&self, resource: &Resource) -> Option<&Option<String>> {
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
            |label| label.map(|label| label.title),
            move |chat, cx| {
                let title = chat.titles.by_resource.get(&landed);
                if let Some(refusal) = title.and_then(|title| title.refused()) {
                    cx.log_refused("the conversation's title", refusal);
                }
            },
        );
    }

    pub(crate) fn place_name(&self, place: &str) -> Option<&PlaceName> {
        self.titles.by_place.get(place)?.ready()?.as_ref()
    }

    pub(crate) fn reads_place_name(&self, place: &str) -> bool {
        let name = self.titles.by_place.get(place);
        name.is_some_and(|name| name.is_idle() || name.is_loading())
    }

    pub(crate) fn settle_place_names(&mut self, links: &LinksShown, cx: &mut Context<Self>) {
        for (place, _) in &links.messages {
            self.follow_place_name(place, cx);
        }
    }

    pub(crate) fn follow_place_name(&mut self, place: &str, cx: &mut Context<Self>) {
        let chain = self.session.chain_id.clone();
        let at = crate::place::address(place);
        let (key, landed) = (place.to_owned(), place.to_owned());
        cx.stand(
            self,
            move |chat| chat.titles.by_place.entry(key.clone()).or_default(),
            conversations_contract::ask::PlaceLabel { at: at.clone() },
            move |label| {
                label.map(|label| PlaceName {
                    link: own_link(&chain, &at, &label.path),
                    title: label.title,
                })
            },
            move |chat, cx| {
                let name = chat.titles.by_place.get(&landed);
                if let Some(refusal) = name.and_then(|name| name.refused()) {
                    cx.log_refused("the place's name", refusal);
                }
            },
        );
    }
}

fn own_link(chain: &str, at: &Address, path: &[String]) -> Option<String> {
    let names_a_part = !at.timeline().is_empty();
    if !names_a_part {
        return None;
    }
    let tail: Vec<&str> = path.iter().map(String::as_str).collect();
    ducklink::mint(chain, &at.resource.program, &tail)
}
