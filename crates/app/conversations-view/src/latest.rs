//! Latest: the way to the newest of a pane the reader stands away from. The room's stands at the foot
//! of the room and a thread's at the foot of the box its replies scroll in, so where the last row in
//! sight holds that thread the two would stand on each other. There one stands, at the foot of the
//! room: it goes to the thread's newest reply, and once the reader is there to the room's.
use view::prelude::*;

use crate::state::ThreadScroll;
use crate::{Aim, Conversation, Pane};

impl Conversation {
    pub(crate) fn latest_offered(&self, pane: Pane) -> bool {
        let Some(room) = &self.room else { return false };
        match pane {
            Pane::Timeline => {
                let is_a_room = !self.linear() && self.inline_post().is_none();
                let is_laid = !room.landed || !self.timeline_drawn.borrow().shown.is_empty();
                let is_away = !room.at_tail || self.shows_whole_and_goes_on();
                is_a_room && is_laid && is_away
            }
            Pane::Thread(root) => room.threads.get(root).is_some_and(|thread| {
                let is_away = thread.has_newer || thread.scroll == ThreadScroll::Reading;
                thread.replies.ready().is_some() && is_away
            }),
        }
    }

    // A list as tall as its rows scrolls none of them, and so reads no newer ones by itself.
    fn shows_whole_and_goes_on(&self) -> bool {
        self.laid_out_whole(Pane::Timeline) && self.is_known_to_be_short()
    }

    pub(crate) fn latest_at(&self, place: Pane) -> Option<Pane> {
        let at_the_foot = self.thread_at_the_rooms_foot();
        let goes_to = match place {
            Pane::Timeline => at_the_foot.or(Some(place)),
            Pane::Thread(_) => Some(place).filter(|_| at_the_foot != Some(place)),
        };
        goes_to.filter(|pane| self.latest_offered(*pane))
    }

    fn thread_at_the_rooms_foot(&self) -> Option<Pane> {
        let room = self.room.as_ref()?;
        let drawn = self.timeline_drawn.borrow();
        let last = drawn.last_shown.as_ref()?;
        let root = room.seq_of(last)?;
        let is_drawn = self.holds_a_thread_below(Pane::Timeline, root)
            && drawn.newest_folded_at(last).is_none();
        let thread = Some(Pane::Thread(root)).filter(|_| is_drawn)?;
        let both = self.latest_offered(Pane::Timeline) && self.latest_offered(thread);
        both.then_some(thread)
    }

    pub(crate) fn press_latest(&mut self, place: Pane, cx: &mut Context<Self>) {
        let Some(pane) = self.latest_at(place) else {
            return;
        };
        if pane != place {
            self.stand_at_the_foot_of(pane);
        }
        self.jump_latest(pane, cx);
    }

    fn stand_at_the_foot_of(&mut self, thread: Pane) {
        let room = self.room.as_ref();
        let row = (room.zip(thread.root())).and_then(|(room, root)| room.key_of(root));
        self.timeline_drawn.borrow_mut().aim = row.map(Aim::Foot);
    }

    pub(crate) fn jump_latest(&mut self, pane: Pane, cx: &mut Context<Self>) {
        let Pane::Thread(root) = pane else {
            self.jump_to_newest(cx);
            return;
        };
        let Some(room) = &mut self.room else { return };
        let Some(mut thread) = room.threads.get_mut(root) else {
            return;
        };
        thread.target = 0;
        let has_newer = thread.has_newer;
        if !has_newer {
            thread.scroll = ThreadScroll::AtEnd;
            thread.drawn.borrow_mut().aim = Some(Aim::End);
        }
        drop(thread);
        if room.focused.is_some_and(|(focused, _)| focused == pane) {
            room.focused = None;
        }
        if has_newer {
            self.read_newest_replies(root, Aim::End, cx);
        }
        cx.notify();
    }
}
