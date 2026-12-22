//! A link a view opens, under its block: the view SDK's link card, folded by this view's folds, at most
//! a third of the pane tall, or whole where its reader answers on it (`offers`). A link to a message is titled by
//! its place, captioned by the message and opened there (`cards`); any other says how it stands (`linked`).
use view::design::{Ladder, LinkCard, LinkStanding};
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
    let (toggled, its_link) = (id.clone(), link.clone());
    let toggle = cx.listener(move |chat: &mut Conversation, _: &ClickEvent, _, cx| {
        chat.toggle_card(&toggled, &its_link, cx)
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
    let standing = match &message {
        Some(_) => None,
        None => chat.linked_line(&link),
    };
    let standing = standing.map(|line| LinkStanding {
        words: line.words(),
        line: working_view::line(format!("{id}-stands"), &line, None, theme, ladder)
            .into_any_element(),
    });
    let card = LinkCard {
        link: &link,
        label,
        caption: message.as_ref().and_then(|card| card.caption.as_deref()),
        standing,
        unfolded: chat.card_open(&id, &link),
        whole: chat.offer_stands(&link).whole,
        frame_h: crate::peek::embed_cap,
    };
    design::link_card(&id, card, ladder, theme, toggle, open).into_any_element()
}
