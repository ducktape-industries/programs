//! Sealing a room can't be taken back, so the details only ask for it: what it does stands whole over
//! the slide that does it, in the desktop's pane and on the phone's sheet alike.
use view::Div;
use view::design::{self, Ladder};
use view::prelude::*;

use crate::{Chat, DetailsSheet, words};

pub(crate) fn asks(chat: &Chat) -> bool {
    let details = chat.details.as_ref();
    details.is_some_and(|details| matches!(details.sheet, Some(DetailsSheet::Seal)))
}

pub(crate) fn ask(chat: &mut Chat, cx: &mut Context<Chat>) {
    chat.open_details_sheet(DetailsSheet::Seal);
    cx.notify();
}

pub(crate) fn slide(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> Div {
    let says = design::Says {
        slide: words::SLIDE_TO_SEAL.said(),
        done: words::SEALING.said(),
        glyph: "lock",
    };
    let track = design::slide_to(
        "chat-details-seal-confirm",
        says,
        (chat.seals.slid, false),
        ladder,
        theme,
        cx,
        |chat| &mut chat.seals.slid,
        |chat, _, cx| {
            chat.close_details_sheet();
            chat.seal_group(cx);
        },
    );
    let cancel = cx.listener(|chat: &mut Chat, _: &ClickEvent, _window, cx| {
        chat.close_details_sheet();
        cx.notify();
    });
    let cancel = design::button(
        "chat-details-seal-cancel",
        words::CANCEL,
        ladder,
        theme,
        cancel,
    )
    .kind(design::Kind::Quiet);
    design::slide_verbs(track, cancel, ladder)
}
