//! E edits and Delete deletes a message the reader wrote: the one under the pointer, else the one the
//! keys are on; Delete opens the usual confirmation. Shift with an arrow takes the messages it passes,
//! as a click with Shift does, and Copy copies them.
use view::Keystroke;

use crate::message::ChatMessage;
use crate::{Conversation, Mode, Pane};

const EDIT: &str = "e";
const DELETES: [&str; 2] = ["backspace", "delete"];
pub(crate) const TAKES_MORE: [&str; 2] = ["shift-up", "shift-down"];
pub(crate) const COPIES: &str = "secondary-c";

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

pub(crate) fn takes_to(keystroke: &Keystroke, from: usize, count: usize) -> Option<usize> {
    let modifiers = keystroke.modifiers;
    let holds_another = modifiers.control | modifiers.alt | modifiers.platform | modifiers.function;
    let is_shift_alone = modifiers.shift & !holds_another;
    if !is_shift_alone {
        return None;
    }
    let to = match keystroke.key.as_str() {
        "up" => from.checked_sub(1)?,
        "down" => from + 1,
        _ => return None,
    };
    (to < count).then_some(to)
}

impl Conversation {
    pub(crate) fn takes(&self, pane: Pane) -> bool {
        self.copy.is_some_and(|range| range.pane == pane)
    }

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
}
