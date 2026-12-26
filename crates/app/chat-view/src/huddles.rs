//! The huddles a room shows: the call live in the open room and in each of its open threads, and
//! the rooms of the list holding one, as huddle says them, followed while those places are shown.
//! While the network does not run huddle, nothing of it shows.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use huddle_contract::{Place, Placed};
use view::Running;
use view::methods::{LinkPlace, LinkVisit, Visit};
use view::prelude::*;

use crate::{Chat, words};

#[derive(Default)]
pub(crate) struct Huddles {
    pub(crate) room: Option<Placed>,
    pub(crate) threads: BTreeMap<u64, Placed>,
    pub(crate) live: BTreeSet<String>,
    program: Running,
    asked: Option<Asked>,
    answers_as: Option<String>,
    following: Option<Task<()>>,
    opening: Option<Task<()>>,
}

impl Huddles {
    pub(crate) fn runs(&self) -> bool {
        self.program.runs()
    }
}

impl Chat {
    /// Whether a place with the huddle `live` in it offers one: huddle starts a call only where the
    /// reader may post, one live there already is still offered, and nobody joins without an account.
    pub(crate) fn offers_huddle(&self, live: Option<&Placed>) -> bool {
        let is_open = live.is_some() | self.may_post();
        self.huddles.runs() & self.holds_account() & is_open
    }
}

/// The places last asked of huddle: the open room, its open threads' roots and the list's rooms.
#[derive(Clone, PartialEq)]
struct Asked {
    room: Option<String>,
    threads: Vec<u64>,
    channels: Rc<Vec<String>>,
}

/// The huddles live in the places asked.
#[derive(Clone, PartialEq)]
struct Live {
    room: Option<Placed>,
    threads: BTreeMap<u64, Placed>,
    channels: BTreeSet<String>,
}

async fn live_in(host: Host, asked: Asked) -> Result<Live, Error> {
    let mut room = None;
    let mut threads = BTreeMap::new();
    if let Some(channel) = asked.room {
        let here = Place {
            channel: channel.clone(),
            thread: None,
        };
        room = host
            .query(huddle_contract::ask::InPlace { place: here })
            .await?;
        for root in asked.threads {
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
    let channels = asked.channels.to_vec();
    let live = match channels.is_empty() {
        true => Vec::new(),
        false => {
            host.query(huddle_contract::ask::InChannels { channels })
                .await?
        }
    };
    Ok(Live {
        room,
        threads,
        channels: live.into_iter().collect(),
    })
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
        let answers_as = self.huddles.program.runs_as().map(str::to_owned);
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
