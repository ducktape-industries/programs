//! Back in chat: the places a route took the reader away from, the newest last.
//! A room picked from chat's own lists, or the room closed, starts the trail over.
use view::prelude::*;

use crate::{Chat, Pane, words};
use view::scroll::Anchor;

pub struct Waypoint {
    pub(crate) room: String,
    pub(crate) anchor: Option<Anchor>,
    pub(crate) threads: Vec<u64>,
}

impl Chat {
    pub(crate) fn follow_route(&mut self, channel: String, seq: u64, cx: &mut Context<Self>) {
        let already_shown = self.shows(&channel, seq);
        let left = self.waypoint();
        if let (false, Some(left)) = (already_shown, left) {
            self.trail.push(left);
        }
        self.search_clear();
        self.open_at(channel, seq, cx);
    }

    pub(crate) fn back_from_room(&mut self, cx: &mut Context<Self>) {
        match self.trail.is_empty() {
            true => self.close_room(),
            false => self.go_back(cx),
        }
    }

    pub(crate) fn back_label(&self) -> String {
        let here = self.room.as_ref().map(|room| room.id.as_str());
        match self.trail.last() {
            Some(left) if Some(left.room.as_str()) == here => words::BACK_HERE.to_owned(),
            Some(left) => self.room_name(&left.room),
            None => words::CHANNELS.to_owned(),
        }
    }

    fn go_back(&mut self, cx: &mut Context<Self>) {
        if let Some(waypoint) = self.trail.pop() {
            self.restore(waypoint, cx);
        }
    }

    fn waypoint(&self) -> Option<Waypoint> {
        let room = self.room.as_ref()?;
        Some(Waypoint {
            room: room.id.clone(),
            anchor: self.anchor(Pane::Timeline),
            threads: room.threads.keys().copied().collect(),
        })
    }

    fn shows(&self, channel: &str, seq: u64) -> bool {
        let Some(room) = &self.room else {
            return false;
        };
        let at_the_same_row = match seq {
            0 => !room.landed,
            seq => room.landed && room.target == seq,
        };
        room.id == channel && at_the_same_row
    }
}
