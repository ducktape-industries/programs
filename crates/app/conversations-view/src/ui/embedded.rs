//! A link a view opens, under its block: the view SDK's link card, unfolded and folded by this
//! view's folds, a third of the pane tall, and opened in a pane as any of its links is.
use view::design::{Ladder, LinkCard};
use view::prelude::*;

use crate::Conversation;

pub(crate) fn view(
    chat: &Conversation,
    id: String,
    link: String,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let toggled = id.clone();
    let toggle = cx.listener(move |chat: &mut Conversation, _: &ClickEvent, _, cx| {
        chat.toggle_opened(&toggled, cx)
    });
    let paned = link.clone();
    let open = cx.listener(move |chat: &mut Conversation, _: &ClickEvent, _, cx| {
        chat.open_in_pane(paned.clone(), cx)
    });
    let card = LinkCard {
        link: &link,
        label: chat.preview_label(&link),
        unfolded: chat.opened(&id),
        frame_h: px(chat.embed_cap()),
    };
    design::link_card(&id, card, ladder, theme, toggle, open).into_any_element()
}
