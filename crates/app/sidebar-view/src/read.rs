//! A press on a row reads every notice its item holds and every involved place lit under it: each
//! conversation is told read through its own newest message (`host.shown`), every thread included.
//! A notice linking elsewhere is the item's pane's to read; the centre's next unread resumes.
use std::collections::BTreeSet;

use conversations_contract::Address;
use view::methods::{ReadPlace, SlotItem, SlotOldestUnread, TellShown};
use view::prelude::*;

#[derive(Default)]
pub(crate) struct Pressed {
    pub(crate) walking: bool,
    pub(crate) again: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Walked {
    Read,
    Waiting,
}

pub(crate) async fn read_through(
    host: &Host,
    items: Vec<SlotItem>,
    involved: Vec<Address>,
) -> Result<Walked, view::host::Error> {
    let mut told = BTreeSet::new();
    let mut walked = Walked::Read;
    for item in items {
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
    for at in involved {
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

async fn head_of(host: &Host, at: &Address) -> Result<Option<u64>, view::host::Error> {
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
