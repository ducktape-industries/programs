//! Who else is on the open page now and on which block: each person's view says its own over the
//! page's live tracks, never on chain, and hears the others'. An agent opens no page: its work shows
//! at the block it answers for (`working.rs`) and in each edit as it lands (`fresh.rs`).
use std::collections::BTreeMap;

use pages_contract::presence::{self, Here, Presence, Said};
use pages_contract::{BlockId, Editor, PageId};
use view::live::{DEFAULT_PRIORITY, Received, Track};
use view::methods::{LiveStart, refusal};
use view::prelude::*;

use crate::Pages;
use crate::doc::Doc;
use crate::focus::Words;
use crate::page_lines::{Beside, Line, beside};

/// Another person as they are drawn beside a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Person {
    pub(crate) account: u64,
    pub(crate) editing: bool,
}

struct Saying {
    room: String,
    track: Track<Said>,
    here: Here,
}

impl Saying {
    fn says(&mut self, here: Here, host: &Host) {
        self.here = here;
        self.track.next_group(host);
        self.track.send(host, &Said::of(&here));
    }
}

struct Other {
    here: Option<Here>,
    turn: u64,
    _hearing: Task<()>,
}

/// How far a press that hides or shows one's place has come.
#[derive(Default, PartialEq)]
enum Turning {
    #[default]
    No,
    Sent,
    Landed,
}

#[derive(Default)]
pub(crate) struct Present {
    room: Reread<Option<Presence>>,
    said: Option<Saying>,
    naming: Option<Task<()>>,
    name: Option<String>,
    watch: Option<(String, Task<()>)>,
    others: BTreeMap<(u64, String), Other>,
    turns: u64,
    turning: Turning,
}

impl Present {
    fn leaves_room(&mut self) {
        self.room = Reread::default();
        self.turning = Turning::No;
        self.said = None;
        self.watch = None;
        self.others.clear();
    }

    fn people(&self) -> BTreeMap<u64, Here> {
        let heard = self.others.iter();
        latest(heard.filter_map(|((by, _), other)| Some((*by, other.turn, other.here?))))
    }
}

fn latest(heard: impl IntoIterator<Item = (u64, u64, Here)>) -> BTreeMap<u64, Here> {
    let mut latest: BTreeMap<u64, (u64, Here)> = BTreeMap::new();
    for (by, turn, here) in heard {
        let held = latest.entry(by).or_insert((turn, here));
        if held.0 < turn {
            *held = (turn, here);
        }
    }
    let place = |(by, (_, here))| (by, here);
    latest.into_iter().map(place).collect()
}

fn heard_at_or_above(doc: &Doc, row: BlockId, block: BlockId) -> Option<BlockId> {
    let is_heard = |id: &BlockId| doc.sync.heard.nodes().contains_key(id);
    if is_heard(&block) {
        return Some(block);
    }
    let order = doc.order();
    let at = order.iter().position(|id| *id == row)?;
    order[..=at].iter().rev().copied().find(is_heard)
}

async fn read(
    host: Host,
    open: Option<PageId>,
    me: Option<u64>,
) -> Result<Option<Presence>, Error> {
    let (Some(page), Some(account)) = (open, me) else {
        return Ok(None);
    };
    let presence = (host.query(pages_contract::ask::Presence { page, account })).await?;
    Ok(presence.and_then(|presence| presence.read()))
}

impl Pages {
    pub(crate) fn read_presence(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.open_page.present.room,
            |view, reading| read(reading.host(), view.shown_page(), view.me),
            Self::read_presence,
            Self::presence_is_read,
        );
    }

    fn presence_is_read(&mut self, cx: &mut Context<Self>) {
        let turning = &mut self.open_page.present.turning;
        if *turning == Turning::Landed {
            *turning = Turning::No;
            cx.notify();
        }
        self.settle_here(cx);
    }

    pub(crate) fn seen_on_screen(&mut self, is_on_screen: bool, cx: &mut Context<Self>) {
        self.is_on_screen = is_on_screen;
        self.settle_here(cx);
        cx.notify();
    }

    pub(crate) fn shows_my_place(&self) -> Option<bool> {
        let presence = self.open_page.present.room.ready()?.as_ref()?;
        Some(presence.shown)
    }

    pub(crate) fn turn_my_place(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.shows_my_place() else {
            return;
        };
        self.open_page.present.turning = Turning::Sent;
        cx.notify();
        let op = pages_contract::Op::ShowPlace { shown: !shown };
        let host = cx.host();
        let sent = async move {
            let answer = host.ask::<Submit<::pages_contract::Contract>>(op).await;
            host.ended(::pages_contract::PROGRAM, answer).await
        };
        cx.hear(sent, |view, ended, cx| {
            if let Some(said) = design::ended(&ended) {
                view.open_page.present.turning = Turning::No;
                view.note = Some(said);
                cx.notify();
                return;
            }
            let present = &mut view.open_page.present;
            present.turning = Turning::Landed;
            present.room = present.room.set_aside();
            view.read_presence(cx);
        })
        .detach();
    }

    pub(crate) fn is_turning_my_place(&self) -> bool {
        self.open_page.present.turning != Turning::No
    }

    fn my_place(&self) -> Option<Here> {
        let doc = self.doc.as_ref()?;
        let laid = doc.laid();
        let seen = self.open_page.contents.seen_of(doc.page.id)?;
        let is_seen = |block: BlockId| {
            let place = laid.place(block);
            place.is_some_and(|place| seen.contains(&place.line))
        };
        let caret = self
            .open_page
            .focus
            .caret()
            .filter(|words| is_seen(words.block));
        let at_caret = caret.and_then(|Words { row, block }| heard_at_or_above(doc, row, block));
        if let Some(block) = at_caret {
            return Some(Here {
                block,
                editing: true,
            });
        }
        let middle = seen.start + seen.len() / 2;
        let above = laid.lines.iter().take(middle + 1).rev();
        let block = above.copied().find_map(|line| match line {
            Line::Block(id) => heard_at_or_above(doc, id, id),
            Line::Table(id, line) => heard_at_or_above(doc, id, line),
            Line::End => None,
        })?;
        Some(Here {
            block,
            editing: false,
        })
    }

    pub(crate) fn settle_here(&mut self, cx: &mut Context<Self>) {
        let presence = (self.open_page.present.room.ready().cloned().flatten())
            .filter(|_| self.is_on_screen & self.doc.is_some());
        let mine = (presence.as_ref())
            .filter(|presence| presence.shown)
            .map(|presence| presence.room.clone());
        self.hear_others(presence.map(|presence| presence.room), cx);
        self.say_mine(mine, cx);
    }

    fn say_mine(&mut self, room: Option<String>, cx: &mut Context<Self>) {
        let held = self.open_page.present.said.as_ref().map(|said| &said.room);
        if held != room.as_ref() {
            self.open_page.present.said = None;
        }
        let (Some(room), Some(account), Some(here)) = (room, self.me, self.my_place()) else {
            return;
        };
        let host = cx.host();
        if let Some(said) = &mut self.open_page.present.said {
            if said.here != here {
                said.says(here, &host);
            }
            return;
        }
        let Some(name) = self.open_page.present.name.take() else {
            return self.name_my_track(cx);
        };
        let request = LivePublish {
            track: LiveTrack {
                room: room.clone(),
                name: presence::track(account, &name),
            },
            mode: LiveMode::Stream,
            priority: DEFAULT_PRIORITY,
        };
        let track = Track::publish(cx, request, |view: &mut Self, item, cx| {
            view.heard_of_mine(item, cx)
        });
        let mut saying = Saying { room, track, here };
        saying.says(here, &host);
        self.open_page.present.said = Some(saying);
    }

    fn name_my_track(&mut self, cx: &mut Context<Self>) {
        if self.open_page.present.naming.is_some() {
            return;
        }
        let random = cx.host().ask::<HostRandom>(32);
        self.open_page.present.naming = Some(cx.land(random, |view, random, cx| {
            view.open_page.present.naming = None;
            match random {
                Ok(bytes) => {
                    view.open_page.present.name = Some(abi::hex(&bytes));
                    view.settle_here(cx);
                }
                Err(refusal) => cx.log_refused("a name for my live track", &refusal),
            }
        }));
    }

    fn heard_of_mine(&mut self, item: Result<Publishing, Error>, cx: &mut Context<Self>) {
        match item {
            Ok(Publishing::Waiting) => {}
            Ok(Publishing::Subscribers(_) | Publishing::Cut { .. }) => {
                let host = cx.host();
                if let Some(said) = &mut self.open_page.present.said {
                    said.says(said.here, &host);
                }
            }
            Err(refusal) => {
                self.live_refused(&view::Words::as_is("my place on the page"), &refusal, cx)
            }
        }
    }

    fn live_refused(&mut self, what: &str, refusal: &Error, cx: &mut Context<Self>) {
        cx.log_refused(what, refusal);
        if refusal.code == refusal::NOT_GRANTED {
            self.open_page.present.leaves_room();
            self.read_presence(cx);
        }
    }

    fn hear_others(&mut self, room: Option<String>, cx: &mut Context<Self>) {
        let held = self.open_page.present.watch.as_ref().map(|(room, _)| room);
        if held == room.as_ref() {
            return;
        }
        self.open_page.present.watch = None;
        self.open_page.present.others.clear();
        let Some(room) = room else { return };
        let watched = room.clone();
        let task = cx.follow::<LiveTracks>(room.clone(), move |view, item, cx| {
            match item {
                Ok(Watching::Waiting) => {
                    view.open_page.present.others.clear();
                    view.open_room(cx);
                }
                Ok(Watching::Announce(item)) => view.announced(&watched, item, cx),
                Err(refusal) => {
                    view.open_page.present.others.clear();
                    view.live_refused(&view::Words::as_is("who is on the page"), &refusal, cx);
                }
            }
            cx.notify();
        });
        self.open_page.present.watch = Some((room, task));
    }

    fn open_room(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        let op = pages_contract::Op::PrepareLive { page };
        let sent = (cx.host().unfelt()).ask::<Submit<::pages_contract::Contract>>(op);
        cx.land(sent, |_, answer, cx| {
            if let Some(said) = design::failure(&answer) {
                cx.host().log(format!("the page's live room: {said}"));
            }
        })
        .detach();
    }

    fn announced(&mut self, room: &str, item: LiveAnnounce, cx: &mut Context<Self>) {
        let says_a_place = presence::says_the_place_of(&item.name, item.by);
        if !says_a_place | (Some(item.by) == self.me) {
            return;
        }
        let key = (item.by, item.name.clone());
        self.open_page.present.others.remove(&key);
        if !item.up {
            return;
        }
        let request = LiveSubscribe {
            track: LiveTrack {
                room: room.to_owned(),
                name: item.name,
            },
            from: LiveStart::Latest,
        };
        let of = key.clone();
        let hearing = view::live::subscribe(cx, request, move |view: &mut Self, item, cx| {
            view.heard_place(&of, item, cx)
        });
        let other = Other {
            here: None,
            turn: 0,
            _hearing: hearing,
        };
        self.open_page.present.others.insert(key, other);
    }

    fn heard_place(
        &mut self,
        of: &(u64, String),
        item: Result<Received<Said>, Error>,
        cx: &mut Context<Self>,
    ) {
        let here = match item {
            Ok(Received::Object { value, .. }) => value.read(),
            Ok(Received::Waiting | Received::Opened { .. } | Received::GroupEnd { .. }) => return,
            Err(refusal) => {
                cx.log_refused("where someone is on the page", &refusal);
                None
            }
        };
        self.open_page.present.turns += 1;
        let turn = self.open_page.present.turns;
        let Some(other) = self.open_page.present.others.get_mut(of) else {
            return;
        };
        other.turn = turn;
        if other.here != here {
            other.here = here;
            cx.notify();
        }
    }

    pub(crate) fn people_editing(&self) -> Vec<Editor> {
        (self.open_page.present.people().into_iter())
            .filter(|(_, here)| here.editing)
            .map(|(by, here)| Editor {
                block: here.block,
                by,
            })
            .collect()
    }

    pub(crate) fn people_here(&self) -> BTreeMap<Beside, Vec<Person>> {
        let mut found: BTreeMap<Beside, Vec<Person>> = BTreeMap::new();
        let Some(doc) = &self.doc else { return found };
        for (account, here) in self.open_page.present.people() {
            let Some(at) = beside(doc.around(here.block), here.block) else {
                continue;
            };
            let editing = here.editing;
            let person = Person { account, editing };
            found.entry(at).or_default().push(person);
        }
        found
    }
}

#[cfg(test)]
mod tests;
