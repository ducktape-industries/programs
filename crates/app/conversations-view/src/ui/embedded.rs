//! A thing a link names, as the SDK's link card: under the block that writes the link, or under the message the
//! thing itself links (`linking`), as wide as `widths::DETAIL`, wider and at most a third of the pane tall
//! once open, or whole where it is one message (`cards`) or its reader answers it (`offers`). It says how its
//! thing stands (`linked`), or who said its message and what, and is drawn by itself as that moves.
use std::borrow::Cow;

use view::accounts::Names;
use view::design::{Face, Ladder, LinkCard, LinkMoved, LinkShows, LinkStanding};
use view::prelude::*;
use view::{Div, Stateful};

use crate::cards::MessageCard;
use crate::in_place::toggles;
use crate::linked::WithoutLine;
use crate::message::ChatMessage;
use crate::{Conversation, Pane};

const STANDS_BY: Face = Face::of(18.);

fn a_third_of_the_pane(size: Size<Pixels>) -> Pixels {
    size.height / 3.
}

/// The message a card stands under.
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) struct Under {
    pub(crate) menu_of: Option<crate::pressed_on::Holder>,
    pub(crate) arrives: bool,
    pub(crate) at_the_right: bool,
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
        menu_of: super::message::menu_of(chat, message, pane),
        arrives: chat.arrives(pane, &message.id),
        at_the_right: super::full::is_own(chat, message),
    };
    (chat.linking_under(message.seq).iter())
        .map(|link| {
            let id = format!("chat-message-{}-linking-{link}", message.id);
            view(chat, id, link.clone(), under, cx, theme, ladder)
        })
        .collect()
}

/// What a card says that the conversation knows of its link, all but how its thing stands.
#[derive(Clone, PartialEq)]
struct Card {
    id: String,
    link: String,
    message: Option<MessageCard>,
    title: Option<String>,
    under_its_title: String,
    unfolds: bool,
    unfolded: bool,
    is_known: bool,
    whole: bool,
    slim: bool,
    under: Under,
    names: Names,
    ladder: Ladder,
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
    let message = chat.message_card(&link);
    let unfolds = crate::links::unfolds(&chat.stored, &link);
    let card = Card {
        title: chat.card_title(&link).map(Cow::into_owned),
        under_its_title: chat.under_link_title(&link),
        unfolds,
        unfolded: unfolds && chat.card_open(&id, &link),
        is_known: !chat.reads_which_message(&link),
        whole: message.is_some() || chat.offer_stands(&link).whole,
        message,
        slim: chat.full_width,
        under,
        names: chat.names().clone(),
        ladder: *ladder,
        id,
        link,
    };
    let theme = *theme;
    let drawn = cx.memo(
        format!("{}-link", card.id),
        card.clone(),
        move |chat, _, cx| drawn(chat, &card, cx, &theme),
    );
    drawn.into_any_element()
}

fn standing(
    chat: &Conversation,
    card: &Card,
    line: working_view::Line,
    cx: &App,
    theme: &Theme,
) -> LinkStanding {
    let Card { id, link, .. } = card;
    let its_line = match card.slim {
        true => Ladder {
            secondary: card.ladder.secondary,
            avatar_inline: STANDS_BY,
            ..card.ladder
        },
        false => card.ladder,
    };
    let moved = chat.linked_move(link, &line, cx);
    LinkStanding {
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
    }
}

fn drawn(
    chat: &Conversation,
    card: &Card,
    cx: &mut Context<Conversation>,
    theme: &Theme,
) -> Stateful<Div> {
    let Card {
        id, link, message, ..
    } = card;
    let (toggled, its_link) = (id.clone(), link.clone());
    let toggle = toggles(
        move |chat, cx| chat.toggle_card(&toggled, &its_link, cx),
        cx,
    );
    let opens = link.clone();
    let open = cx.listener(move |chat: &mut Conversation, _: &ClickEvent, _, cx| {
        chat.open_in_pane(opens.clone(), cx)
    });
    let title = card.title.as_deref();
    let under = card.under_its_title.as_str();
    let (label, caption, standing) = match message {
        Some(message) => {
            let words = message.caption.as_deref().unwrap_or(under);
            (
                message.title.as_deref(),
                (!card.unfolded).then_some(words),
                None,
            )
        }
        None => match chat.linked_line(link) {
            Ok(line) => (
                title,
                Some(under),
                Some(standing(chat, card, line, cx, theme)),
            ),
            Err(WithoutLine::Reading) => (None, Some(under), None),
            Err(WithoutLine::Unavailable) => (title, Some(say!(status_unavailable)), None),
            Err(WithoutLine::Caption) => (title, Some(under), None),
        },
    };
    let linked = LinkCard {
        link,
        label,
        caption,
        standing,
        unfolded: card.unfolded,
        shows: match (card.unfolds, card.is_known, card.whole) {
            (false, _, _) => LinkShows::Drawn(None),
            (true, false, _) => LinkShows::ToBeKnown,
            (true, true, true) => LinkShows::Whole,
            (true, true, false) => LinkShows::Framed(a_third_of_the_pane),
        },
        arriving: card.under.arrives,
        slim: card.slim,
    };
    let widest = match card.unfolded {
        true => super::full::COLUMN,
        false => design::widths::DETAIL,
    };
    let has_its_menu =
        |shown| crate::pressed_on::opens_the_menu_of(shown, link, card.under.menu_of, cx);
    let ladder = &card.ladder;
    let drawn = design::link_card_hearing(id, linked, ladder, theme, toggle, open, has_its_menu)
        .w(widest)
        .max_w_full()
        .bg(theme.background);
    super::full::on_its_side(drawn, card.under.at_the_right)
}
