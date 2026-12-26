//! The reader's Full-width messages setting, one for the account's phones and one for its desktops
//! (`kept`): each offers its own and, while it is on, conversations-view gives a message's words the
//! whole width there (`conversations_contract::frame::Given::full_width`). A desktop's room then drops
//! the reader's rooms from its name too (`rooms_board.rs`).
use serde::{Deserialize, Serialize};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Chat, words};

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct FullWidth {
    pub(crate) on_phones: bool,
    pub(crate) on_desktops: bool,
}

impl Chat {
    fn flip_full_width(&mut self, cx: &mut Context<Self>) {
        let on = !self.draws_full_width(cx);
        match cx.touch() {
            true => self.full_width.on_phones = on,
            false => self.full_width.on_desktops = on,
        }
        self.save_full_width(on, cx);
        cx.notify();
    }

    pub(crate) fn draws_full_width(&self, cx: &App) -> bool {
        match cx.touch() {
            true => self.full_width.on_phones,
            false => self.full_width.on_desktops,
        }
    }
}

pub(crate) fn setting(
    chat: &Chat,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Chat>,
) -> Stateful<Div> {
    let flip = cx.listener(|chat, _: &ClickEvent, _, cx| chat.flip_full_width(cx));
    let about = match cx.touch() {
        true => words::FULL_WIDTH_MESSAGES_ABOUT,
        false => words::FULL_WIDTH_MESSAGES_ABOUT_ON_DESKTOPS,
    };
    let switch = design::switch(
        "chat-settings-full-width-switch",
        words::FULL_WIDTH_MESSAGES,
        chat.draws_full_width(cx),
        true,
        ladder,
        theme,
        flip,
    );
    design::setting_row(
        "chat-settings-full-width",
        words::FULL_WIDTH_MESSAGES,
        about,
        switch,
        ladder,
        theme,
    )
}
