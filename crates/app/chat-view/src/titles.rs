//! What another resource's conversation is called in chat's own pane: the title its program gives
//! the resource (`resource`), followed from when it first opens there.
use std::collections::BTreeMap;

use messaging_trait::Address;
use view::prelude::*;

use crate::{Chat, words};

/// Each resource opened, by its key: what its program calls it now.
#[derive(Default)]
pub(crate) struct Titles {
    named: BTreeMap<String, String>,
    followed: BTreeMap<String, Task<()>>,
}

impl Chat {
    pub(crate) fn place_title(&self, place: &str) -> String {
        let titled = self.titled(place).unwrap_or(words::UNNAMED_PLACE.said());
        titled.to_owned()
    }

    pub(crate) fn titled(&self, place: &str) -> Option<&str> {
        let key = crate::place::resource(place).key();
        self.titles.named.get(&key).map(String::as_str)
    }

    pub(crate) fn read_place_title(&mut self, place: &str, cx: &mut Context<Self>) {
        let shown_in_chat_s_pane = !self.framed && !crate::place::is_room(place);
        if !shown_in_chat_s_pane {
            return;
        }
        let resource = crate::place::resource(place);
        let key = resource.key();
        if self.titles.followed.contains_key(&key) {
            return;
        }
        let (named, at) = (key.clone(), Address::of(resource));
        let followed = cx.keep(
            move |_, reading| {
                let (host, at) = (reading.host(), at.clone());
                async move { view::talk::label(&host, &at).await }
            },
            move |chat, label, cx| {
                match label {
                    Ok(Some(label)) => chat.titles.named.insert(named.clone(), label.title),
                    Ok(None) => chat.titles.named.remove(&named),
                    Err(refusal) => return cx.log_refused("the conversation's title", &refusal),
                };
                cx.notify();
            },
        );
        self.titles.followed.insert(key, followed);
    }
}
