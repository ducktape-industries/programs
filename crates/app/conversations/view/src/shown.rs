//! The rows a pane holds and those of them it shows, and the rows a room holds in any of its panes,
//! each borrowed from where they stand: a room's own from the room, a thread's from the thread, those
//! a tag picks from their own pages. A post on its way stands under the newest row, so a pane short of
//! its newest shows none.
use std::cell::Ref;

use conversations_contract::MsgRow;

use crate::{Conversation, Pane, Room, Thread};

pub(crate) struct Shown<'a> {
    chat: &'a Conversation,
    pane: Pane,
    thread: Option<Ref<'a, Thread>>,
}

impl Shown<'_> {
    pub(crate) fn rows(&self) -> impl Iterator<Item = &MsgRow> {
        (self.held()).filter(move |row| row.stands() && !self.chat.opening(row))
    }

    pub(crate) fn row(&self, seq: u64) -> Option<&MsgRow> {
        self.rows().find(|row| row.seq == seq)
    }

    pub(crate) fn root_row(&self) -> Option<&MsgRow> {
        let alone = self.pane.root().is_some() && self.chat.alone() == self.pane.root();
        self.thread.as_ref().filter(|_| alone)?.root_row.as_ref()
    }

    pub(crate) fn held(&self) -> Box<dyn Iterator<Item = &MsgRow> + '_> {
        let chat = self.chat;
        let Some(room) = &chat.room else {
            return Box::new(std::iter::empty());
        };
        let fetched = room.messages.ready().into_iter().flatten();
        let is_short_of_its_newest = chat.is_short_of_its_newest(self.pane);
        let on_their_way = (room.pending.iter()).filter(move |_| !is_short_of_its_newest);
        match self.pane {
            Pane::Timeline => match (chat.inline_post(), &room.filter) {
                (Some(root), _) => Box::new(fetched.filter(move |row| row.seq == root)),
                (None, Some(filter)) => Box::new(filter.pages.rows().iter().rev()),
                (None, None) => Box::new(fetched.chain(on_their_way).filter(move |row| {
                    room.in_timeline(row)
                        || (row.seq == 0 && chat.goes_to_the_channel_too(&row.message_id))
                })),
            },
            Pane::Thread(root) => {
                let Some(thread) = &self.thread else {
                    return Box::new(std::iter::empty());
                };
                let replies = thread.replies.ready().into_iter().flatten();
                let on_their_way = on_their_way.filter(move |row| row.thread == Some(root));
                Box::new(
                    (self.root_row().into_iter())
                        .chain(replies)
                        .chain(on_their_way),
                )
            }
        }
    }
}

pub(crate) struct HeldRows<'a> {
    room: &'a Room,
    threads: Vec<Ref<'a, Thread>>,
}

impl HeldRows<'_> {
    pub(crate) fn rows(&self) -> impl Iterator<Item = &MsgRow> {
        let listed = self.room.messages.ready().into_iter().flatten();
        let in_threads_alone = (self.threads.iter())
            .flat_map(|thread| thread.rows())
            .filter(move |row| !self.room.lists(row.seq));
        let filtered = (self.room.filter.iter()).flat_map(|filter| filter.pages.rows());
        let in_the_filter_alone = filtered.filter(move |row| {
            let in_a_thread =
                |thread: &Ref<'_, Thread>| thread.rows().any(|one| one.seq == row.seq);
            !self.room.lists(row.seq) && !self.threads.iter().any(in_a_thread)
        });
        listed
            .chain(in_threads_alone)
            .chain(in_the_filter_alone)
            .chain(self.room.pending.iter())
    }
}

impl Room {
    pub(crate) fn held(&self) -> HeldRows<'_> {
        HeldRows {
            room: self,
            threads: self.threads.values().collect(),
        }
    }
}

impl Conversation {
    pub(crate) fn shown(&self, pane: Pane) -> Shown<'_> {
        Shown {
            chat: self,
            pane,
            thread: pane.root().and_then(|root| self.thread(root)),
        }
    }

    pub(crate) fn on_screen(&self) -> Vec<Shown<'_>> {
        (self.panes().into_iter())
            .map(|pane| self.shown(pane))
            .collect()
    }

    pub(crate) fn has_root_row(&self, pane: Pane) -> bool {
        self.shown(pane).root_row().is_some()
    }
}
