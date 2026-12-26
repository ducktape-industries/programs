//! The reader's Fold long messages setting, one for all of the account's devices (`kept`): while it
//! is on, conversations-view draws a long message shut until the reader opens it
//! (`conversations_contract::frame::Given::fold`).
use serde::{Deserialize, Serialize};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Chat, words};

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct Folds {
    pub(crate) on: bool,
}

impl Chat {
    fn flip_folding(&mut self, cx: &mut Context<Self>) {
        self.folds.on = !self.folds.on;
        self.save_folding(cx);
        cx.notify();
    }
}

pub(crate) fn setting(
    chat: &Chat,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Chat>,
) -> Stateful<Div> {
    let flip = cx.listener(|chat, _: &ClickEvent, _, cx| chat.flip_folding(cx));
    let switch = design::switch(
        "chat-settings-fold-switch",
        words::FOLD_LONG_MESSAGES,
        chat.folds.on,
        true,
        ladder,
        theme,
        flip,
    );
    design::setting_row(
        "chat-settings-fold",
        words::FOLD_LONG_MESSAGES,
        words::FOLD_LONG_MESSAGES_ABOUT,
        switch,
        ladder,
        theme,
    )
}
