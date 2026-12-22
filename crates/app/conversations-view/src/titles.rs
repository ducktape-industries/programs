//! What a conversation is called: the title its program gives the resource (conversations
//! `Label`), and what a place a message link names is called, with its own link (`PlaceLabel`);
//! each read once it shows here and again on each block of a program that touches it.
use std::collections::BTreeMap;

use conversations_contract::{Address, Resource};
use program::Reads;
use view::Task;
use view::methods::Change;
use view::prelude::*;

use crate::{Conversation, words};

#[derive(Default)]
pub(crate) struct Titles {
    by_resource: BTreeMap<String, Held<Resource, String>>,
    by_place: BTreeMap<String, Held<Address, PlaceName>>,
    followed: BTreeMap<String, Task<()>>,
}

/// One name a program gives: what was asked, its last answer, the read out, and whether a block
/// touched it while that read was out.
struct Held<Asked, Named> {
    asked: Asked,
    named: Option<Named>,
    reading: Option<Task<()>>,
    touched_while_reading: bool,
}

impl<Asked, Named: PartialEq> Held<Asked, Named> {
    fn unread(asked: Asked) -> Self {
        Held {
            asked,
            named: None,
            reading: None,
            touched_while_reading: false,
        }
    }

    fn may_read_now(&mut self) -> bool {
        let read_out = self.reading.is_some();
        self.touched_while_reading |= read_out;
        !read_out
    }

    fn landed(&mut self, answered: Option<Option<Named>>) -> bool {
        self.reading = None;
        let Some(named) = answered else {
            return false;
        };
        let moved = self.named != named;
        self.named = named;
        moved
    }

    fn reads_again(&mut self) -> bool {
        std::mem::take(&mut self.touched_while_reading)
    }
}

/// What a place is called and the link its resource's program gives it there.
#[derive(PartialEq)]
pub(crate) struct PlaceName {
    /// The place's name.
    pub(crate) title: String,
    /// The program's own link to the place, for a part of a resource.
    pub(crate) link: Option<String>,
}

fn touched(query: &impl Reads, writer: &str, change: Option<&Change>) -> bool {
    change.is_none_or(|change| query.touched_by(writer, &change.keys))
}

impl Conversation {
    pub(crate) fn place_title(&self, place: &str) -> String {
        self.named(place).unwrap_or(words::UNNAMED_PLACE).to_owned()
    }

    pub(crate) fn named(&self, place: &str) -> Option<&str> {
        let key = crate::place::resource(place).key();
        self.titles.by_resource.get(&key)?.named.as_deref()
    }

    pub(crate) fn read_place_title(&mut self, place: &str, cx: &mut Context<Self>) {
        let resource = crate::place::resource(place);
        let key = resource.key();
        if self.titles.by_resource.contains_key(&key) {
            return;
        }
        self.follow_name_writers(&Address::of(resource.clone()), cx);
        (self.titles.by_resource).insert(key.clone(), Held::unread(resource));
        self.read_title(key, cx);
    }

    fn read_title(&mut self, key: String, cx: &mut Context<Self>) {
        let Some(held) = self.titles.by_resource.get_mut(&key) else {
            return;
        };
        if !held.may_read_now() {
            return;
        }
        let resource = held.asked.clone();
        let asked = cx
            .host()
            .query(conversations_contract::ask::Label { resource });
        let read = cx.land(asked, move |chat, answered, cx| {
            let answered = match answered {
                Ok(label) => Some(label.map(|label| label.title)),
                Err(refusal) => {
                    cx.log_refused("the conversation's title", &refusal);
                    None
                }
            };
            let Some(held) = chat.titles.by_resource.get_mut(&key) else {
                return;
            };
            if held.landed(answered) {
                cx.notify();
            }
            if held.reads_again() {
                chat.read_title(key, cx);
            }
        });
        held.reading = Some(read);
    }

    pub(crate) fn place_name(&self, place: &str) -> Option<&PlaceName> {
        self.titles.by_place.get(place)?.named.as_ref()
    }

    pub(crate) fn settle_place_names(&mut self, cx: &mut Context<Self>) {
        for (place, _) in self.embedded_messages() {
            self.read_place_name(&place, cx);
        }
    }

    pub(crate) fn read_place_name(&mut self, place: &str, cx: &mut Context<Self>) {
        if self.titles.by_place.contains_key(place) {
            return;
        }
        let at = crate::place::address(place);
        self.follow_name_writers(&at, cx);
        (self.titles.by_place).insert(place.to_owned(), Held::unread(at));
        self.ask_place_name(place.to_owned(), cx);
    }

    fn ask_place_name(&mut self, place: String, cx: &mut Context<Self>) {
        let chain = self.session.chain_id.clone();
        let Some(held) = self.titles.by_place.get_mut(&place) else {
            return;
        };
        if !held.may_read_now() {
            return;
        }
        let at = held.asked.clone();
        let asked = cx
            .host()
            .query(conversations_contract::ask::PlaceLabel { at: at.clone() });
        let read = cx.land(asked, move |chat, answered, cx| {
            let answered = match answered {
                Ok(label) => Some(label.map(|label| PlaceName {
                    link: own_link(&chain, &at, &label.path),
                    title: label.title,
                })),
                Err(refusal) => {
                    cx.log_refused("the place's name", &refusal);
                    None
                }
            };
            let Some(held) = chat.titles.by_place.get_mut(&place) else {
                return;
            };
            if held.landed(answered) {
                cx.notify();
            }
            if held.reads_again() {
                chat.ask_place_name(place, cx);
            }
        });
        held.reading = Some(read);
    }

    fn follow_name_writers(&mut self, at: &Address, cx: &mut Context<Self>) {
        let conversations = <conversations_contract::Contract as program::Interface>::NAME;
        let owner = at.resource.program.as_str();
        let title = conversations_contract::ask::Label {
            resource: at.resource.clone(),
        };
        let place = conversations_contract::ask::PlaceLabel { at: at.clone() };
        for writer in [owner, conversations] {
            if self.titles.followed.contains_key(writer) {
                continue;
            }
            let heard = writer.to_owned();
            let follow =
                cx.follow_reads_of(
                    writer,
                    &[&title, &place],
                    move |chat, change, cx| match change {
                        Ok(change) => chat.names_touched(&heard, change.as_ref(), cx),
                        Err(refused) => cx.log_refused("the changes a name follows", &refused),
                    },
                );
            self.titles.followed.insert(writer.to_owned(), follow);
        }
    }

    fn names_touched(&mut self, writer: &str, change: Option<&Change>, cx: &mut Context<Self>) {
        let titles: Vec<String> = (self.titles.by_resource.iter())
            .filter(|(_, held)| {
                let label = conversations_contract::ask::Label {
                    resource: held.asked.clone(),
                };
                touched(&label, writer, change)
            })
            .map(|(key, _)| key.clone())
            .collect();
        let places: Vec<String> = (self.titles.by_place.iter())
            .filter(|(_, held)| {
                let label = conversations_contract::ask::PlaceLabel {
                    at: held.asked.clone(),
                };
                touched(&label, writer, change)
            })
            .map(|(place, _)| place.clone())
            .collect();
        for key in titles {
            self.read_title(key, cx);
        }
        for place in places {
            self.ask_place_name(place, cx);
        }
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
