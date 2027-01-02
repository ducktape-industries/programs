//! Message keys act on the message under the pointer, else the one the keys are on. Reply opens its
//! thread. Edit and Delete are for one's own messages alone. Shift with an arrow takes
//! the messages it passes, as a click with Shift does, and Copy copies them, which no person moves.
use gallery_view::{FIT, ZOOM_IN, ZOOM_OUT};
use view::{Context, Keystroke, Shortcut};
use writing_view::Format;

use crate::composer::{Draft, Target};
use crate::message::ChatMessage;
use crate::{Conversation, Mode, Pane};

pub(crate) const SHORTCUTS: &[Shortcut] = &[
    Shortcut::FIND,
    Format::Bold.shortcut(),
    Format::Italic.shortcut(),
    Format::Code.shortcut(),
    THREAD,
    EDIT,
    DELETE,
    Format::Link.shortcut(),
    Format::CodeBlock.shortcut(),
    Format::Quote.shortcut(),
    ZOOM_IN,
    ZOOM_OUT,
    FIT,
];
pub(crate) const THREAD: Shortcut = Shortcut::new(
    "message/reply-in-thread",
    crate::sentences::reply_in_thread,
    &["t"],
)
.while_not_typing()
.in_part(MESSAGES);
pub(crate) const EDIT: Shortcut =
    Shortcut::new("message/edit", crate::sentences::edit_your_message, &["e"])
        .while_not_typing()
        .in_part(MESSAGES);
pub(crate) const DELETE: Shortcut = Shortcut::new(
    "message/delete",
    crate::sentences::delete_your_message,
    &["backspace", "delete"],
)
.while_not_typing()
.in_part(MESSAGES);
/// The formats whose keys a composer hears.
pub(crate) const FORMATS: [Format; 6] = [
    Format::Bold,
    Format::Italic,
    Format::Code,
    Format::Link,
    Format::CodeBlock,
    Format::Quote,
];
const MESSAGES: &str = "messages";
pub(crate) const TAKES_MORE: [&str; 2] = ["shift-up", "shift-down"];
pub(crate) const COPIES: &str = "secondary-c";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OwnMessage {
    pub(crate) seq: u64,
    edits: bool,
    deletes: bool,
}

impl OwnMessage {
    pub(crate) fn offers(&self, mode: Mode) -> bool {
        match mode {
            Mode::Editing => self.edits,
            Mode::Delete => self.deletes,
            _ => false,
        }
    }
}

pub(crate) fn up() -> view::wire::KeyClaim {
    use view::wire::keyboard::{Key, Named};
    view::wire::KeyClaim {
        key: Key::Named(Named::ArrowUp),
        modifiers: Default::default(),
        command: false,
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
    pub(crate) fn up_to_messages(&self, target: &Target, draft: &Draft) -> bool {
        let post = matches!(target, Target::Post { thread: None, .. });
        let empty = post && !draft.is_written() && draft.field.text().is_empty();
        empty && !self.messages(Pane::Timeline).is_empty()
    }

    pub(crate) fn takes(&self, pane: Pane) -> bool {
        (self.copy).is_some_and(|range| range.pane == pane && range.head.is_some())
    }

    pub(crate) fn own_message(&self, pane: Pane, message: &ChatMessage) -> Option<OwnMessage> {
        let standing = !message.pending && !message.deleted && message.seq > 0;
        if !standing || self.editing().is_some() || !self.wrote(pane, message.seq) {
            return None;
        }
        let offered = self.offered(pane, message.seq);
        (offered.edit || offered.delete).then_some(OwnMessage {
            seq: message.seq,
            edits: offered.edit,
            deletes: offered.delete,
        })
    }

    pub(crate) fn message_under_keys<'a>(
        &self,
        pane: Pane,
        messages: &'a [ChatMessage],
        active: Option<u64>,
    ) -> Option<&'a ChatMessage> {
        let pointed = (self.hovered)
            .filter(|hovered| hovered.key.0 == pane)
            .map(|hovered| hovered.key.1);
        let under = |seq: u64| messages.iter().find(|message| message.seq == seq);
        pointed.and_then(under).or_else(|| active.and_then(under))
    }

    pub(crate) fn reply_by_key(&mut self, pane: Pane, seq: u64, cx: &mut Context<Self>) {
        let offered = self.editing().is_none() && self.offers_thread(pane, seq);
        if !offered {
            return;
        }
        self.reply_in_thread(self.in_thread(pane, seq), cx);
        cx.notify();
    }
}
