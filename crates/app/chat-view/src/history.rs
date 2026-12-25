//! Chat's part in its window's history, which the host keeps: the place chat names (the open room,
//! the thread beside it and which visit it is, or the Inbox; none is its root, the room list), a link
//! followed, and the place the host returns it to.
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

impl Chat {
    pub(crate) fn follow_route(&mut self, channel: String, seq: u64, cx: &mut Context<Self>) {
        self.visits.routed();
        self.search_clear();
        self.open_at(channel, seq, cx);
        let page_over_the_room_goes = seq == 0 && cx.touch();
        if page_over_the_room_goes {
            self.uncover_the_room();
        }
    }

    pub(crate) fn return_to(&mut self, place: Vec<u8>, cx: &mut Context<Self>) {
        self.visits.returned();
        match Place::read(&place) {
            Some(place) => {
                self.visit.returned(place.visit);
                self.stand_at(place.room, place.thread, cx);
            }
            None if place == INBOX => self.open_inbox(cx),
            None => {
                self.close_room();
                self.close_inbox();
            }
        }
        cx.notify();
    }

    pub(crate) fn settle_visit(&mut self, cx: &mut Context<Self>) {
        let place = match &self.room {
            Some(room) => place_of(&room.id, room.thread, self.visit.shown()),
            None if self.inbox_open => INBOX.to_vec(),
            None => Vec::new(),
        };
        let depth = self.pages().depth();
        self.visits.settle(depth, place, cx);
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.pages().depth()) {
            true => self.back(cx),
            false => self.visits.back(cx),
        }
    }
}
