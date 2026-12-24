//! Where a newcomer starts: a reader who has opened no room on this device, and whom no link brought
//! to one, is shown the room the network seats each new person in, as soon as they sit there.
use view::prelude::*;

use crate::Chat;

impl Chat {
    pub(crate) fn settle_newcomer(&mut self, cx: &mut Context<Self>) {
        if !self.starts_out() {
            self.newcomers_room.rest();
            return;
        }
        cx.stand(
            self,
            |chat| &mut chat.newcomers_room,
            chat_contract::ask::NewcomersRoom,
            |room| room,
            |chat, cx| {
                if let Some(refusal) = chat.newcomers_room.failed() {
                    cx.log_refused("the room newcomers are seated in", refusal);
                }
            },
        );
        let named = self.newcomers_room.ready().cloned().flatten();
        if let Some(room) = named.filter(|room| self.sits_in(room)) {
            self.open(room, cx);
        }
    }

    fn starts_out(&self) -> bool {
        let brought_somewhere = self.room.is_some() || self.routed.is_some() || self.inline;
        let choosing = self.browse.is_some() || self.create.is_some() || self.dm_pick.is_some();
        let doing_something = self.inbox_open || choosing;
        self.holds_account() && self.opened_no_room_here() && !brought_somewhere && !doing_something
    }
}
