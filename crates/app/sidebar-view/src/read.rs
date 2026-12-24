//! A press on a row reads every notice its item holds and every involved place lit under it: each
//! conversation is told read through its own newest message (`host.shown`), every thread included.
//! A notice linking elsewhere is the item's pane's to read; the centre's next unread resumes.
use std::collections::BTreeSet;

use conversations_contract::Address;
use view::Task;
use view::methods::{ReadPlace, SlotItem, SlotOldestUnread, SlotUnreadItem, TellShown};
use view::prelude::*;

use crate::Sidebar;

/// What an item holds unread: the centre's rows under it, and the involved places lit under it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Unread {
    pub(crate) rows: Vec<SlotUnreadItem>,
    pub(crate) places: Vec<Address>,
}

impl Unread {
    fn is_none(&self) -> bool {
        self.rows.is_empty() & self.places.is_empty()
    }
}

/// An item pressed that still holds something unread: what its last walk began with, so another
/// begins only once that moved, and the walk under way.
#[derive(Default)]
pub(crate) struct Pressed {
    walked: Option<Unread>,
    walking: Option<Task<()>>,
}

#[derive(Debug, PartialEq, Eq)]
enum Walked {
    Read,
    Waiting,
}

impl Sidebar {
    pub(crate) fn read_notices(&mut self, program: &str, item: &str) {
        let key = (program.to_owned(), item.to_owned());
        self.pressed.entry(key).or_default().walked = None;
    }

    pub(crate) fn walk_pressed(&mut self, cx: &mut Context<Self>) {
        let resting = (self.pressed.iter()).filter(|(_, pressed)| pressed.walking.is_none());
        let resting: Vec<(String, String)> = resting.map(|(key, _)| key.clone()).collect();
        for key in resting {
            let held = self.desk.rows.unread_held(&key.0, &key.1);
            if held.is_none() {
                self.pressed.remove(&key);
                continue;
            }
            let pressed = self.pressed.entry(key.clone()).or_default();
            if pressed.walked.as_ref() == Some(&held) {
                continue;
            }
            pressed.walked = Some(held.clone());
            let host = cx.host();
            let walk = async move { read_through(&host, held).await };
            pressed.walking =
                Some(cx.land(walk, move |view, walked, cx| view.walked(&key, walked, cx)));
        }
    }

    fn walked(
        &mut self,
        key: &(String, String),
        walked: Result<Walked, Error>,
        cx: &mut Context<Self>,
    ) {
        let waits = match walked {
            Ok(walked) => walked == Walked::Waiting,
            Err(refused) => {
                cx.log_refused("reading the pressed item's notices", &refused);
                false
            }
        };
        if !waits {
            self.pressed.remove(key);
        } else if let Some(pressed) = self.pressed.get_mut(key) {
            pressed.walking = None;
        }
        cx.notify();
    }
}

async fn read_through(host: &Host, held: Unread) -> Result<Walked, Error> {
    let mut told = BTreeSet::new();
    let mut walked = Walked::Read;
    for row in held.rows {
        let item = SlotItem {
            program: row.program,
            item: row.item,
        };
        while let Some(link) = host.ask::<SlotOldestUnread>(item.clone()).await? {
            let Some(at) = conversation_of(&link) else {
                walked = Walked::Waiting;
                break;
            };
            let place = conversations_contract::link::path(&at, None).join("/");
            if !told.insert(place.clone()) {
                break;
            }
            let Some(head) = head_of(host, &at).await? else {
                break;
            };
            let read = ReadPlace {
                conversation: place,
                read_to: head,
                threads: Vec::new(),
                since: head,
            };
            host.ask::<TellShown>(read).await?;
        }
    }
    for at in held.places {
        let place = conversations_contract::link::path(&at, None).join("/");
        if !told.insert(place.clone()) {
            continue;
        }
        let Some(head) = head_of(host, &at).await? else {
            continue;
        };
        let read = ReadPlace {
            conversation: place,
            read_to: head,
            threads: Vec::new(),
            since: head,
        };
        host.ask::<TellShown>(read).await?;
    }
    Ok(walked)
}

async fn head_of(host: &Host, at: &Address) -> Result<Option<u64>, Error> {
    if at.anchor.is_empty() {
        let asked = conversations_contract::ask::Newest {
            resources: vec![at.resource.clone()],
        };
        let newest = host.query(asked).await?;
        return Ok(newest.into_iter().next().map(|(_, head, _)| head));
    }
    let asked = conversations_contract::ask::PartHeads {
        resource: at.resource.clone(),
        parts: vec![at.anchor.clone()],
        page: conversations_contract::PageRequest::first(1),
    };
    let heads = host.query(asked).await?;
    Ok(heads.items.into_iter().next().map(|part| part.head))
}

fn conversation_of(link: &str) -> Option<Address> {
    let link = ducklink::Link::parse(link).ok()?;
    if link.program != conversations_contract::PROGRAM {
        return None;
    }
    let tail: Vec<&str> = link.tail.iter().map(String::as_str).collect();
    let (at, seq) = conversations_contract::link::of(&tail)?;
    seq.map(|_| at)
}
