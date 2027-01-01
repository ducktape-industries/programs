//! A press on a row puts out the light of every notice and involved place its item holds: each
//! conversation is told read through its newest message (`host.shown`), threads included, and nothing of
//! it looked at, so its notices stay for the person to find them by. A notice linking elsewhere is the
//! item's pane's to read, and one of a message not listed yet waits until it is.
use std::collections::BTreeMap;

use futures::future::try_join_all;
use messaging_trait::{Address, PageRequest, Places};
use view::Task;
use view::methods::{ReadPlace, SlotItem, SlotOldestUnread, SlotUnreadItem, TellShown, Unseen};
use view::prelude::*;
use view::renamed::Renames;

use crate::Sidebar;

/// What shows as new under an item: the centre's rows under it, and the involved places lit under it.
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
/// begins only once that moved, the walk under way, and the conversation it waits for.
#[derive(Default)]
pub(crate) struct Pressed {
    walked: Option<Unread>,
    walking: Option<Task<()>>,
    awaiting: Option<Task<()>>,
}

#[derive(Debug, PartialEq, Eq)]
enum Walked {
    Read,
    /// for the item's pane to read the rest, or for a conversation to list one of these
    Waiting(Vec<(Address, u64)>),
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
            pressed.awaiting = None;
            let host = cx.host();
            let renames: Renames = (*self.desk.rows.names).clone().into_iter().collect();
            let walk = async move { read_through(&host, &renames, held).await };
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
        let awaiting = match walked {
            Ok(Walked::Waiting(ahead)) => {
                let is_ahead = !ahead.is_empty();
                is_ahead.then(|| Self::await_listed(key.clone(), ahead, cx))
            }
            Ok(Walked::Read) => {
                self.pressed.remove(key);
                return cx.notify();
            }
            Err(refused) => {
                cx.log_refused("reading the pressed item's notices", &refused);
                self.pressed.remove(key);
                return cx.notify();
            }
        };
        if let Some(pressed) = self.pressed.get_mut(key) {
            pressed.walking = None;
            pressed.awaiting = awaiting;
        }
        cx.notify();
    }

    fn await_listed(
        key: (String, String),
        ahead: Vec<(Address, u64)>,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let asked = ahead.clone();
        cx.keep(
            move |_, reading| {
                let (host, asked) = (reading.host(), asked.clone());
                async move { try_join_all(asked.iter().map(|(at, _)| head_of(&host, at))).await }
            },
            move |view, heads, cx| {
                let heads = match heads {
                    Ok(heads) => heads,
                    Err(refused) => {
                        return cx.log_refused(
                            "whether the messages pressed notices name are listed",
                            &refused,
                        );
                    }
                };
                let mut each = heads.iter().zip(&ahead);
                let one_is_listed = each.any(|(head, (_, seq))| *head >= Some(*seq));
                if !one_is_listed {
                    return;
                }
                if let Some(pressed) = view.pressed.get_mut(&key) {
                    pressed.walked = None;
                }
                cx.notify();
            },
        )
    }
}

async fn read_through(host: &Host, renames: &Renames, held: Unread) -> Result<Walked, Error> {
    let keeper = host.seat(messaging_trait::NAME).await?;
    let mut told: BTreeMap<String, u64> = BTreeMap::new();
    let (mut elsewhere, mut ahead) = (false, Vec::new());
    for row in held.rows {
        let item = SlotItem {
            program: row.program,
            item: row.item,
        };
        while let Some(link) = host.ask::<SlotOldestUnread>(item.clone()).await? {
            let Some((at, seq)) = message_of(&link, renames, &keeper) else {
                elsewhere = true;
                break;
            };
            let place = place_of(&at);
            let read_before = told.get(&place).copied();
            let head = match read_before {
                Some(head) => head,
                None => read_to_the_newest(host, &at).await?,
            };
            told.insert(place, head);
            if seq > head {
                ahead.push((at, seq));
                break;
            }
            if read_before.is_some() {
                break;
            }
        }
    }
    for at in held.places {
        if !told.contains_key(&place_of(&at)) {
            read_to_the_newest(host, &at).await?;
        }
    }
    let waits = elsewhere | !ahead.is_empty();
    Ok(match waits {
        true => Walked::Waiting(ahead),
        false => Walked::Read,
    })
}

async fn read_to_the_newest(host: &Host, at: &Address) -> Result<u64, Error> {
    let Some(head) = head_of(host, at).await? else {
        return Ok(0);
    };
    let read = ReadPlace {
        conversation: place_of(at),
        read_to: head,
        threads: Vec::new(),
        since: head,
        unseen: Unseen::through(head),
    };
    host.ask::<TellShown>(read).await?;
    Ok(head)
}

fn place_of(at: &Address) -> String {
    messaging_trait::link::path(at, None).join("/")
}

async fn head_of(host: &Host, at: &Address) -> Result<Option<u64>, Error> {
    let asked = messaging_trait::ask::Heads {
        of: Places::one(at.clone()),
        page: PageRequest::first(1),
    };
    let heads = host.query(asked).await?.items;
    let head = heads.first().and_then(|head| head.read());
    Ok(head.and_then(|head| head.newest))
}

/// The message a link names and the place it is read at, whichever thread of it the link names, where the
/// program `keeper` keeps what is said.
fn message_of(link: &str, renames: &Renames, keeper: &str) -> Option<(Address, u64)> {
    let link = ducklink::Link::parse(link).ok()?;
    if renames.now(&link.program) != keeper {
        return None;
    }
    let tail: Vec<&str> = link.tail.iter().map(String::as_str).collect();
    let (at, seq) = messaging_trait::link::of(&tail)?;
    seq.map(|seq| (at.threaded(None), seq))
}
