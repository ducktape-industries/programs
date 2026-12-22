//! The places the reader is involved in that hold something past where this device read them: each
//! place the centre keeps a read position of (`host.read_places`), asked of conversations' `Unread`
//! as its position or its head moves, and filed under the item its label names.
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::{Address, ReadPosition, Resource};
use view::Task;
use view::methods::{Change, ReadPlaces, WatchReadPlaces, refusal};
use view::prelude::*;

use crate::Sidebar;
use crate::model::Lit;

/// Each rail program's read positions followed, the places whose answer is due, and those lit.
#[derive(Default)]
pub(crate) struct Involved {
    following: BTreeMap<String, Task<()>>,
    positions: BTreeMap<String, ReadPosition>,
    moved: BTreeSet<String>,
    asking: Option<Task<()>>,
    lit: BTreeMap<String, Lit>,
    stored: Option<conversations_contract::view::Stored>,
}

pub(crate) struct Landed {
    stored: conversations_contract::view::Stored,
    answers: Vec<(String, Option<Lit>)>,
}

impl Sidebar {
    pub(crate) fn follow_read_places(&mut self, cx: &mut Context<Self>) {
        let programs: Vec<String> = (self.rail.rows.iter())
            .map(|row| row.program.clone())
            .filter(|program| !self.involved.following.contains_key(program))
            .collect();
        for program in programs {
            let follow =
                cx.follow::<WatchReadPlaces>(program.clone(), |view, places, cx| match places {
                    Ok(places) => view.places_read(places, cx),
                    Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
                    Err(refused) => cx.log_refused("where each place was read", &refused),
                });
            self.involved.following.insert(program, follow);
        }
    }

    fn places_read(&mut self, places: ReadPlaces, cx: &mut Context<Self>) {
        for place in places.places {
            let position = ReadPosition {
                since: place.since,
                timeline: place.read_to,
                threads: place.threads.into_iter().collect(),
            };
            self.involved.moved.insert(place.conversation.clone());
            self.involved.positions.insert(place.conversation, position);
        }
        self.ask_involved(cx);
    }

    pub(crate) fn conversations_wrote(&self, change: Option<&Change>, at: &Resource) -> bool {
        match (change, &self.involved.stored) {
            (Some(change), Some(stored)) => {
                conversations_contract::view::heads_written(&change.keys, stored).contains(at)
            }
            _ => true,
        }
    }

    pub(crate) fn conversations_moved(&mut self, change: Option<Change>, cx: &mut Context<Self>) {
        let involved = &mut self.involved;
        let heads_moved = match (&change, &involved.stored) {
            (Some(change), Some(stored)) => Some(conversations_contract::view::heads_written(
                &change.keys,
                stored,
            )),
            _ => None,
        };
        let moved = (involved.positions.keys()).filter(|conversation| match &heads_moved {
            None => true,
            Some(resources) => resource_of(conversation).is_some_and(|at| resources.contains(&at)),
        });
        involved.moved.extend(moved.cloned().collect::<Vec<_>>());
        self.ask_involved(cx);
    }

    fn ask_involved(&mut self, cx: &mut Context<Self>) {
        let idle = self.involved.asking.is_none();
        let due = !self.involved.moved.is_empty();
        if !(idle & due) {
            return;
        }
        let moved = std::mem::take(&mut self.involved.moved);
        let asked: Vec<(String, Address, ReadPosition)> = (moved.into_iter())
            .filter_map(|conversation| {
                let at = address_of(&conversation)?;
                let position = self.involved.positions.get(&conversation)?.clone();
                Some((conversation, at, position))
            })
            .collect();
        let stored = self.involved.stored.clone();
        let host = cx.host();
        let asking = async move { lit_of(&host, stored, asked).await };
        let asking = cx.land(asking, |view, landed, cx| view.involved_landed(landed, cx));
        self.involved.asking = Some(asking);
    }

    fn involved_landed(&mut self, landed: Result<Landed, Error>, cx: &mut Context<Self>) {
        self.involved.asking = None;
        match landed {
            Ok(landed) => {
                self.involved.stored = Some(landed.stored);
                for (conversation, lit) in landed.answers {
                    match lit {
                        Some(lit) => self.involved.lit.insert(conversation, lit),
                        None => self.involved.lit.remove(&conversation),
                    };
                }
                let lit = self.involved.lit.values().cloned().collect();
                self.rows.heard_involved(lit);
                self.settle_items(cx);
                self.settle(cx);
                self.walk_pressed(cx);
            }
            Err(refused) => {
                let asked = "which places the reader is involved in hold something unread";
                cx.log_refused(asked, &refused);
            }
        }
        self.ask_involved(cx);
    }
}

async fn lit_of(
    host: &Host,
    stored: Option<conversations_contract::view::Stored>,
    asked: Vec<(String, Address, ReadPosition)>,
) -> Result<Landed, Error> {
    let stored = match stored {
        Some(stored) => stored,
        None => stored_names(host).await?,
    };
    let places = (asked.iter())
        .map(|(_, at, position)| (at.clone(), position.clone()))
        .collect();
    let unread = host
        .query(conversations_contract::ask::Unread { places })
        .await?;
    let mut answers = Vec::new();
    for ((conversation, at, _), unread) in asked.into_iter().zip(unread) {
        let lit = match unread {
            true => filed(host, at).await?,
            false => None,
        };
        answers.push((conversation, lit));
    }
    Ok(Landed { stored, answers })
}

async fn filed(host: &Host, at: Address) -> Result<Option<Lit>, Error> {
    let resource = at.resource.clone();
    let label = host
        .query(conversations_contract::ask::Label { resource })
        .await?;
    Ok(label.map(|label| Lit {
        program: at.resource.program.clone(),
        item: label.path.join("/"),
        at,
    }))
}

async fn stored_names(host: &Host) -> Result<conversations_contract::view::Stored, Error> {
    let names = host
        .query_all(|after| conversations_contract::ask::Renamed {
            page: conversations_contract::PageRequest {
                after,
                ..conversations_contract::PageRequest::every()
            },
        })
        .await?;
    Ok(conversations_contract::view::Stored::of(names))
}

fn address_of(conversation: &str) -> Option<Address> {
    let path: Vec<&str> = conversation.split('/').collect();
    conversations_contract::link::of(&path).map(|(at, _)| at)
}

fn resource_of(conversation: &str) -> Option<Resource> {
    address_of(conversation).map(|at| at.resource)
}
