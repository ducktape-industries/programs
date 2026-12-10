//! The huddles a room shows: the call live in the open room and in each of its open threads, and
//! the rooms of the list holding one, as huddle says them, read again when the asked places
//! change or huddle writes. On a network that does not run huddle, nothing of it shows.
use std::collections::{BTreeMap, BTreeSet};

use huddle::{Place, Placed};
use view::methods::{LinkWindow, NamedChanges};
use view::prelude::*;

use crate::{Chat, words};

#[derive(Default)]
pub(crate) struct Huddles {
    pub(crate) room: Option<Placed>,
    pub(crate) threads: BTreeMap<u64, Placed>,
    pub(crate) live: BTreeSet<String>,
    program: Program,
    asked: Option<Asked>,
    following: Option<Task<()>>,
}

/// Whether huddle runs on this network, as programs answers it.
#[derive(Default, Clone, PartialEq)]
enum Program {
    #[default]
    Unasked,
    Asking,
    Runs(String),
    Absent,
    Refused,
}

impl Huddles {
    pub(crate) fn runs(&self) -> bool {
        matches!(self.program, Program::Runs(_))
    }
}

/// The places last asked of huddle: the open room, its open threads' roots and the list's rooms.
#[derive(Clone, PartialEq)]
struct Asked {
    room: Option<String>,
    threads: Vec<u64>,
    channels: Vec<String>,
}

/// The control that opens a place's huddle: start one, or join the one live.
pub(crate) fn label(placed: Option<&Placed>) -> String {
    match placed {
        Some(placed) => words::join_huddle(placed.joined),
        None => words::HUDDLE.to_owned(),
    }
}

impl Chat {
    pub(crate) fn settle_huddles(&mut self, cx: &mut Context<Self>) {
        let program = match &self.huddles.program {
            Program::Unasked => return self.ask_whether_huddle_runs(cx),
            Program::Asking | Program::Absent | Program::Refused => return,
            Program::Runs(program) => program.clone(),
        };
        if self.huddles.following.is_none() {
            let follow = cx.follow::<NamedChanges>(program, |chat, change, cx| {
                if change.is_ok() {
                    chat.huddles.asked = None;
                    chat.settle_huddles(cx);
                    cx.notify();
                }
            });
            self.huddles.following = Some(follow);
        }
        let room = self.room.as_ref().map(|room| room.id.clone());
        let threads = self
            .room
            .iter()
            .flat_map(|room| room.threads.keys().copied());
        let threads: Vec<u64> = threads.collect();
        let channels = self
            .room_list()
            .channels
            .iter()
            .map(|info| info.channel.id.clone())
            .collect();
        let asked = Asked {
            room,
            threads,
            channels,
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
        let host = cx.host();
        let reading = asked.clone();
        let read = async move {
            let mut room = None;
            let mut threads = BTreeMap::new();
            if let Some(channel) = reading.room {
                let here = Place {
                    channel: channel.clone(),
                    thread: None,
                };
                room = host.query(huddle::ask::InPlace { place: here }).await?;
                for root in reading.threads {
                    let there = Place {
                        channel: channel.clone(),
                        thread: Some(root),
                    };
                    if let Some(placed) = host.query(huddle::ask::InPlace { place: there }).await? {
                        threads.insert(root, placed);
                    }
                }
            }
            let channels = reading.channels;
            let live = host.query(huddle::ask::InChannels { channels }).await?;
            Ok::<_, Error>((room, threads, live))
        };
        cx.spawn(async move |chat, cx| {
            let Ok((room, threads, live)) = read.await else {
                return;
            };
            let _ = chat.update(cx, |chat, cx| {
                if chat.huddles.asked.as_ref() != Some(&asked) {
                    return;
                }
                let live: BTreeSet<String> = live.into_iter().collect();
                let same = chat.huddles.room == room
                    && chat.huddles.threads == threads
                    && chat.huddles.live == live;
                if same {
                    return;
                }
                chat.huddles.room = room;
                chat.huddles.threads = threads;
                chat.huddles.live = live;
                cx.notify();
            });
        })
        .detach();
    }

    fn ask_whether_huddle_runs(&mut self, cx: &mut Context<Self>) {
        self.huddles.program = Program::Asking;
        let asked = cx
            .host()
            .query(programs::ask::Program(huddle::PROGRAM.to_owned()));
        cx.spawn(async move |chat, cx| {
            let answered = asked.await;
            let _ = chat.update(cx, |chat, cx| {
                chat.huddles.program = match answered {
                    Ok((_, Some(entry))) => Program::Runs(entry.program),
                    Ok((_, None)) => Program::Absent,
                    Err(refusal) => {
                        cx.log_refused("whether huddle runs", &refusal);
                        Program::Refused
                    }
                };
                chat.settle_huddles(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The huddle of the open room, or of its thread under `root`, in a window of its own: huddle's
    /// view joins the call live there or starts one.
    pub(crate) fn open_huddle(&mut self, root: Option<u64>, cx: &mut Context<Self>) {
        let Some(room) = &self.room else {
            return;
        };
        let Program::Runs(program) = &self.huddles.program else {
            return;
        };
        let mut route = vec!["place".to_owned(), room.id.clone()];
        route.extend(root.map(|root| root.to_string()));
        let route: Vec<&str> = route.iter().map(String::as_str).collect();
        let Some(link) = ducklink::mint(&self.session.chain_id, program, &route) else {
            return;
        };
        let opened = cx.host().ask::<LinkWindow>(link);
        cx.land(opened, |_, opened, cx| {
            if let Err(refusal) = opened {
                cx.log_refused("the huddle's window", &refusal);
            }
        })
        .detach();
    }
}
