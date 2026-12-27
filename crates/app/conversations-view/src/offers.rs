//! Which linked things ask the reader for an answer they can give on the link's card: one that waits
//! on the reader (`link_standings`) and whose program offers the reader something to do on it
//! (`link_actions`). Its card opens by itself, once, unless another such card still wants its answer or
//! the conversation is itself shown in a card, where it would take the room of what is asked around it.
use std::collections::{BTreeMap, BTreeSet};

use futures::future::join_all;
use serde::{Deserialize, Serialize};
use serde_json::json;
use view::Task;
use view::methods::NamedChanges;
use view::prelude::*;

use crate::Conversation;
use crate::program_schema::Failed;
use crate::quoting::QUOTED_SOURCE;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Offers {
    reader: Option<u64>,
    #[serde(skip)]
    known: BTreeMap<String, Offer>,
    /// Which of these cards the reader opened or folded, kept while its rows come and go.
    chosen: BTreeMap<String, bool>,
    #[serde(skip)]
    reading: Option<Task<()>>,
    #[serde(skip)]
    asked_again_on: BTreeMap<String, Task<()>>,
}

/// What the program of a thing that waited on the reader offered the reader on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Offer {
    /// The read failed; it is asked again once the program changes.
    Unread,
    Nothing,
    /// An answer to give on the card, and whether the card came open by itself.
    Answer {
        came_open: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stands {
    pub(crate) whole: bool,
    pub(crate) open: bool,
}

impl Conversation {
    pub(crate) fn settle_offers(&mut self, cx: &mut Context<Self>) {
        let Some(reader) = self.my_account() else {
            return;
        };
        if self.offers.reader != Some(reader) {
            self.offers = Offers {
                reader: Some(reader),
                ..Offers::default()
            };
            cx.notify();
        }
        let linked = self.linked().clone();
        let linked = linked.get();
        let shown = linked.asked();
        (self.offers.known).retain(|link, _| shown.binary_search(link).is_ok());
        if self.offers.reading.is_some() {
            return;
        }
        let unread = shown
            .iter()
            .filter(|link| !self.offers.known.contains_key(*link));
        let waiting: Vec<String> = unread
            .filter(|link| self.waits_on(link, reader))
            .cloned()
            .collect();
        if waiting.is_empty() {
            return;
        }
        let host = cx.host();
        let read = async move {
            let each = waiting.into_iter().map(|link| {
                let host = host.clone();
                async move {
                    let offered = offers_something(&host, &link, reader).await;
                    (link, offered)
                }
            });
            Ok(join_all(each).await)
        };
        self.offers.reading = Some(cx.land(read, |chat, read, cx| {
            chat.offers_landed(read.unwrap_or_default(), cx);
        }));
    }

    fn offers_landed(&mut self, read: Vec<(String, Result<bool, Failed>)>, cx: &mut Context<Self>) {
        self.offers.reading = None;
        let is_in_a_card = self.is_in_a_card();
        let one_still_wants_its_answer = self.offers.reader.is_some_and(|reader| {
            let mut known = self.offers.known.keys();
            known.any(|link| self.offer_stands(link).open && self.waits_on(link, reader))
        });
        let offer = |offered: Result<bool, Failed>| match offered {
            Ok(true) => Offer::Answer {
                came_open: !is_in_a_card && !one_still_wants_its_answer,
            },
            Ok(false) => Offer::Nothing,
            Err(Failed) => Offer::Unread,
        };
        let read = read.into_iter().map(|(link, it)| (link, offer(it)));
        self.offers.known.extend(read);
        self.follow_unread_offers(cx);
        self.settle_offers(cx);
        cx.notify();
    }

    fn follow_unread_offers(&mut self, cx: &mut Context<Self>) {
        let known = self.offers.known.iter();
        let unread: BTreeSet<String> = known
            .filter(|(_, offer)| **offer == Offer::Unread)
            .filter_map(|(link, _)| program_of(link))
            .collect();
        (self.offers.asked_again_on).retain(|program, _| unread.contains(program));
        for program in unread {
            if self.offers.asked_again_on.contains_key(&program) {
                continue;
            }
            let changed = program.clone();
            let follow = cx.follow::<NamedChanges>(program.clone(), move |chat, change, cx| {
                if change.is_err() {
                    return;
                }
                chat.offers.known.retain(|link, offer| {
                    *offer != Offer::Unread || program_of(link).as_ref() != Some(&changed)
                });
                chat.settle_offers(cx);
            });
            self.offers.asked_again_on.insert(program, follow);
        }
    }

    pub(crate) fn offer_stands(&self, link: &str) -> Stands {
        let Some(Offer::Answer { came_open }) = self.offers.known.get(link) else {
            return Stands::default();
        };
        let chosen = self.offers.chosen.get(link);
        Stands {
            whole: true,
            open: *chosen.unwrap_or(came_open),
        }
    }

    pub(crate) fn card_open(&self, key: &str, link: &str) -> bool {
        self.opened(key) || (!is_quoted(key) && self.offer_stands(link).open)
    }

    pub(crate) fn toggle_card(&mut self, key: &str, link: &str, cx: &mut Context<Self>) -> bool {
        if is_quoted(key) || !self.offer_stands(link).whole {
            return self.toggle_opened(key, cx);
        }
        let opens = !self.card_open(key, link);
        self.offers.chosen.insert(link.to_owned(), opens);
        if self.opened(key) != opens {
            self.toggle_opened(key, cx);
        }
        cx.notify();
        opens
    }
}

fn is_quoted(key: &str) -> bool {
    key.contains(QUOTED_SOURCE)
}

fn program_of(link: &str) -> Option<String> {
    ducklink::Link::parse(link).ok().map(|link| link.program)
}

const ACTIONS: &str = "link_actions";

async fn offers_something(host: &view::Host, link: &str, reader: u64) -> Result<bool, Failed> {
    let Ok(link) = ducklink::Link::parse(link) else {
        return Ok(false);
    };
    let asked = json!({"path": link.tail, "reader": reader});
    let reply = crate::program_schema::ask(host, &link.program, ACTIONS, asked).await?;
    let offered = reply.as_ref().and_then(|it| it.get(ACTIONS));
    let offered = offered.and_then(serde_json::Value::as_array);
    Ok(offered.is_some_and(|actions| !actions.is_empty()))
}
