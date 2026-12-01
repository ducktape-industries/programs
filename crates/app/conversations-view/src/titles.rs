//! What a conversation is called: the title its program gives the resource (conversations
//! `Label`), read once a session for each resource opened here.
use std::collections::BTreeMap;

use view::Task;
use view::prelude::*;

use crate::{Conversation, words};

#[derive(Default)]
pub(crate) struct Titles {
    by_resource: BTreeMap<String, Title>,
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
}
