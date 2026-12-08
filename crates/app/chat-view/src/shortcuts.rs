//! E edits and Delete deletes a message the reader wrote: the one under the pointer, else the one the
//! keys are on; Delete opens the usual confirmation.
use view::Keystroke;

use crate::message::ChatMessage;
use crate::{Chat, Mode, Pane};

const EDIT: &str = "e";
const DELETES: [&str; 2] = ["backspace", "delete"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OwnMessage {
    pub(crate) seq: u64,
    pub(crate) rev: u32,
    edits: bool,
    deletes: bool,
}

impl OwnMessage {
    pub(crate) fn mode_for(&self, keystroke: &Keystroke) -> Option<Mode> {
        if keystroke.modifiers.modified() {
            return None;
        }
        let key = keystroke.key.as_str();
        match key == EDIT {
            true => self.edits.then_some(Mode::Editing),
            false => (self.deletes && DELETES.contains(&key)).then_some(Mode::Delete),
        }
    }

    pub(crate) fn every_key() -> Vec<&'static str> {
        [EDIT].into_iter().chain(DELETES).collect()
    }
}

impl Chat {
    pub(crate) fn own_message(&self, pane: Pane, message: &ChatMessage) -> Option<OwnMessage> {
        let standing = !message.pending && !message.deleted && message.seq > 0;
        if !standing || self.editing().is_some() || !self.wrote(pane, message.seq) {
            return None;
        }
        let offered = self.offered(pane, message.seq);
        (offered.edit || offered.delete).then_some(OwnMessage {
            seq: message.seq,
            rev: message.rev,
            edits: offered.edit,
            deletes: offered.delete,
        })
    }

    pub(crate) fn own_message_under_keys(
        &self,
        pane: Pane,
        active: Option<u64>,
    ) -> Option<OwnMessage> {
        let pointed = (self.hovered)
            .filter(|hovered| hovered.key.0 == pane)
            .map(|hovered| hovered.key.1);
        let messages = self.messages(pane);
        let under = |seq: u64| messages.iter().find(|message| message.seq == seq);
        let message = pointed.and_then(under).or_else(|| active.and_then(under))?;
        self.own_message(pane, message)
    }

    pub(crate) fn own_message_pointed(&self) -> Option<(Pane, OwnMessage)> {
        let (pane, seq) = self.hovered?.key;
        let messages = self.messages(pane);
        let message = messages.iter().find(|message| message.seq == seq)?;
        Some((pane, self.own_message(pane, message)?))
    }
}
