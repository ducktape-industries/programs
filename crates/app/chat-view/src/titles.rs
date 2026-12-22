//! What another resource's conversation is called in chat's own pane: the title its program gives
//! the resource (conversations `Label`), read when it first opens there and again on each block of
//! a program that touches it.
use std::collections::BTreeMap;

use conversations_contract::Resource;
use program::Reads;
use view::Task;
use view::methods::Change;
use view::prelude::*;

use crate::{Chat, words};

#[derive(Default)]
pub(crate) struct Titles {
    by_resource: BTreeMap<String, Held>,
    followed: BTreeMap<String, Task<()>>,
}

/// One resource's title: the resource, what its program last called it, the read out, and
/// whether a block touched it while that read was out.
struct Held {
    resource: Resource,
    named: Option<String>,
    reading: Option<Task<()>>,
    touched_while_reading: bool,
}

impl Chat {
    pub(crate) fn place_title(&self, place: &str) -> String {
        let key = crate::place::resource(place).key();
        let named = (self.titles.by_resource.get(&key)).and_then(|held| held.named.as_deref());
        named.unwrap_or(words::UNNAMED_PLACE).to_owned()
    }

    pub(crate) fn read_place_title(&mut self, place: &str, cx: &mut Context<Self>) {
        let shown_in_chat_s_pane = !self.framed && !crate::place::is_room(place);
        if !shown_in_chat_s_pane {
            return;
        }
        let resource = crate::place::resource(place);
        let key = resource.key();
        if self.titles.by_resource.contains_key(&key) {
            return;
        }
        self.follow_title_writers(&resource.program, cx);
        let held = Held {
            resource,
            named: None,
            reading: None,
            touched_while_reading: false,
        };
        self.titles.by_resource.insert(key.clone(), held);
        self.read_title(key, cx);
    }

    fn read_title(&mut self, key: String, cx: &mut Context<Self>) {
        let Some(held) = self.titles.by_resource.get_mut(&key) else {
            return;
        };
        if held.reading.is_some() {
            held.touched_while_reading = true;
            return;
        }
        let resource = held.resource.clone();
        let asked = cx
            .host()
            .query(conversations_contract::ask::Label { resource });
        let read = cx.land(asked, move |chat, answered, cx| {
            let Some(held) = chat.titles.by_resource.get_mut(&key) else {
                return;
            };
            held.reading = None;
            match answered {
                Ok(label) => held.named = label.map(|label| label.title),
                Err(refusal) => cx.log_refused("the conversation's title", &refusal),
            }
            let touched_while_reading = std::mem::take(&mut held.touched_while_reading);
            if touched_while_reading {
                chat.read_title(key, cx);
            }
            cx.notify();
        });
        held.reading = Some(read);
    }

    fn follow_title_writers(&mut self, owner: &str, cx: &mut Context<Self>) {
        let conversations = <conversations_contract::Contract as program::Interface>::NAME;
        for writer in [owner, conversations] {
            if self.titles.followed.contains_key(writer) {
                continue;
            }
            let heard = writer.to_owned();
            let label = conversations_contract::ask::Label {
                resource: Resource {
                    program: owner.into(),
                    kind: String::new(),
                    id: String::new(),
                },
            };
            let follow =
                cx.follow_reads_of(writer, &[&label], move |chat, change, cx| match change {
                    Ok(change) => chat.titles_touched(&heard, change.as_ref(), cx),
                    Err(refused) => cx.log_refused("the changes a title follows", &refused),
                });
            self.titles.followed.insert(writer.to_owned(), follow);
        }
    }

    fn titles_touched(&mut self, writer: &str, change: Option<&Change>, cx: &mut Context<Self>) {
        let touched: Vec<String> = (self.titles.by_resource.iter())
            .filter(|(_, held)| {
                let label = conversations_contract::ask::Label {
                    resource: held.resource.clone(),
                };
                change.is_none_or(|change| label.touched_by(writer, &change.keys))
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in touched {
            self.read_title(key, cx);
        }
    }
}
