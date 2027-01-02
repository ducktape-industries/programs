//! What the connected node sees of every member: the path to each, and the payload each way across its
//! lanes. Read to the last page at each head, the lanes only while a member's pane stands.
use std::collections::BTreeMap;

use node_wire::tells;
use node_wire::traffic::Ask;
use view::prelude::*;

use crate::{log_refused, words};

type Paths = BTreeMap<Vec<u8>, Path>;
type Payload = BTreeMap<Vec<u8>, (u64, u64)>;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Path {
    says: String,
    connects: Option<bool>,
}

#[derive(Default)]
pub(crate) struct Peers {
    seen: Reread<Seen>,
    stands: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Seen {
    paths: Paths,
    payload: Payload,
}

impl Peers {
    pub(crate) fn read(&mut self, cx: &mut Context<Self>) {
        let host = cx.host().at_heads();
        cx.reread_showing(
            self,
            |peers| &mut peers.seen,
            Self::drawn,
            move |peers, _| {
                let before = peers.seen.ready().cloned();
                let sums = peers.stands || before.is_none();
                seen(host, before, sums)
            },
            Self::read,
        );
    }

    pub(crate) fn stand(&mut self, stands: bool, cx: &mut Context<Self>) {
        let opens = stands && !self.stands;
        self.stands = stands;
        let was_read = self.seen.ready().is_some();
        if opens && was_read {
            self.read(cx);
        }
    }

    pub(crate) fn path(&self, key: &[u8]) -> Option<String> {
        let path = self.seen.ready()?.paths.get(key)?;
        Some(path.says.clone())
    }

    pub(crate) fn connects(&self, key: &[u8]) -> Option<bool> {
        self.seen.ready()?.paths.get(key)?.connects
    }

    pub(crate) fn payload(&self, key: &[u8]) -> Option<(u64, u64)> {
        let summed = &self.seen.ready()?.payload;
        Some(summed.get(key).copied().unwrap_or_default())
    }

    fn drawn(&self) -> (Option<Paths>, Option<Payload>) {
        let seen = self.seen.ready();
        (
            seen.map(|seen| seen.paths.clone()),
            seen.filter(|_| self.stands)
                .map(|seen| seen.payload.clone()),
        )
    }
}

async fn seen(host: Host, before: Option<Seen>, sums: bool) -> Result<Seen, Error> {
    let was_read = before.is_some();
    let read = every_page(&host, before.unwrap_or_default(), sums).await;
    if let Some(refusal) = read.as_ref().err().filter(|_| was_read) {
        log_refused(&host, "the paths to the members", refusal);
    }
    read
}

async fn every_page(host: &Host, before: Seen, sums: bool) -> Result<Seen, Error> {
    let mut paths = Paths::new();
    let mut payload = Payload::new();
    let mut ask = Ask {
        halo_limit: all_or_none(sums),
        peer_limit: all_or_none(true),
        ..Ask::default()
    };
    while ask.halo_limit > 0 || ask.peer_limit > 0 {
        let page = host.ask::<Tells<tells::Traffic>>(ask.clone()).await?;
        for row in page.halo.rows.iter().filter(|_| ask.halo_limit > 0) {
            let (out, into) = payload.entry(row.key.peer.clone()).or_default();
            *out += row.counts.bytes_sent;
            *into += row.counts.bytes_received;
        }
        for row in page.peers.rows.iter().filter(|_| ask.peer_limit > 0) {
            let is_reached = row.paths.as_ref().map(|paths| !paths.is_empty());
            let path = Path {
                says: words::path_from_here(row),
                connects: is_reached.map(|is_reached| is_reached || row.local),
            };
            paths.insert(row.status.key.clone(), path);
        }
        ask.halo_after = page.halo.next.filter(|_| ask.halo_limit > 0);
        ask.peer_after = page.peers.next.filter(|_| ask.peer_limit > 0);
        ask.halo_limit = all_or_none(ask.halo_after.is_some());
        ask.peer_limit = all_or_none(ask.peer_after.is_some());
    }
    Ok(Seen {
        paths,
        payload: if sums { payload } else { before.payload },
    })
}

fn all_or_none(all: bool) -> u32 {
    if all { u32::MAX } else { 0 }
}
