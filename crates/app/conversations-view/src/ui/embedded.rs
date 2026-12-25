//! A thing a link names, as the SDK's link card: under the block that writes the link, or under the message the
//! thing itself links (`linking`), at most a third of the pane tall or whole where its reader answers (`offers`).
//! A message's is titled by its place (`cards`); any other says how its thing stands, turning as it moves (`linked`).
use view::design::{Face, Ladder, LinkCard, LinkMoved, LinkStanding};
use view::prelude::*;

use crate::message::ChatMessage;
use crate::{Conversation, Pane};

const STANDS_BY: Face = Face::of(18.);

pub(crate) fn linking(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let arriving = chat.arrives(pane, &message.id);
    (chat.linking_under(message.seq).iter())
        .map(|link| {
            let id = format!("chat-message-{}-linking-{link}", message.id);
            view(chat, id, link.clone(), arriving, cx, theme, ladder)
        })
        .collect()
}

pub(crate) fn view(
    chat: &Conversation,
    id: String,
    link: String,
    arriving: bool,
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
    let its_line = match chat.full_width {
        true => Ladder {
            secondary: ladder.caption,
            avatar_inline: STANDS_BY,
            ..*ladder
        },
        false => *ladder,
    };
    let label = (message.as_ref())
        .and_then(|card| card.title.as_deref())
        .or_else(|| chat.preview_label(&link));
    let standing = match &message {
        Some(_) => None,
        None => chat.linked_line(&link),
    };
    let moved = standing.as_ref().and_then(|_| chat.linked_move(&link, cx));
    let standing = standing.map(|line| LinkStanding {
        words: line.words(),
        moved: moved.map(|moved| LinkMoved {
            from: working_view::line_at_rest(
                format!("{id}-stood"),
                &moved.from.0,
                theme,
                &its_line,
            )
            .into_any_element(),
            times: moved.times,
            tone: line.tone(theme),
        }),
        line: working_view::line(format!("{id}-stands"), &line, None, theme, &its_line)
            .into_any_element(),
    });
    let card = LinkCard {
        link: &link,
        label,
        caption: message.as_ref().and_then(|card| card.caption.as_deref()),
        standing,
        unfolded: chat.card_open(&id, &link),
        whole: chat.offer_stands(&link).whole,
        arriving,
        slim: chat.full_width,
        frame_h: crate::peek::embed_cap,
    };
    let card = design::link_card(&id, card, ladder, theme, toggle, open);
    card.bg(theme.background).into_any_element()
}
