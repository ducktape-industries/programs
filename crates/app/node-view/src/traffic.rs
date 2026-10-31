//! This node's traffic read: one current page, each list on its own cursor, the newest ask always
//! the one shown.
use view::methods::ChainTraffic;
use view::methods::traffic::{Ask, HaloKey, Page};
use view::prelude::*;

use crate::{Nodes, Read};

pub(crate) const ROWS: u32 = 20;

pub(crate) struct Traffic {
    pub(crate) page: Loadable<Page>,
    pub(crate) ask: Ask,
    pub(crate) shown: Shown,
    reading: Read,
}

impl Default for Traffic {
    fn default() -> Self {
        Traffic {
            page: Loadable::Idle,
            ask: Ask {
                halo_limit: ROWS,
                peer_limit: ROWS,
                egress_limit: ROWS,
                ..Ask::default()
            },
            shown: Shown::Peers,
            reading: Read::Idle,
        }
    }
}

/// Which of the node's tables its Network block shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    Peers,
    Lanes,
    Services,
}

impl Shown {
    pub(crate) const ALL: [Shown; 3] = [Shown::Peers, Shown::Lanes, Shown::Services];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Cursor {
    Lanes(Option<HaloKey>),
    Peers(Option<Vec<u8>>),
    Services(Option<String>),
}

impl Nodes {
    pub(crate) fn read_traffic(&mut self, cx: &mut Context<Self>) {
        match std::mem::replace(&mut self.traffic.reading, Read::Pending) {
            Read::Idle => {}
            Read::Pending | Read::PendingAgain => {
                self.traffic.reading = Read::PendingAgain;
                return;
            }
        }
        let generation = self.generation;
        let ask = self.traffic.ask.clone();
        let reading = cx.host().ask::<ChainTraffic>(ask.clone());
        cx.land(reading, move |view, answer, cx| {
            if view.generation != generation {
                return;
            }
            let again = matches!(
                std::mem::replace(&mut view.traffic.reading, Read::Idle),
                Read::PendingAgain
            );
            let current = view.traffic.ask == ask;
            if current {
                view.traffic.page = match answer {
                    Ok(page) => Loadable::Ready(page),
                    Err(refusal) => Loadable::Failed(refusal),
                };
            }
            if again || !current {
                view.read_traffic(cx);
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn traffic_page(&mut self, cursor: Cursor, cx: &mut Context<Self>) {
        let ask = &mut self.traffic.ask;
        match cursor {
            Cursor::Lanes(after) => ask.halo_after = after,
            Cursor::Peers(after) => ask.peer_after = after,
            Cursor::Services(after) => ask.egress_after = after,
        }
        self.read_traffic(cx);
        cx.notify();
    }
}
