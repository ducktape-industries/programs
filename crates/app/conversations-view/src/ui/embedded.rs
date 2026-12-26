//! A thing a link names, as the SDK's link card: under the block that writes the link, or under the message the
//! thing itself links (`linking`), as wide as `widths::DETAIL`, wider and at most a third of the pane tall
//! once open, or whole where its reader answers (`offers`). It says how its thing stands (`linked`, `cards`).
use std::borrow::Cow;

use view::design::{Face, Ladder, LinkCard, LinkMoved, LinkShows, LinkStanding};
use view::prelude::*;

use crate::message::ChatMessage;
use crate::{Conversation, Pane};

const STANDS_BY: Face = Face::of(18.);

fn a_third_of_the_pane(size: Size<Pixels>) -> Pixels {
    size.height / 3.
}

/// The message a card stands under.
#[derive(Clone, Copy, Default)]
pub(crate) struct Under {
    pub(crate) arrives: bool,
    pub(crate) is_own: bool,
}

pub(crate) fn linking(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let under = Under {
        arrives: chat.arrives(pane, &message.id),
        is_own: super::full::is_own(chat, message),
    };
    (chat.linking_under(message.seq).iter())
        .map(|link| {
            let id = format!("chat-message-{}-linking-{link}", message.id);
            view(chat, id, link.clone(), under, cx, theme, ladder)
        })
        .collect()
}

pub(crate) fn view(
    chat: &Conversation,
    id: String,
    link: String,
    under: Under,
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
    let label = match &message {
        Some(card) => card.title.as_deref().map(Cow::Borrowed),
        None => chat.card_title(&link),
    };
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
    let unfolded = chat.card_open(&id, &link);
    let said = message.as_ref().and_then(|card| card.caption.clone());
    let caption = said.unwrap_or_else(|| chat.link_place(&link));
    let card = LinkCard {
        link: &link,
        label: label.as_deref(),
        caption: &caption,
        standing,
        unfolded,
        shows: match chat.offer_stands(&link).whole {
            true => LinkShows::Whole,
            false => LinkShows::Framed(a_third_of_the_pane),
        },
        arriving: under.arrives,
        slim: chat.full_width,
    };
    let widest = match unfolded {
        true => super::full::COLUMN,
        false => design::widths::DETAIL,
    };
    design::link_card(&id, card, ladder, theme, toggle, open)
        .max_w(widest)
        .when(under.is_own, Styled::ml_auto)
        .bg(theme.background)
        .into_any_element()
}
