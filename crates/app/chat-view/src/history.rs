//! Chat's part in its window's history, which the host keeps: the place chat names (the open room,
//! the thread beside it or that its reader shut the one beside its topics, and which visit it is, or the
//! Inbox; none is its root, the room list), a link followed, and the place the host returns it to.
use borsh::{BorshDeserialize, BorshSerialize};
use view::prelude::*;

use crate::Chat;

const INBOX: &[u8] = b"inbox";

#[derive(BorshSerialize, BorshDeserialize)]
struct Place {
    room: String,
    thread: Option<u64>,
    visit: u64,
}

/// The room at its whole width, whose reader shut the thread beside its topics (`topics.rs`).
#[derive(BorshSerialize, BorshDeserialize)]
struct WholeRoom {
    room: String,
    visit: u64,
}

/// A place a window still open names from before visits had numbers.
#[derive(BorshDeserialize)]
struct UnnumberedPlace {
    room: String,
    _landing: Option<u64>,
    thread: Option<u64>,
}

impl From<UnnumberedPlace> for Place {
    fn from(UnnumberedPlace { room, thread, .. }: UnnumberedPlace) -> Self {
        Self {
            room,
            thread,
            visit: 0,
        }
    }
}

impl Place {
    fn read(place: &[u8]) -> Option<Self> {
        let numbered = borsh::from_slice(place);
        numbered
            .or_else(|_| borsh::from_slice::<UnnumberedPlace>(place).map(Place::from))
            .ok()
    }
}

pub(crate) fn place_of(room: &str, thread: Option<u64>, visit: u64) -> Vec<u8> {
    let place = Place {
        room: room.to_owned(),
        thread,
        visit,
    };
    borsh::to_vec(&place).unwrap_or_default()
}

pub(crate) fn whole_place_of(room: &str, visit: u64) -> Vec<u8> {
    let place = WholeRoom {
        room: room.to_owned(),
        visit,
    };
    borsh::to_vec(&place).unwrap_or_default()
}

impl Chat {
    /// Opens a link's message in the room, and at once in the thread the link says it is in.
    pub(crate) fn follow_route(
        &mut self,
        channel: String,
        thread: Option<u64>,
        seq: u64,
        cx: &mut Context<Self>,
    ) {
        self.visits.routed();
        self.search_clear();
        self.open_at(channel, seq, cx);
        if let Some(root) = thread {
            self.open_the_thread_named(root, seq, cx);
        }
        let page_over_the_room_goes = seq == 0 && cx.touch();
        if page_over_the_room_goes {
            self.uncover_the_room();
        }
    }

    pub(crate) fn return_to(&mut self, place: Vec<u8>, cx: &mut Context<Self>) {
        self.visits.returned();
        let whole = borsh::from_slice::<WholeRoom>(&place).ok();
        match (whole, Place::read(&place)) {
            (Some(whole), _) => {
                self.visit.returned(whole.visit);
                self.stand_at(whole.room, None, cx);
                self.stand_whole();
            }
            (None, Some(place)) => {
                self.visit.returned(place.visit);
                self.stand_at(place.room, place.thread, cx);
            }
            (None, None) if place == INBOX => self.open_inbox(cx),
            (None, None) => {
                self.close_room();
                self.close_inbox();
            }
        }
        cx.notify();
    }

    pub(crate) fn settle_visit(&mut self, cx: &mut Context<Self>) {
        let place = match &self.room {
            Some(room) if room.stands_whole => whole_place_of(&room.id, self.visit.shown()),
            Some(room) => place_of(&room.id, room.thread, self.visit.shown()),
            None if self.inbox_open => INBOX.to_vec(),
            None => Vec::new(),
        };
        let depth = self.pages(cx).depth();
        self.visits.settle(depth, place, cx);
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.pages(cx).depth()) {
            true => self.back(cx),
            false => self.visits.back(cx),
        }
    }
}
