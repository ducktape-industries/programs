//! The huddles a room shows: the call live in the open room and in its open thread, and the rooms
//! of the list holding one, as huddle says them, read again when the asked places change or
//! huddle writes.
use std::collections::BTreeSet;

use huddle::{Place, Placed};
use view::methods::{LinkWindow, NamedChanges};
use view::prelude::*;

use crate::{Chat, words};

#[derive(Default)]
pub(crate) struct Huddles {
    pub(crate) room: Option<Placed>,
    pub(crate) thread: Option<Placed>,
    pub(crate) live: BTreeSet<String>,
    asked: Option<Asked>,
    following: Option<Task<()>>,
}

/// The places last asked of huddle: the open room, its open thread's root and the list's rooms.
#[derive(Clone, PartialEq)]
struct Asked {
    room: Option<String>,
    thread: Option<u64>,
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
        if self.huddles.following.is_none() {
            let follow =
                cx.follow::<NamedChanges>(huddle::PROGRAM.to_owned(), |chat, change, cx| {
                    if change.is_ok() {
                        chat.huddles.asked = None;
                        cx.notify();
                    }
                });
            self.huddles.following = Some(follow);
        }
        let room = self.room.as_ref().map(|room| room.id.clone());
        let thread = self
            .room
            .as_ref()
            .and_then(|room| room.thread.as_ref())
            .map(|thread| thread.root);
        let channels = self
            .room_list()
            .channels
            .iter()
            .map(|info| info.channel.id.clone())
            .collect();
        let asked = Asked {
            room,
            thread,
            channels,
        };
        if self.huddles.asked.as_ref() == Some(&asked) {
            return;
        }
        let moved = self
            .huddles
            .asked
            .as_ref()
            .is_some_and(|before| before.room != asked.room || before.thread != asked.thread);
        if moved {
            self.huddles.room = None;
            self.huddles.thread = None;
        }
        self.huddles.asked = Some(asked.clone());
        let host = cx.host();
        let reading = asked.clone();
        let read = async move {
            let mut room = None;
            let mut thread = None;
            if let Some(channel) = reading.room {
                let here = Place {
                    channel: channel.clone(),
                    thread: None,
                };
                room = host.query(huddle::ask::InPlace { place: here }).await?;
                if let Some(root) = reading.thread {
                    let there = Place {
                        channel,
                        thread: Some(root),
                    };
                    thread = host.query(huddle::ask::InPlace { place: there }).await?;
                }
            }
            let channels = reading.channels;
            let live = host.query(huddle::ask::InChannels { channels }).await?;
            Ok::<_, Error>((room, thread, live))
        };
        cx.spawn(async move |chat, cx| {
            let Ok((room, thread, live)) = read.await else {
                return;
            };
            let _ = chat.update(cx, |chat, cx| {
                if chat.huddles.asked.as_ref() != Some(&asked) {
                    return;
                }
                let live: BTreeSet<String> = live.into_iter().collect();
                let same = chat.huddles.room == room
                    && chat.huddles.thread == thread
                    && chat.huddles.live == live;
                if same {
                    return;
                }
                chat.huddles.room = room;
                chat.huddles.thread = thread;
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
        let mut route = vec!["place".to_owned(), room.id.clone()];
        route.extend(root.map(|root| root.to_string()));
        let route: Vec<&str> = route.iter().map(String::as_str).collect();
        let Some(link) = ducklink::mint(&self.session.chain_id, huddle::PROGRAM, &route) else {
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
