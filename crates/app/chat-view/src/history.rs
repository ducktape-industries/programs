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

/// A place a window still open names from when a room listed its topics: its reader had shut the thread
/// beside them.
#[derive(BorshDeserialize)]
struct WholeRoom {
    room: String,
    visit: u64,
}

impl From<WholeRoom> for Place {
    fn from(WholeRoom { room, visit }: WholeRoom) -> Self {
        Self {
            room,
            thread: None,
            visit,
        }
    }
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
            .or_else(|_| borsh::from_slice::<WholeRoom>(place).map(Place::from))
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
    /// Opens a link's message in the room, and at once in the thread the link says it is in. Only the
    /// room's frame can say where a message stands whose link names no thread, and the host has a frame
    /// that is covered wait: so on a phone, where a page covers the room, none stays over it.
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
        match thread {
            Some(root) => self.open_the_thread_named(root, seq, cx),
            None if cx.touch() => self.uncover_the_room(),
            None => {}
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
        self.visits.settle(self.where_it_stands(cx), cx);
    }

    pub(crate) fn where_it_stands(&self, cx: &App) -> view::Stands {
        let place = match &self.room {
            Some(room) => place_of(&room.id, room.thread, self.visit.shown()),
            None if self.inbox_open => INBOX.to_vec(),
            None => Vec::new(),
        };
        view::Stands::page(self.pages(cx).depth(), place)
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.pages(cx).depth()) {
            true => self.back(cx),
            false => self.visits.back(cx),
        }
    }

    /// From a page a link or a return landed on to the one under it, as a visit of its own: Back returns here.
    pub(crate) fn step_under(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.back(cx);
    }
}
