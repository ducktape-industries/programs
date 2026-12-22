//! Who can edit the message whose menu is open, as the ownership program says (through
//! `policy_view::item`): read while its menu or its sheet asks it, and what the reader may do by it.
//! A message with no record keeps the rule it had before policies: its author edits it.
use ownership_contract::Party;
use policy_view::{Editing, Item, Sheet, item};
use view::design::Ladder;
use view::methods::Change;
use view::prelude::*;

use crate::{Conversation, Pane};

const MESSAGE: &str = "chat-message-policy";

pub(crate) fn message_policy(chat: &mut Conversation) -> &mut Editing<Conversation> {
    &mut chat.message_policy
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Offered {
    pub(crate) react: bool,
    pub(crate) edit: bool,
    pub(crate) delete: bool,
    pub(crate) thread: bool,
}

impl Conversation {
    fn reader(&self) -> Option<Party> {
        self.my_account().map(Party::Account)
    }

    pub(crate) fn message_item(&self, pane: Pane, seq: u64) -> Option<Item> {
        let row = self.shown(pane).find(|row| row.seq == seq)?;
        Some(Item {
            program: conversations_contract::PROGRAM.to_owned(),
            key: conversations_contract::tables::MESSAGE_IDS.key(&row.message_id),
            label: "this message".to_owned(),
        })
    }

    pub(crate) fn settle_policies(&mut self, cx: &mut Context<Self>) {
        let reader = self.reader();
        let menu = self.menu.as_ref().map(|menu| (menu.pane, menu.seq));
        match menu.and_then(|(pane, seq)| self.message_item(pane, seq)) {
            Some(message) => item::hold(self, message_policy, message, reader, cx),
            None if self.message_policy.sheet.is_none() => item::let_go(self, message_policy),
            None => {}
        }
    }

    pub(crate) fn may_edit(&self, pane: Pane, seq: u64) -> bool {
        let read = self
            .message_item(pane, seq)
            .and_then(|message| self.message_policy.admits(&message));
        read.unwrap_or_else(|| self.wrote(pane, seq))
    }

    pub(crate) fn offered(&self, pane: Pane, seq: u64) -> Offered {
        let standing = self.shown(pane).any(|row| row.seq == seq && !row.deleted);
        let writes = standing && self.may_write();
        let threads = self
            .room
            .as_ref()
            .is_some_and(|room| crate::place::threads(&room.id));
        Offered {
            react: writes,
            edit: writes && self.editable(pane, seq) && self.may_edit(pane, seq),
            delete: standing && self.may_delete(pane, seq),
            thread: standing && pane == Pane::Timeline && threads && self.takes_thread_replies(),
        }
    }

    pub(crate) fn who_can_edit(&mut self, pane: Pane, seq: u64, cx: &mut Context<Self>) {
        let Some(message) = self.message_item(pane, seq) else {
            return;
        };
        let reader = self.reader();
        self.menu = None;
        item::hold(self, message_policy, message, reader, cx);
        item::open_sheet(self, message_policy, Sheet::About, cx);
    }

    pub(crate) fn ownership_moved(&mut self, change: Option<Change>, cx: &mut Context<Self>) {
        item::moved(self, message_policy, change.as_ref(), cx);
    }
}

pub(crate) fn sheet(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    item::sheet(
        &chat.message_policy,
        MESSAGE,
        &chat.session.chain_id,
        message_policy,
        cx,
        ladder,
        theme,
    )
}
