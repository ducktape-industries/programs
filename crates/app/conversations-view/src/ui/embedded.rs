//! A link a view opens, under its block: the view SDK's link card, unfolded and folded by this
//! view's folds, at most a third of the pane tall, and opened in a pane as any of its links is; a link to
//! a message is titled by its place, captioned by the message and opened at the place (`cards`).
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
    let message = chat.message_card(&link);
    let opens = (message.as_ref())
        .and_then(|card| card.opens.clone())
        .unwrap_or_else(|| link.clone());
    let open = cx.listener(move |chat: &mut Conversation, _: &ClickEvent, _, cx| {
        chat.open_in_pane(opens.clone(), cx)
    });
    let label = (message.as_ref())
        .and_then(|card| card.title.as_deref())
        .or_else(|| chat.preview_label(&link));
    let card = LinkCard {
        link: &link,
        label,
        caption: message.as_ref().and_then(|card| card.caption.as_deref()),
        unfolded: chat.opened(&id),
        frame_h: px(chat.embed_cap()),
    };
    design::link_card(&id, card, ladder, theme, toggle, open).into_any_element()
}
