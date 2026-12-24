//! The open room's messages the reader saved, kept as conversations answers them; a message's menu,
//! its strip or its sheet saves it or takes it out of Saved.
use view::prelude::*;

use crate::room::room_of;
use crate::{Conversation, Pane, queries, words};

impl Conversation {
    pub(crate) fn read_saved(&mut self, cx: &mut Context<Self>) {
        let (Some(me), Some(room)) = (self.my_account(), &self.room) else {
            return;
        };
        let id = room.id.clone();
        cx.reread(
            self,
            |chat| &mut room_of(chat).saved,
            move |_, reading| queries::saved(reading.host(), me, id),
            Self::read_saved,
        );
    }

    pub(crate) fn is_saved(&self, seq: u64) -> bool {
        let saved = self.room.as_ref().and_then(|room| room.saved.ready());
        saved.is_some_and(|saved| saved.contains(&seq))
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
        let op = conversations_contract::Op::Save {
            resource: crate::place::resource(&channel_id),
            seq,
            saved: !self.is_saved(seq),
        };
        cx.haptic(Haptic::Touch);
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
