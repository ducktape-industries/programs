//! The reader's Full-width messages setting, one for the account's phones and one for its desktops
//! (`kept`): each offers its own and, while it is on, conversations-view gives a message's words the
//! whole width there (`conversations_contract::frame::Given::full_width`). On a desktop those are the
//! words of a thread and of one talk: a room whose threads open beside it stays rows beside their faces,
//! in the order they were said, and the thread has the greater half of the window. A desktop's room then
//! drops the reader's rooms from its name too (`rooms_board.rs`).
use serde::{Deserialize, Serialize};
use view::design::{Ladder, SidePane};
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

    /// Whether the words of the thread under `root`, or of the room itself, take their whole width.
    pub(crate) fn words_take_the_whole_width(&self, id: &str, root: Option<u64>, cx: &App) -> bool {
        let is_one_talk = chat_contract::is_direct(id) || self.is_unheld(id);
        let has_threads_beside = !cx.touch() && !is_one_talk && !self.threads_below(cx);
        let is_beside_its_threads = root.is_none() && has_threads_beside;
        self.draws_full_width(cx) && !is_beside_its_threads
    }

    /// The pane the thread beside the room stands in.
    pub(crate) fn thread_pane(&self, cx: &App) -> SidePane {
        self.layout.thread_pane(self.draws_full_width(cx))
    }
}

pub(crate) fn setting(
    chat: &Chat,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Chat>,
) -> Stateful<Div> {
    let flip = cx.listener(|chat, _: &ClickEvent, _, cx| chat.flip_full_width(cx));
    let about = match (cx.touch(), chat.threads_below(cx)) {
        (true, _) => words::FULL_WIDTH_MESSAGES_ABOUT,
        (false, true) => words::FULL_WIDTH_MESSAGES_ABOUT_ON_DESKTOPS,
        (false, false) => words::FULL_WIDTH_THREADS_ABOUT,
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
