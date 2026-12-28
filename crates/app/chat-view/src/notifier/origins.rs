//! Where a room this device never read begins: its newest message as the device first lists it, which
//! the host keeps beside the positions. The positions an earlier build kept go to the host first.
use std::collections::{BTreeMap, BTreeSet};

use conversations_contract::ReadPosition;
use view::Task;
use view::methods::{
    NotifySeenAll, PartRead, ReadPart, ReadPlace, ReadStart, StartReadDisplay, TellShown, Unseen,
    WatchReadParts, refusal,
};
use view::prelude::*;

use super::{ChatNotices, log_refused};
use crate::read::place_key;

#[derive(Default)]
pub(super) struct Origins {
    carried: bool,
    reading: Option<Task<()>>,
    begun: BTreeSet<String>,
}

type Kept = (
    Option<BTreeMap<String, ReadPosition>>,
    Option<BTreeMap<String, u64>>,
);

fn kept_keys(signer: &str) -> [String; 2] {
    [
        format!("read-places/{signer}"),
        crate::kept::reads_key(signer),
    ]
}

impl ChatNotices {
    pub(super) fn settle_origins(&mut self, cx: &mut Context<Self>) {
        let reader = self.session.connected && !self.session.signer.is_empty();
        let idle = self.origins.reading.is_none();
        match (reader && idle, self.origins.carried) {
            (false, _) => {}
            (true, false) => self.carry_kept(cx),
            (true, true) => self.begin_rooms(cx),
        }
    }

    fn carry_kept(&mut self, cx: &mut Context<Self>) {
        let host = cx.host();
        let [places, reads] = kept_keys(&self.session.signer);
        let places = view::store::get::<BTreeMap<String, ReadPosition>>(&host, &places);
        let reads = view::store::get::<BTreeMap<String, u64>>(&host, &reads);
        let kept = async move { Ok((places.await?, reads.await?)) };
        let carrying = cx.land(kept, |notices, kept: Result<Kept, Error>, cx| {
            match kept {
                Ok((None, None)) => {}
                Ok((places, reads)) => {
                    let mut positions = places.unwrap_or_default();
                    for (room, cursor) in reads.unwrap_or_default() {
                        let position = positions.entry(room).or_default();
                        position.join(&ReadPosition::at(cursor));
                    }
                    notices.hand_over(positions, cx);
                }
                Err(refusal) => log_refused(cx, "the read positions kept before", &refusal),
            }
            notices.origins.carried = true;
            notices.origins.reading = None;
            notices.settle_origins(cx);
        });
        self.origins.reading = Some(carrying);
    }

    fn hand_over(&self, positions: BTreeMap<String, ReadPosition>, cx: &mut Context<Self>) {
        let host = cx.host();
        host.notify::<NotifySeenAll>(());
        for (room, position) in positions {
            host.notify::<TellShown>(ReadPlace {
                conversation: place_key(&room),
                read_to: position.timeline,
                threads: position.threads.into_iter().collect(),
                since: position.since,
                unseen: Unseen::default(),
            });
        }
        for key in kept_keys(&self.session.signer) {
            view::store::remove(&host, &key);
        }
    }

    fn begin_rooms(&mut self, cx: &mut Context<Self>) {
        let listed = self.rooms.ready().into_iter().flatten();
        let listed = listed.map(|room| room.channel.id.clone());
        let rooms: Vec<String> = listed
            .filter(|id| !self.origins.begun.contains(id))
            .collect();
        if rooms.is_empty() {
            return;
        }
        let parts = rooms.iter().map(|room| ReadPart {
            conversation: place_key(room),
            thread: None,
        });
        let reading = cx.follow::<WatchReadParts>(parts.collect(), move |notices, read, cx| {
            notices.origins.reading = None;
            match read {
                Ok(read) => notices.begin_unread(rooms.clone(), read, cx),
                Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
                Err(refused) => log_refused(cx, "where each room was read", &refused),
            }
        });
        self.origins.reading = Some(reading);
    }

    fn begin_unread(&mut self, rooms: Vec<String>, read: Vec<PartRead>, cx: &mut Context<Self>) {
        let mut read = read.into_iter();
        let is_unread = |read: PartRead| read.read_to.is_none() & read.display_after.is_none();
        let (unread, begun): (Vec<String>, Vec<String>) =
            (rooms.into_iter()).partition(|_| read.next().is_some_and(is_unread));
        self.origins.begun.extend(begun);
        if unread.is_empty() {
            self.settle_origins(cx);
            return;
        }
        let resources = unread.iter().map(|room| crate::place::resource(room));
        let heads = cx.host().query(conversations_contract::ask::Heads {
            resources: resources.collect(),
        });
        let beginning = cx.land(heads, move |notices, heads, cx| {
            notices.origins.reading = None;
            let heads: BTreeMap<String, u64> = match heads {
                Ok(heads) => (heads.into_iter())
                    .filter_map(|(room, head)| Some((chat_contract::room_of(&room.key())?, head)))
                    .collect(),
                Err(refusal) => {
                    return log_refused(cx, "the listed rooms' newest messages", &refusal);
                }
            };
            let starts = unread.iter().map(|room| ReadStart {
                conversation: place_key(room),
                display_after: heads.get(room).copied().unwrap_or_default(),
            });
            cx.host().notify::<StartReadDisplay>(starts.collect());
            notices.origins.begun.extend(unread);
            notices.settle_origins(cx);
        });
        self.origins.reading = Some(beginning);
    }
}
