//! The reader's Full-width messages setting, one for all of the account's devices (`kept`): while it
//! is on, conversations-view gives a message's words the whole width of a phone
//! (`conversations_contract::frame::Given::full_width`). Only a phone offers it and hands it on.
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Chat, words};

#[derive(Default)]
pub(crate) struct FullWidth {
    pub(crate) on: bool,
}

impl Chat {
    fn flip_full_width(&mut self, cx: &mut Context<Self>) {
        self.full_width.on = !self.full_width.on;
        self.save_full_width(cx);
        cx.notify();
    }

    pub(crate) fn draws_full_width(&self, cx: &App) -> bool {
        self.full_width.on && cx.touch()
    }
}

pub(crate) fn setting(
    chat: &Chat,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Chat>,
) -> Stateful<Div> {
    let flip = cx.listener(|chat, _: &ClickEvent, _, cx| chat.flip_full_width(cx));
    let switch = design::switch(
        "chat-settings-full-width-switch",
        words::FULL_WIDTH_MESSAGES,
        chat.full_width.on,
        true,
        ladder,
        theme,
        flip,
    );
    design::setting_row(
        "chat-settings-full-width",
        words::FULL_WIDTH_MESSAGES,
        words::FULL_WIDTH_MESSAGES_ABOUT,
        switch,
        ladder,
        theme,
    )
}
