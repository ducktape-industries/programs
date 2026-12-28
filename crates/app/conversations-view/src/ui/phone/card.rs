//! The author's card on the phone: who wrote a message, in a sheet, with a direct message to them
//! and their profile, and where words take the whole width what the message's own line no longer says.
use view::prelude::*;

use crate::ui::menu::card::{OPEN_PROFILE, SEND_MESSAGE, who};
use crate::{Conversation, Mode, Pane};
use view::design::Ladder;

pub(super) fn sheet(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let menu = chat
        .menu
        .as_ref()
        .filter(|menu| menu.mode == Mode::Profile)?;
    let author = chat.author(menu.pane, menu.seq)?;
    let account = author.account()?;
    let close = cx.listener(|chat, _: &(), _window, cx| {
        chat.close_menu();
        cx.notify();
    });
    let head = design::sheet_head("chat-card-head", theme)
        .child(who(chat, &author, account, cx, theme, ladder));
    let about = (chat.full_width)
        .then(|| about_the_message(chat, menu.pane, menu.seq, theme, ladder))
        .flatten();
    let send = chat.may_message(&author).then(|| {
        let peer = author.clone();
        let send = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.message_author(peer.clone(), cx);
            cx.notify();
        });
        design::sheet_row(
            SEND_MESSAGE,
            say!(send_message),
            ladder,
            theme,
            Box::new(send),
        )
        .icon("message-circle")
    });
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        chat.close_menu();
        chat.open_link(account.to_string(), cx);
        cx.notify();
    });
    let profile = design::sheet_row(
        OPEN_PROFILE,
        say!(open_profile),
        ladder,
        theme,
        Box::new(open),
    )
    .icon("user");
    let body = div()
        .id("chat-card")
        .flex()
        .flex_col()
        .child(head)
        .children(about)
        .children(send)
        .child(profile);
    Some(
        design::sheet("chat-card-sheet", say!(author_card), ladder, theme)
            .on_dismiss(close)
            .child(body)
            .into_any_element(),
    )
}

fn about_the_message(
    chat: &Conversation,
    pane: Pane,
    seq: u64,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let messages = chat.messages(pane);
    let message = messages.iter().find(|message| message.seq == seq)?;
    crate::post_debug::about(chat, message, theme, ladder)
}
