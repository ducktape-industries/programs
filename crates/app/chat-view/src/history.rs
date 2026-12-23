//! Chat's part in its window's history, which the host keeps: the place chat names (the open room,
//! where a route landed in it and the thread beside it; none is its root), a route followed, and
//! the place the host returns it to.
use borsh::{BorshDeserialize, BorshSerialize};
use view::prelude::*;

use crate::Chat;
use crate::settle::Moved;

#[derive(BorshSerialize, BorshDeserialize)]
struct Place {
    room: String,
    landing: Option<u64>,
    thread: Option<u64>,
}

pub(crate) fn place_of(room: &str, landing: Option<u64>, thread: Option<u64>) -> Vec<u8> {
    let place = Place {
        room: room.to_owned(),
        landing,
        thread,
    };
    borsh::to_vec(&place).unwrap_or_default()
}

impl Chat {
    pub(crate) fn follow_route(&mut self, channel: String, seq: u64, cx: &mut Context<Self>) {
        self.visits.routed();
        self.search_clear();
        match self.layout.touch {
            true => self.restore(channel, (seq > 0).then_some(seq), None, cx),
            false => self.open_at(channel, seq, cx),
        }
    }

    pub(crate) fn return_to(&mut self, place: Vec<u8>, cx: &mut Context<Self>) {
        self.visits.returned();
        match borsh::from_slice::<Place>(&place) {
            Ok(place) => self.restore(place.room, place.landing, place.thread, cx),
            Err(_) => {
                self.close_room();
                self.settle(Moved::PLACE, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn settle_visit(&mut self, cx: &mut Context<Self>) {
        let place = match &self.room {
            Some(room) => place_of(&room.id, room.landing, room.thread),
            None => Vec::new(),
        };
        let pages = self.pages();
        let lands = pages.iter().filter(|page| !page.is_part_of_room());
        self.visits.settle(lands.count() - 1, place, cx);
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.pages().depth()) {
            true => self.back(cx),
            false => self.visits.back(cx),
        }
    }
}
