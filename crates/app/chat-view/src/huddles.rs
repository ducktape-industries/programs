//! The huddles a room shows: the call live in the open room and in each of its open threads, and
//! the rooms of the list holding one, as huddle says them, read again when the asked places
//! change or huddle writes. While the network does not run huddle, nothing of it shows.
use std::collections::{BTreeMap, BTreeSet};

use huddle_contract::{Place, Placed};
use view::Running;
use view::methods::LinkWindow;
use view::prelude::*;

use crate::{Chat, words};

#[derive(Default)]
pub(crate) struct Huddles {
    pub(crate) room: Option<Placed>,
    pub(crate) threads: BTreeMap<u64, Placed>,
    pub(crate) live: BTreeSet<String>,
    program: Running,
    asked: Option<Asked>,
    following: Option<(String, Task<()>)>,
}

impl Huddles {
    pub(crate) fn runs(&self) -> bool {
        self.program.runs()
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
    pub(crate) fn follow_huddle(&mut self, cx: &mut Context<Self>) {
        cx.follow_running(
            self,
            huddle_contract::PROGRAM,
            |chat| &mut chat.huddles.program,
            Self::huddle_answered,
        );
    }

    fn huddle_answered(&mut self, cx: &mut Context<Self>) {
        let program = self.huddles.program.runs_as().map(str::to_owned);
        let followed = self.huddles.following.as_ref().map(|(id, _)| id);
        if program.as_ref() == followed {
            return;
        }
        let following = program.map(|program| {
            let placed = huddle_contract::ask::InPlace {
                place: Place {
                    channel: String::new(),
                    thread: None,
                },
            };
            let live = huddle_contract::ask::InChannels {
                channels: Vec::new(),
            };
            let follow = cx.follow_reads_of(&program, &[&placed, &live], |chat, change, cx| {
                if change.is_ok() {
                    chat.huddles.asked = None;
                    chat.settle_huddles(cx);
                    cx.notify();
                }
            });
            (program, follow)
        });
        self.huddles = Huddles {
            program: std::mem::take(&mut self.huddles.program),
            following,
            ..Huddles::default()
        };
        self.settle_huddles(cx);
        cx.notify();
    }

    pub(crate) fn settle_huddles(&mut self, cx: &mut Context<Self>) {
        if !self.huddles.runs() {
            return;
        }
        let room = self.room.as_ref().map(|room| room.id.clone());
        let threads: Vec<u64> = self.room.iter().filter_map(|room| room.thread).collect();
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
                room = host
                    .query(huddle_contract::ask::InPlace { place: here })
                    .await?;
                for root in reading.threads {
                    let there = Place {
                        channel: channel.clone(),
                        thread: Some(root),
                    };
                    if let Some(placed) = host
                        .query(huddle_contract::ask::InPlace { place: there })
                        .await?
                    {
                        threads.insert(root, placed);
                    }
                }
            }
            let channels = reading.channels;
            let live = host
                .query(huddle_contract::ask::InChannels { channels })
                .await?;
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

    /// The huddle of the open room, or of its thread under `root`, in a window of its own: huddle's
    /// view joins the call live there or starts one.
    pub(crate) fn open_huddle(&mut self, root: Option<u64>, cx: &mut Context<Self>) {
        let Some(room) = &self.room else {
            return;
        };
        let Some(program) = self.huddles.program.runs_as() else {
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
