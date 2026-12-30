//! The Network block of this node's own pane: its peers and its lanes, each on its own cursor. The page
//! shown answers the newest ask; it is read as the view opens, then only while the pane stands.
use node_wire::tells;
use node_wire::traffic::{Ask, HaloKey, Page};
use view::prelude::*;

use crate::{log_refused, unread};

pub(crate) const ROWS: u32 = 20;

pub(crate) struct Traffic {
    seen: Reread<Seen>,
    pub(crate) ask: Ask,
    pub(crate) shown: Shown,
    stands: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Seen {
    ask: Ask,
    page: Result<Page, Error>,
}

impl Default for Traffic {
    fn default() -> Self {
        Traffic {
            seen: Reread::default(),
            ask: Ask {
                halo_limit: ROWS,
                peer_limit: ROWS,
                ..Ask::default()
            },
            shown: Shown::Peers,
            stands: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shown {
    Peers,
    Lanes,
}

impl Shown {
    pub(crate) const ALL: [Shown; 2] = [Shown::Peers, Shown::Lanes];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Cursor {
    Lanes(Option<HaloKey>),
    Peers(Option<Vec<u8>>),
}

impl Traffic {
    pub(crate) fn page(&self) -> Option<&Result<Page, Error>> {
        self.seen.ready().map(|seen| &seen.page)
    }

    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        let host = cx.host().at_heads();
        cx.reread_showing(
            self,
            |traffic| &mut traffic.seen,
            |traffic| traffic.seen.ready().cloned(),
            move |traffic, _| {
                let ask = traffic.ask.clone();
                let was_answered =
                    (traffic.seen.ready()).is_some_and(|seen| seen.ask == ask && seen.page.is_ok());
                seen(host, ask, was_answered)
            },
            Self::read,
        );
    }

    pub(crate) fn retry(&mut self, cx: &mut Context<Self>) {
        self.seen = Reread::default();
        self.read(cx);
        cx.notify();
    }

    pub(crate) fn at_head(&mut self, cx: &mut Context<Self>) {
        if self.stands {
            self.read(cx);
        }
    }

    pub(crate) fn stand(&mut self, stands: bool, cx: &mut Context<Self>) {
        let opens = stands && !self.stands;
        self.stands = stands;
        let was_read = self.seen.ready().is_some();
        if opens && was_read {
            self.read(cx);
        }
    }

    pub(crate) fn turn_to(&mut self, cursor: Cursor, cx: &mut Context<Self>) {
        match cursor {
            Cursor::Lanes(after) => self.ask.halo_after = after,
            Cursor::Peers(after) => self.ask.peer_after = after,
        }
        self.seen = unread(&self.seen);
        self.read(cx);
        cx.notify();
    }

    pub(crate) fn show(&mut self, shown: Shown, cx: &mut Context<Self>) {
        self.shown = shown;
        cx.notify();
    }
}

async fn seen(host: Host, ask: Ask, was_answered: bool) -> Result<Seen, Error> {
    match host.ask::<Tells<tells::Traffic>>(ask.clone()).await {
        Err(refusal) if was_answered => {
            log_refused(&host, "the node's traffic", &refusal);
            Err(refusal)
        }
        page => Ok(Seen { ask, page }),
    }
}
