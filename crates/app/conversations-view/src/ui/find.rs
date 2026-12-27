//! The find bar over the open room: the view SDK's, asking the room's find, its next match the
//! older one above.
use view::design::Ladder;
use view::find::Bar;
use view::prelude::*;
use view::wire;

use crate::Conversation;
use crate::find::FIELD;

const FIND_IN_CHANNEL: Words = Words::new("Find in channel", "채널에서 찾기");

pub(crate) fn bar(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement> {
    let room = chat.find.as_ref()?;
    let changed = cx.listener(|chat, _: &wire::TextChange, _window, cx| {
        chat.find_changed(cx);
        cx.notify();
    });
    let step = cx.listener(|chat, older: &bool, _window, cx| {
        chat.find_step(*older, cx);
        cx.notify();
    });
    let close = cx.listener(|chat, _: &(), window, cx| {
        chat.find_close(window);
        cx.notify();
    });
    let said = chat.find_said();
    let searching = said.as_ref().is_some_and(|(_, searching)| *searching);
    let bar = Bar::new(FIELD, &room.find, FIND_IN_CHANNEL)
        .said(said.map(|(said, _)| said))
        .searching(searching)
        .forward_up()
        .on_change(changed)
        .on_step(step)
        .on_close(close);
    Some(bar.draw(ladder, theme))
}
