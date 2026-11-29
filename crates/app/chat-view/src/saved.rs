//! The open room's messages the reader saved: read as the room opens and again when a chat block
//! touches them; a message's menu, its strip or its sheet saves it or takes it out of Saved.
use std::collections::BTreeSet;

use chat::PageRequest;
use view::prelude::*;

use crate::{Chat, Pane, words};

const SAVED_PAGE: u64 = 200;

impl Chat {
    pub(crate) fn read_saved(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.my_account() else {
            return;
        };
        let Some(room) = &self.room else {
            return;
        };
        let id = room.id.clone();
        let (host, asked) = (cx.host(), id.clone());
        let read = async move {
            let page = |after| conversations::ask::SavedIn {
                account: me,
                resource: crate::place::resource(&asked),
                page: PageRequest {
                    after,
                    limit: Some(SAVED_PAGE),
                },
            };
            host.query_all(page).await
        };
        cx.land(read, move |chat, saved, cx| match saved {
            Ok(seqs) => {
                let Some(room) = chat.room.as_mut().filter(|room| room.id == id) else {
                    return;
                };
                let seqs: BTreeSet<u64> = seqs.into_iter().collect();
                if room.saved != seqs {
                    room.saved = seqs;
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the messages saved in the room", &refusal),
        })
        .detach();
    }

    pub(crate) fn delivery_of(
        &self,
        message: &crate::message::ChatMessage,
    ) -> Option<&chat::PeerDelivery> {
        let room = self.room.as_ref().filter(|_| !message.deleted)?;
        room.deliveries.get(&message.id)
    }

    pub(crate) fn is_saved(&self, seq: u64) -> bool {
        (self.room.as_ref()).is_some_and(|room| room.saved.contains(&seq))
    }

    pub(crate) fn may_save(&self, pane: Pane, seq: u64) -> bool {
        let reader = self.my_account().is_some();
        let posted = seq > 0;
        let shown = self.message_item(pane, seq).is_some();
        reader && posted && shown
    }

    pub(crate) fn toggle_saved(&mut self, seq: u64, cx: &mut Context<Self>) {
        let channel_id = self.room_id();
        let unplaced = channel_id.is_empty() || seq == 0;
        if unplaced {
            return;
        }
        let op = conversations::Op::Save {
            resource: crate::place::resource(&channel_id),
            seq,
            saved: !self.is_saved(seq),
        };
        self.submit(op, cx);
    }
}

pub(crate) fn saved_mark(
    id: &str,
    theme: &Theme,
    ladder: &design::Ladder,
) -> view::Stateful<view::Div> {
    div()
        .id(format!("chat-message-{id}-saved"))
        .flex()
        .flex_none()
        .items_center()
        .gap(design::space::XXS)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .whitespace_nowrap()
        .child(design::icon("bookmark-check", ladder.caption.size))
        .child(words::SAVED)
}
