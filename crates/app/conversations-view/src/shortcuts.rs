//! The shortcuts a conversation hears. Edit and Delete are for a message the reader wrote: the one under
//! the pointer, else the one the keys are on; Delete opens the usual confirmation. Shift with an arrow takes
//! the messages it passes, as a click with Shift does, and Copy copies them, which no person moves.
use view::{Keystroke, Shortcut, Words};

use crate::message::ChatMessage;
use crate::{Conversation, Mode, Pane};

pub(crate) const SHORTCUTS: &[Shortcut] = &[
    Shortcut::FIND,
    Shortcut::BOLD,
    Shortcut::ITALIC,
    Shortcut::CODE,
    EDIT,
    DELETE,
    LINK,
    CODE_BLOCK,
    QUOTE,
    ZOOM_IN,
    ZOOM_OUT,
    FIT,
];
pub(crate) const EDIT: Shortcut = Shortcut::new(
    "message/edit",
    Words::new("Edit your message", "내 메시지 고치기"),
    &["e"],
)
.while_not_typing()
.in_part(MESSAGES);
pub(crate) const DELETE: Shortcut = Shortcut::new(
    "message/delete",
    Words::new("Delete your message", "내 메시지 지우기"),
    &["backspace", "delete"],
)
.while_not_typing()
.in_part(MESSAGES);
const LINK: Shortcut = Shortcut::new(
    "write/link",
    Words::new("Link", "링크"),
    &["secondary-shift-k"],
)
.while_typing();
const CODE_BLOCK: Shortcut = Shortcut::new(
    "write/code-block",
    Words::new("Code block", "코드 블록"),
    &["secondary-shift-c"],
)
.while_typing();
const QUOTE: Shortcut =
    Shortcut::new("write/quote", Words::new("Quote", "인용"), &["secondary-("]).while_typing();
pub(crate) const ZOOM_IN: Shortcut = Shortcut::new(
    "picture/zoom-in",
    Words::new("Zoom in on a picture", "사진 확대"),
    &["+"],
)
.while_not_typing()
.in_part(PICTURE);
pub(crate) const ZOOM_OUT: Shortcut = Shortcut::new(
    "picture/zoom-out",
    Words::new("Zoom out", "사진 축소"),
    &["-"],
)
.while_not_typing()
.in_part(PICTURE);
pub(crate) const FIT: Shortcut = Shortcut::new(
    "picture/fit",
    Words::new("Fit the picture", "사진 전체 보기"),
    &["0"],
)
.while_not_typing()
.in_part(PICTURE);
pub(crate) const MARKS: [(Shortcut, &str); 6] = [
    (Shortcut::BOLD, "bold"),
    (Shortcut::ITALIC, "italic"),
    (Shortcut::CODE, "code"),
    (LINK, "link"),
    (CODE_BLOCK, "code-block"),
    (QUOTE, "quote"),
];
const MESSAGES: &str = "messages";
const PICTURE: &str = "picture";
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
