//! Who can edit the open room, as the ownership program says (through `policy_view::item`): read
//! while the details are open or the room is archived, and what the reader may do by it. A room with
//! no record keeps the rule it had before policies (Q8).
use ownership_contract::Party;
use policy_view::{Editing, Item, item};
use view::design::Ladder;
use view::methods::Change;
use view::prelude::*;
use view::{Div, Stateful};

use crate::Chat;

const ROOM: &str = "chat-room-policy";

pub(crate) fn room_policy(chat: &mut Chat) -> &mut Editing<Chat> {
    &mut chat.room_policy
}

impl Chat {
    fn reader(&self) -> Option<Party> {
        self.my_account().map(Party::Account)
    }

    fn room_item(&self) -> Option<Item> {
        let info = self.room_info()?;
        Some(Item {
            program: chat_contract::PROGRAM.to_owned(),
            key: chat_contract::tables::CHANNELS.key(&info.channel.id),
            label: format!("#{}", info.channel.name),
        })
    }

    pub(crate) fn settle_policies(&mut self, cx: &mut Context<Self>) {
        let reader = self.reader();
        let archived = self.room_info().is_some_and(|info| info.channel.archived);
        let asked = self.details.is_some() || archived;
        match self.room_item().filter(|_| asked) {
            Some(room) => item::hold(self, room_policy, room, reader, cx),
            None => item::let_go(self, room_policy),
        }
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

    pub(crate) fn ownership_moved(&mut self, change: Option<Change>, cx: &mut Context<Self>) {
        item::moved(self, room_policy, change.as_ref(), cx);
    }
}

pub(crate) fn room_row(
    chat: &Chat,
    cx: &mut Context<Chat>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let dm = chat
        .room_info()
        .is_some_and(|info| chat_contract::is_direct(&info.channel.id));
    if dm {
        return None;
    }
    item::row(&chat.room_policy, ROOM, room_policy, cx, ladder, theme)
}

pub(crate) fn sheet(
    chat: &Chat,
    cx: &mut Context<Chat>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    item::sheet(
        &chat.room_policy,
        ROOM,
        &chat.session.chain_id,
        room_policy,
        cx,
        ladder,
        theme,
    )
}
