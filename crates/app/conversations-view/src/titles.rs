//! What a conversation is called: the title its program gives the resource (conversations
//! `Label`), read once a session for each resource opened here; and what a place a message link
//! names is called, with its own link (`PlaceLabel`), read once a session for each such place.
use std::collections::BTreeMap;

use conversations::Address;
use view::Task;
use view::prelude::*;

use crate::{Conversation, words};

#[derive(Default)]
pub(crate) struct Titles {
    by_resource: BTreeMap<String, Title>,
    by_place: BTreeMap<String, Placed>,
}

/// Where one resource's title stands.
enum Title {
    /// Its read is out.
    Asking { _read: Task<()> },
    /// Its program calls it this.
    Named(String),
    /// Its program names nothing for it.
    Unnamed,
}

/// What a place is called and the link its resource's program gives it there.
pub(crate) struct PlaceName {
    /// The place's name.
    pub(crate) title: String,
    /// The program's own link to the place, for a part of a resource.
    pub(crate) link: Option<String>,
}

/// Where one place's name stands.
enum Placed {
    /// Its read is out.
    Asking { _read: Task<()> },
    /// Its program calls it this.
    Named(PlaceName),
    /// Its program names nothing for it, or the read was refused.
    Unnamed,
}

impl Conversation {
    pub(crate) fn place_title(&self, place: &str) -> String {
        let key = crate::place::resource(place).key();
        match self.titles.by_resource.get(&key) {
            Some(Title::Named(title)) => title.clone(),
            Some(Title::Asking { .. } | Title::Unnamed) | None => words::UNNAMED_PLACE.to_owned(),
        }
    }

    pub(crate) fn named(&self, place: &str) -> Option<&str> {
        let key = crate::place::resource(place).key();
        match self.titles.by_resource.get(&key) {
            Some(Title::Named(title)) => Some(title),
            Some(Title::Asking { .. } | Title::Unnamed) | None => None,
        }
    }

    pub(crate) fn read_place_title(&mut self, place: &str, cx: &mut Context<Self>) {
        let resource = crate::place::resource(place);
        let key = resource.key();
        if self.titles.by_resource.contains_key(&key) {
            return;
        }
        let asked = cx.host().query(conversations::ask::Label { resource });
        let landing = key.clone();
        let read = cx.land(asked, move |chat, answered, cx| {
            let title = match answered {
                Ok(Some(label)) => Title::Named(label.title),
                Ok(None) => Title::Unnamed,
                Err(refusal) => {
                    cx.log_refused("the conversation's title", &refusal);
                    chat.titles.by_resource.remove(&landing);
                    return;
                }
            };
            chat.titles.by_resource.insert(landing, title);
            cx.notify();
        });
        (self.titles.by_resource).insert(key, Title::Asking { _read: read });
    }

    pub(crate) fn place_name(&self, place: &str) -> Option<&PlaceName> {
        match self.titles.by_place.get(place)? {
            Placed::Named(named) => Some(named),
            Placed::Asking { .. } | Placed::Unnamed => None,
        }
    }

    pub(crate) fn settle_place_names(&mut self, cx: &mut Context<Self>) {
        for (place, _) in self.embedded_messages() {
            self.read_place_name(&place, cx);
        }
    }

    fn read_place_name(&mut self, place: &str, cx: &mut Context<Self>) {
        if self.titles.by_place.contains_key(place) {
            return;
        }
        let at = crate::place::address(place);
        let chain = self.session.chain_id.clone();
        let asked = cx
            .host()
            .query(conversations::ask::PlaceLabel { at: at.clone() });
        let landing = place.to_owned();
        let read = cx.land(asked, move |chat, answered, cx| {
            let placed = match answered {
                Ok(Some(label)) => Placed::Named(PlaceName {
                    link: own_link(&chain, &at, &label.path),
                    title: label.title,
                }),
                Ok(None) => Placed::Unnamed,
                Err(refusal) => {
                    cx.log_refused("the place's name", &refusal);
                    Placed::Unnamed
                }
            };
            chat.titles.by_place.insert(landing, placed);
            cx.notify();
        });
        (self.titles.by_place).insert(place.to_owned(), Placed::Asking { _read: read });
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
