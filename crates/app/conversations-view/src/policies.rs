//! Who can edit the message whose menu is open, as the ownership program says (through
//! `policy_view::item`): read while its menu or its sheet asks it, and what the reader may do by it.
//! A message with no record keeps the rule it had before policies: its author edits it.
use ownership_role::Party;
use policy_view::{Item, Label};
use view::design::Ladder;
use view::prelude::*;

use crate::{Conversation, Pane};

const MESSAGE: &str = "chat-message-policy";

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
        let shown = self.shown(pane);
        let row = shown.row(seq)?;
        Some(Item {
            program: conversations_contract::PROGRAM.to_owned(),
            key: conversations_contract::owned_key(&row.message_id),
            label: Label::Words(crate::sentences::this_message_in_text),
        })
    }

    pub(crate) fn settle_policies(&mut self, cx: &mut Context<Self>) {
        let reader = self.reader();
        let menu = self.menu.as_ref().map(|menu| (menu.pane, menu.seq));
        match menu.and_then(|(pane, seq)| self.message_item(pane, seq)) {
            Some(message) => self.message_policy.hold(message, reader, cx),
            None if !self.message_policy.sheet_is_open() => self.message_policy.let_go(cx),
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
        let standing = (self.shown(pane).row(seq)).is_some_and(|row| !row.deleted);
        let writes = standing && self.may_write();
        Offered {
            react: writes,
            edit: writes && self.editable(pane, seq) && self.may_edit(pane, seq),
            delete: standing && self.may_delete(pane, seq),
            thread: self.offers_thread(pane, seq),
        }
    }

    /// Whether a message's thread is to be written in, or has replies to read. A reply posted to
    /// the channel too is one of its thread's. A card writes none, and its message's own replies
    /// button opens what there is to read.
    pub(crate) fn offers_thread(&self, pane: Pane, seq: u64) -> bool {
        let shown = self.shown(pane);
        let row = shown.row(seq).filter(|row| row.seq > 0 && !row.deleted);
        let has_use = row.is_some_and(|row| {
            let has_replies = row.thread.is_some() | (row.reply_count > 0);
            self.writes_here() | has_replies
        });
        let has_threads = (self.room.as_ref()).is_some_and(|room| crate::place::threads(&room.id));
        let takes_replies = has_threads & self.takes_thread_replies();
        let is_a_card = self.inline_post().is_some();
        (pane == Pane::Timeline) & !is_a_card & has_use & takes_replies
    }

    pub(crate) fn who_can_edit(&mut self, pane: Pane, seq: u64, cx: &mut Context<Self>) {
        let Some(message) = self.message_item(pane, seq) else {
            return;
        };
        let reader = self.reader();
        self.menu = None;
        self.message_policy.hold(message, reader, cx);
        self.message_policy.open_sheet(cx);
    }
}

pub(crate) fn sheet(chat: &Conversation, ladder: &Ladder, theme: &Theme) -> Option<AnyElement> {
    let chain = &chat.session.chain_id;
    chat.message_policy.sheet(MESSAGE, chain, ladder, theme)
}
