//! Where the reader stood at each visit the embedder numbers (`Given::visit`): kept as a list comes
//! to rest, a visit no list has moved for yet standing where the one before it did, and stood at
//! again once the embedder shows that visit again.
use std::collections::BTreeMap;

use view::prelude::*;
use view::scroll::Anchor;

use crate::room::{Landing, room_of};
use crate::state::ThreadScroll;
use crate::{Aim, Conversation, Pane};

#[derive(Default)]
pub(crate) struct Stands {
    visit: u64,
    at: BTreeMap<u64, Stand>,
    returning: Option<Stand>,
}

/// The place and its pane, and the message at the pane's top, none at its newest.
#[derive(Clone)]
struct Stand {
    place: String,
    thread: Option<u64>,
    anchor: Option<Anchor>,
    row_at_top: Option<(String, f32)>,
}

impl Conversation {
    pub(crate) fn rested_at(&mut self, pane: Pane, anchor: Option<Anchor>) {
        let visit = self.stands.visit;
        let draws_this_pane_alone = pane.root() == self.alone();
        let Some(room) = (self.room.as_ref()).filter(|_| visit > 0 && draws_this_pane_alone) else {
            return;
        };
        let stand = Stand {
            place: room.id.clone(),
            thread: pane.root(),
            anchor,
            row_at_top: self.drawn(pane).borrow().row_the_reader_stands_at(),
        };
        self.stands.at.insert(visit, stand);
    }

    pub(crate) fn show_visit(&mut self, visit: u64, cx: &mut Context<Self>) {
        let shown = std::mem::replace(&mut self.stands.visit, visit);
        if shown != visit {
            let at = &mut self.stands.at;
            self.stands.returning = at.get(&visit).cloned();
            match self.stands.returning {
                Some(_) => _ = at.split_off(&(visit + 1)),
                None => {
                    let stands_on = at.get(&shown).cloned();
                    at.extend(stands_on.map(|stand| (visit, stand)));
                }
            }
        }
        self.stand_again(cx);
    }

    pub(crate) fn is_returning_to(&self, id: &str, thread: Option<u64>) -> bool {
        (self.stands.returning.as_ref())
            .is_some_and(|stand| stand.place == id && stand.thread == thread)
    }

    pub(crate) fn stand_again(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.room.as_ref().map(|room| room.id.clone()) else {
            return;
        };
        let here = self.is_returning_to(&id, self.alone());
        let Some(stand) = self.stands.returning.take_if(|_| here) else {
            return;
        };
        match stand.thread {
            Some(root) => self.thread_stands_at(root, stand.anchor, cx),
            None => self.room_stands_at(id, stand, cx),
        }
    }

    fn room_stands_at(&mut self, id: String, stand: Stand, cx: &mut Context<Self>) {
        let rows = self.room.as_ref().and_then(|room| room.messages.ready());
        let Some(anchor) = stand.anchor else {
            return match rows {
                Some(_) => self.jump_to_newest(cx),
                None => self.enter(id, Landing::Newest, cx),
            };
        };
        let held = (rows.into_iter().flatten()).any(|row| row.message_id == anchor.id);
        let supplied = (stand.row_at_top).filter(|(row, _)| self.hosted.holds(&id, row));
        let (row, offset) = supplied.unwrap_or((anchor.id, anchor.offset));
        if !held {
            self.enter(id, Landing::Around(anchor.seq), cx);
        }
        self.drawn(Pane::Timeline).borrow_mut().aim = Some(Aim::Anchor(row, offset));
        let room = room_of(self);
        room.focused = None;
        room.settle();
        cx.notify();
    }

    fn thread_stands_at(&mut self, root: u64, anchor: Option<Anchor>, cx: &mut Context<Self>) {
        let Some(anchor) = anchor else {
            return self.jump_latest(Pane::Thread(root), cx);
        };
        let room = room_of(self);
        let Some(mut thread) = room.threads.get_mut(root) else {
            return;
        };
        thread.target = 0;
        thread.scroll = ThreadScroll::Reading;
        thread.drawn.borrow_mut().aim = Some(Aim::Anchor(anchor.id, anchor.offset));
        drop(thread);
        room.focused = None;
        cx.notify();
    }
}
