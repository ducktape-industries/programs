//! Where a room's thread opens: on a phone on a page of its own, which below its message would leave
//! too narrow to read, and on a desktop below its message or in the pane beside the room, as the
//! reader set it for all of the account's desktops (`kept`). Chat answers conversations-view's
//! `ThreadOpen` by it.
use serde::{Deserialize, Serialize};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Chat, words};

#[derive(Serialize, Deserialize, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ThreadsOpen {
    BelowTheirMessage,
    #[default]
    BesideTheRoom,
}

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct ThreadsOpening {
    pub(crate) open: ThreadsOpen,
}

impl ThreadsOpening {
    pub(crate) fn below(&self) -> bool {
        self.open == ThreadsOpen::BelowTheirMessage
    }
}

impl Chat {
    pub(crate) fn flip_threads_open(&mut self, cx: &mut Context<Self>) {
        self.threads_open.open = match self.threads_open.open {
            ThreadsOpen::BelowTheirMessage => ThreadsOpen::BesideTheRoom,
            ThreadsOpen::BesideTheRoom => ThreadsOpen::BelowTheirMessage,
        };
        self.close_thread_beside(cx);
        self.save_threads_open(cx);
        cx.notify();
    }

    pub(crate) fn threads_below(&self, cx: &App) -> bool {
        let as_set = self.threads_open.below() && !cx.touch();
        as_set || self.inline
    }
}

pub(crate) fn setting(
    chat: &Chat,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Chat>,
) -> Stateful<Div> {
    let flip = cx.listener(|chat, _: &ClickEvent, _, cx| chat.flip_threads_open(cx));
    let switch = design::switch(
        "chat-settings-threads-switch",
        words::THREADS_BELOW,
        chat.threads_open.below(),
        true,
        ladder,
        theme,
        flip,
    );
    design::setting_row(
        "chat-settings-threads",
        words::THREADS_BELOW,
        words::THREADS_BELOW_ABOUT,
        switch,
        ladder,
        theme,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn threads_open_beside_the_room_until_the_reader_sets_otherwise() {
        let opening = ThreadsOpening::default();
        assert!(!opening.below());
        let below = ThreadsOpening {
            open: ThreadsOpen::BelowTheirMessage,
        };
        assert!(below.below());
    }
}
