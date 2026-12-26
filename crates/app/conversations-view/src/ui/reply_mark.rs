//! The unread indication on the existing thread button, shared by both layouts.
use view::prelude::*;
use view::{Div, Stateful};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Replies(pub(crate) Option<u64>);

impl Replies {
    pub(crate) fn of(chat: &crate::Conversation, root: u64) -> Self {
        Self(chat.has_unread_replies(root).then_some(root))
    }

    pub(crate) fn label(self, text: &str) -> String {
        let action = crate::words::open_thread(text);
        match self.0 {
            Some(_) => format!("{action}, unread replies"),
            None => action,
        }
    }

    pub(crate) fn counted(chat: &crate::Conversation, root: u64) -> bool {
        (chat.room.as_ref()).is_some_and(|room| room.counted.contains(&root))
    }

    pub(crate) fn count(chat: &crate::Conversation, root: u64, said: String) -> Stateful<Div> {
        div()
            .id(said.clone())
            .when(Self::counted(chat, root), |count| {
                count.motion(design::arrives())
            })
            .child(said)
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
