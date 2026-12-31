//! One request on screen. Its computer shows only the owner's device the lines, over its own lane. Leaving the
//! page drops the stream, its one-time key and the lines. Only what the owner lets go has an op.
use abi::role::halo::LOGS_LANE;
use futures::StreamExt as _;
use halo_contract::{LogAsked, LogSeen};
use log_preview::{Preview, Seen, Unshown};
use view::methods::{FollowLane, HostMethods, HostRandom, LaneFollow, LaneHeard, Method};
use view::prelude::*;

use crate::{Nodes, Pick};

pub(crate) struct Review {
    pub(crate) node: Vec<u8>,
    pub(crate) ask: LogAsked,
    pub(crate) lines: Lines,
    pub(crate) allowed: Option<bool>,
}

pub(crate) enum Lines {
    Reading { _work: Task<()> },
    Shown(Seen),
    OlderApp,
    Empty,
    Unavailable,
}

impl Review {
    pub(crate) fn proof(&self) -> Option<&LogSeen> {
        match &self.lines {
            Lines::Shown(seen) => Some(seen.proof()),
            _ => None,
        }
    }

    pub(crate) fn answered(&mut self, allowed: bool) {
        self.allowed = Some(allowed);
        if !matches!(self.lines, Lines::Shown(_)) {
            self.lines = Lines::Unavailable;
        }
    }
}

impl Nodes {
    pub(crate) fn look_at_the_ask(&mut self, cx: &mut Context<Self>) {
        let Pick::LogAsk(key, number) = &self.pick else {
            self.review = None;
            return;
        };
        if !self.stands_open(cx) {
            self.review = None;
            return;
        }
        let here = |review: &Review| review.node == *key && review.ask.ask == *number;
        let current = self.review.as_ref().filter(|review| here(review));
        let computer = self.owned().and_then(|read| read.computers.of(key));
        let logs = computer.and_then(|computer| computer.logs.as_ref());
        let waiting = logs.and_then(|logs| logs.asks.iter().find(|ask| ask.ask == *number));
        let Some(ask) = waiting else {
            let kept =
                current.is_some_and(|review| review.allowed.is_some() || self.owned.is_busy());
            if !kept {
                self.review = None;
            }
            return;
        };
        if current.is_some_and(|review| &review.ask == ask) {
            return;
        }
        let node = key.clone();
        let ask = ask.clone();
        let lane = format!("{}/{LOGS_LANE}", self.halo);
        let read = shown(cx.host(), lane, node.clone(), ask.clone());
        let work = cx.hear(read, |view, lines, cx| {
            if let Some(review) = &mut view.review {
                review.lines = lines;
                cx.notify();
            }
        });
        self.review = Some(Review {
            node,
            ask,
            lines: Lines::Reading { _work: work },
            allowed: None,
        });
    }

    pub(crate) fn show_again(&mut self, cx: &mut Context<Self>) {
        self.review = None;
        self.look_at_the_ask(cx);
        cx.notify();
    }
}

async fn shown(host: Host, lane: String, node: Vec<u8>, ask: LogAsked) -> Lines {
    let Ok(methods) = host.ask::<HostMethods>(()).await else {
        return Lines::Unavailable;
    };
    if !methods.has(FollowLane::KIND) {
        return Lines::OlderApp;
    }
    let seed = host.ask::<HostRandom>(32).await;
    let Some(seed) = seed.ok().and_then(|bytes| bytes.try_into().ok()) else {
        return Lines::Unavailable;
    };
    let mut preview = Preview::new(seed, &ask);
    let request = LaneFollow {
        lane,
        node,
        ask: abi::encode(preview.show()),
    };
    let mut stream = host.subscribe::<FollowLane>(request);
    while let Some(Ok(item)) = stream.next().await {
        match item {
            LaneHeard::Opened => preview.opened(),
            LaneHeard::Bytes(bytes) => {
                if preview.bytes(&bytes).is_err() {
                    return Lines::Unavailable;
                }
            }
            LaneHeard::Finished => {
                return match preview.finish() {
                    Ok(seen) => Lines::Shown(seen),
                    Err(Unshown::Empty) => Lines::Empty,
                    Err(Unshown::Unreadable) => Lines::Unavailable,
                };
            }
        }
    }
    Lines::Unavailable
}
