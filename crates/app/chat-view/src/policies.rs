//! Who can edit the open room, as the ownership program says (through `policy_view::item`): read
//! while the details are open or the room is archived, and what the reader may do by it. A room with
//! no record keeps the rule it had before policies (Q8).
use ownership_contract::Party;
use policy_view::{Item, Label};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::Chat;

const ROOM: &str = "chat-room-policy";

impl Chat {
    fn reader(&self) -> Option<Party> {
        self.my_account().map(Party::Account)
    }

    fn room_item(&self) -> Option<Item> {
        let info = self.room_info()?;
        Some(Item {
            program: chat_contract::PROGRAM.to_owned(),
            key: chat_contract::owned_key(&info.channel.id),
            label: Label::Name(format!("#{}", info.channel.name)),
        })
    }

    pub(crate) fn settle_policies(&mut self, cx: &mut Context<Self>) {
        let reader = self.reader();
        let archived = self.room_info().is_some_and(|info| info.channel.archived);
        let asked = self.details.is_some() || archived;
        match self.room_item().filter(|_| asked) {
            Some(room) => self.room_policy.hold(room, reader, cx),
            None => self.room_policy.let_go(cx),
        }
    }

    /// Whether the reader may seat someone: any account does in a channel open to all, and in one
    /// for members only whoever may change it.
    pub(crate) fn may_add_members(&self) -> bool {
        let is_open = (self.room_info()).is_some_and(|info| !info.channel.members_only());
        self.holds_account() & (is_open | self.may_change_room())
    }

    pub(crate) fn may_change_room(&self) -> bool {
        let read = self
            .room_item()
            .and_then(|room| self.room_policy.admits(&room));
        read.unwrap_or_else(|| {
            self.room_info()
                .is_some_and(|info| Some(&info.channel.owner) == self.me().as_ref())
        })
    }
}

pub(crate) fn room_row(chat: &Chat, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    let dm = chat
        .room_info()
        .is_some_and(|info| chat_contract::is_direct(&info.channel.id));
    if dm {
        return None;
    }
    chat.room_policy.row(ROOM, ladder, theme)
}

pub(crate) fn sheet(chat: &Chat, ladder: &Ladder, theme: &Theme) -> Option<AnyElement> {
    let chain = &chat.session.chain_id;
    chat.room_policy.sheet(ROOM, chain, ladder, theme)
}
