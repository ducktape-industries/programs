//! The huddles a room shows: the call live in the open room and in each of its open threads, and
//! the rooms of the list holding one, as the program that fills `calls` says them, followed while those
//! places are shown. Where none does, nothing of it shows.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::open::Open;
use calls_trait::{Address, Held};
use view::Seat;
use view::methods::{LinkPlace, LinkVisit, Visit};
use view::prelude::*;

use crate::place::in_thread;
use crate::{Chat, words};

/// The huddle live at a place: how many are in it, and whether the reader is one of them.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Here {
    pub(crate) joined: u64,
    pub(crate) has_reader: bool,
}

#[derive(Default)]
pub(crate) struct Huddles {
    pub(crate) room: Option<Here>,
    pub(crate) threads: BTreeMap<u64, Here>,
    pub(crate) live: BTreeSet<String>,
    program: Seat,
    asked: Option<Asked>,
    answers_as: Option<String>,
    following: Option<Task<()>>,
    opening: Option<Task<()>>,
}

impl Huddles {
    pub(crate) fn runs(&self) -> bool {
        self.program.program().is_some()
    }
}

impl Chat {
    /// Whether a place with the huddle `live` in it offers one: huddle starts a call only where the
    /// reader may post, one live there already is still offered, and nobody joins without an account.
    pub(crate) fn offers_huddle(&self, live: Option<&Here>) -> bool {
        let is_open = live.is_some() | self.may_post();
        self.huddles.runs() & self.holds_account() & is_open
    }
}

/// The places last asked about, and for whom: the open room, its open threads' roots and the
/// list's rooms.
#[derive(Clone, PartialEq)]
struct Asked {
    reader: Option<u64>,
    room: Option<String>,
    threads: Vec<u64>,
    channels: Rc<Vec<String>>,
}

impl Asked {
    /// Every place asked: a room, or a thread of the open one by its root.
    fn places(&self) -> Vec<(String, Option<u64>)> {
        let open = self.room.iter();
        let roots = std::iter::once(None).chain(self.threads.iter().copied().map(Some));
        let open = open.flat_map(|room| roots.clone().map(move |root| (room.clone(), root)));
        let listed = self.channels.iter().map(|room| (room.clone(), None));
        open.chain(listed).collect()
    }
}

/// The huddles live in the places asked.
#[derive(Clone, PartialEq)]
struct Live {
    room: Option<Here>,
    threads: BTreeMap<u64, Here>,
    channels: BTreeSet<String>,
}

async fn live_in(host: Host, asked: Asked) -> Result<Live, Error> {
    let places = asked.places();
    let at = places.iter().map(|(room, root)| in_thread(room, *root));
    let held = calls_trait::ask::At {
        places: at.collect(),
    };
    let held = host.query(held).await?;
    let is_reader = |account: &u64| asked.reader == Some(*account);
    let here = |held: Held| Here {
        joined: held.joined.len() as u64,
        has_reader: held.joined.iter().any(is_reader),
    };
    let held = places.into_iter().zip(held);
    let live: BTreeMap<_, _> = held
        .filter_map(|(at, held)| {
            let live = held?.read().map(here);
            Some((at, live.filter(|live| live.joined > 0)?))
        })
        .collect();
    let there = |root: Option<u64>| {
        let room = asked.room.clone()?;
        live.get(&(room, root)).copied()
    };
    let threads = asked.threads.iter();
    Ok(Live {
        room: there(None),
        threads: threads
            .filter_map(|root| Some((*root, there(Some(*root))?)))
            .collect(),
        channels: (asked.channels.iter())
            .filter(|room| live.contains_key(&((*room).clone(), None)))
            .cloned()
            .collect(),
    })
}

/// The path that opens the huddle at a place, or starts one there.
async fn way_to(host: &Host, at: Address) -> Result<Vec<String>, Error> {
    let places = vec![at];
    let held = host.query(calls_trait::ask::At { places }).await?;
    let held = held.iter().flatten().find_map(Open::read);
    held.map(|held| held.path)
        .ok_or_else(|| Error::new("not_found", as_is!("no call can be held here")))
}

/// The control that opens a place's huddle: start one, join the one live, or go back to the one
/// the reader is in.
pub(crate) fn label(live: Option<&Here>) -> String {
    match live {
        Some(live) if live.has_reader => words::RETURN_TO_HUDDLE.to_owned(),
        Some(live) => words::join_huddle(live.joined),
        None => words::HUDDLE.to_owned(),
    }
}

/// The line under a room's name while a huddle is live in it.
pub(crate) fn line(live: &Here) -> String {
    match live.has_reader {
        true => words::in_this_huddle(live.joined),
        false => words::huddle_live(live.joined),
    }
}

impl Chat {
    pub(crate) fn follow_huddle(&mut self, cx: &mut Context<Self>) {
        cx.follow_seat(
            self,
            calls_trait::NAME,
            |chat| &mut chat.huddles.program,
            Self::huddle_answered,
        );
    }

    fn huddle_answered(&mut self, cx: &mut Context<Self>) {
        let answers_as = self.huddles.program.program().map(str::to_owned);
        if answers_as == self.huddles.answers_as {
            return;
        }
        self.huddles = Huddles {
            program: std::mem::take(&mut self.huddles.program),
            answers_as,
            ..Huddles::default()
        };
        cx.notify();
    }

    pub(crate) fn settle_huddles(&mut self, cx: &mut Context<Self>) {
        if !self.huddles.runs() {
            return;
        }
        let room = self.room.as_ref().map(|room| room.id.clone());
        let threads: Vec<u64> = self.room.iter().filter_map(|room| room.thread).collect();
        let asked = Asked {
            reader: self.my_account(),
            room,
            threads,
            channels: self.laid.channels(),
        };
        if self.huddles.asked.as_ref() == Some(&asked) {
            return;
        }
        let moved = self
            .huddles
            .asked
            .as_ref()
            .is_some_and(|before| before.room != asked.room || before.threads != asked.threads);
        if moved {
            self.huddles.room = None;
            self.huddles.threads.clear();
        }
        self.huddles.asked = Some(asked.clone());
        let following = cx.keep(
            move |_, reading| live_in(reading.host(), asked.clone()),
            |chat, live, cx| {
                let live = match live {
                    Ok(live) => live,
                    Err(refusal) => return cx.log_refused("the huddles live here", &refusal),
                };
                chat.huddles.room = live.room;
                chat.huddles.threads = live.threads;
                chat.huddles.live = live.channels;
                cx.notify();
            },
        );
        self.huddles.following = Some(following);
    }

    pub(crate) fn opens_huddles_room(&self) -> bool {
        let stands = |room: &crate::state::Room| self.info(&room.id).is_some();
        self.huddles.opening.is_some() && !self.room.as_ref().is_some_and(stands)
    }

    /// The huddle of the open room, or of its thread under `root`, in a window of its own, whose view
    /// joins the call live there or starts one.
    pub(crate) fn open_huddle(&mut self, root: Option<u64>, cx: &mut Context<Self>) {
        let Some(room) = &self.room else {
            return;
        };
        let Some(program) = self.huddles.program.program().map(str::to_owned) else {
            return;
        };
        let at = in_thread(&room.id, root);
        let chain = self.session.chain_id.clone();
        if self.huddles.opening.is_some() {
            return;
        }
        let first = self.dm_to_open(&room.id);
        self.notice.clear();
        let host = cx.host().clone();
        let opened = async move {
            if let Err(said) = crate::posting::open_dm(&host, first).await {
                return Ok(Some(said));
            }
            let way = way_to(&host, at).await?;
            let way: Vec<&str> = way.iter().map(String::as_str).collect();
            let link = ducklink::mint(&chain, &program, &way);
            let link =
                link.ok_or_else(|| Error::new("not_found", as_is!("no link leads there")))?;
            let window = Visit::to(link, LinkPlace::Window);
            host.ask::<LinkVisit>(window).await.map(|()| None)
        };
        let opening = cx.land(opened, |chat, opened, cx| {
            chat.huddles.opening = None;
            match opened {
                Ok(None) => {}
                Ok(Some(said)) => chat.notice = said,
                Err(refusal) => cx.log_refused("the huddle's window", &refusal),
            }
            cx.notify();
        });
        self.huddles.opening = Some(opening);
        cx.notify();
    }
}
