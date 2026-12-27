//! The button on a message that opens its thread, or hides the one open below it, for both layouts:
//! what it says and is called, and the mark of the unread replies behind it. Over the thread it hides
//! it is the label of its replies (`ui/below.rs`).
use view::prelude::*;
use view::{Div, Stateful};

use crate::message::ChatMessage;
use crate::{Conversation, Pane, words};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Replies(Option<u64>);

impl Replies {
    pub(crate) fn of(chat: &Conversation, root: u64) -> Self {
        Self(chat.has_unread_replies(root).then_some(root))
    }

    pub(crate) fn counted(chat: &Conversation, root: u64) -> bool {
        (chat.room.as_ref()).is_some_and(|room| room.counted.contains(&root))
    }

    pub(crate) fn dot(self, theme: &Theme) -> Option<impl IntoElement + use<>> {
        self.0.map(|root| {
            div()
                .id(format!("chat-unread-replies-{root}"))
                .size(design::space::XS)
                .flex_none()
                .rounded_full()
                .bg(theme.accent)
        })
    }
}

/// A message's thread button, which says how many replies it has and is called what a press on it does.
pub(crate) struct ThreadButton {
    pub(crate) said: Stateful<Div>,
    pub(crate) name: String,
    /// The thread stands open below the message, and a press hides it.
    pub(crate) hides: bool,
    pub(crate) unread: Replies,
}

impl ThreadButton {
    pub(crate) fn stands(chat: &Conversation, message: &ChatMessage, pane: Pane) -> bool {
        let is_a_reply = message.thread.is_some();
        let has_replies = message.reply_count > 0 || chat.threaded(pane, message.seq);
        pane == Pane::Timeline && !chat.flat() && (is_a_reply || has_replies)
    }

    pub(crate) fn on(chat: &Conversation, message: &ChatMessage, pane: Pane) -> Option<Self> {
        Self::stands(chat, message, pane).then(|| match message.thread {
            Some(_) => Self::of_a_reply(),
            None => Self::of_a_root(chat, message),
        })
    }

    fn of_a_reply() -> Self {
        Self {
            said: div().id("said").child(words::IN_A_THREAD),
            name: words::open_thread(&words::IN_A_THREAD),
            hides: false,
            unread: Replies(None),
        }
    }

    fn of_a_root(chat: &Conversation, message: &ChatMessage) -> Self {
        let hides = chat.threaded(Pane::Timeline, message.seq);
        let says = words::replies(message.reply_count);
        let does = match hides {
            true => words::hide_replies(message.reply_count),
            false => words::open_thread(&says),
        };
        let unread = Replies::of(chat, message.seq);
        let name = match unread {
            Replies(Some(_)) => words::with_unread_replies(&does),
            Replies(None) => does,
        };
        let is_counted = Replies::counted(chat, message.seq);
        let said = div()
            .id(says.clone())
            .when(is_counted, |said| said.motion(design::arrives()))
            .child(says);
        Self {
            said,
            name,
            hides,
            unread,
        }
    }
}
