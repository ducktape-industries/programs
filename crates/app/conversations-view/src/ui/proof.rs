//! The lock by every sealed message, open while it is on its way and closed once the network holds it,
//! with words of its own by the reader's newest, and the card it opens: the message's words over the
//! bytes, hash and keys the network has.
use conversations_contract::frame::Slot;
use proof_view::{Card, ENCRYPTED};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::message::ChatMessage;
use crate::ui::message::pending_delivery;
use crate::{Conversation, Menu, Mode, words};

const WIDTH: Rems = design::rem(396.);

const RESTS: f32 = 0.5;

pub(crate) struct Lock {
    pub(crate) said: Words,
    is_closed: bool,
    is_news: bool,
    pub(crate) opens: bool,
}

/// The lock drawn by a message: beside its time, or in the margin of one that goes on under the name
/// above, which has room for one mark and gives it to an embedder's own.
pub(crate) fn lock(chat: &Conversation, message: &ChatMessage) -> Option<Lock> {
    let has_room = message.show_author || chat.accessory_in(&message.id, Slot::Gutter).is_none();
    has_room.then(|| told(chat, message)).flatten()
}

pub(crate) fn told(chat: &Conversation, message: &ChatMessage) -> Option<Lock> {
    if !message.sealed || message.deleted {
        return None;
    }
    let sent = Lock {
        said: words::SENT_ENCRYPTED,
        is_closed: true,
        is_news: true,
        opens: message.just_sealed,
    };
    if message.just_sealed {
        return Some(sent);
    }
    if !message.pending {
        return Some(Lock {
            said: ENCRYPTED,
            is_news: false,
            opens: true,
            ..sent
        });
    }
    let post = pending_delivery(chat, message)?;
    if post.counts_as_sent() {
        return Some(sent);
    }
    if chat.waits_for_the_network(&post) {
        return None;
    }
    crate::ui::message::on_its_way(&post).map(|said| Lock {
        said,
        is_closed: false,
        ..sent
    })
}

pub(crate) fn key(message: &ChatMessage) -> String {
    format!("chat-message-{}-lock", message.id)
}

pub(crate) fn mark(
    lock: &Lock,
    message: &ChatMessage,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let side = ladder.secondary.size;
    let tone = match lock.is_news {
        true => 1.,
        false => RESTS,
    };
    let glyph = div()
        .id("tone")
        .opacity(tone)
        .motion(design::eases(design::LATCH))
        .child(design::closing_lock(lock.is_closed, side, theme));
    let (seen, said) = match lock.is_closed {
        true => (1., Some(lock.said)),
        false => (0., None),
    };
    let says = (message.show_author & lock.is_news).then(|| {
        div()
            .id("says")
            .text_type(ladder.secondary)
            .whitespace_nowrap()
            .text_color(theme.muted)
            .opacity(seen)
            .motion(design::eases(design::LATCH))
            .children(said)
    });
    let mark = div()
        .id(key(message))
        .flex()
        .items_center()
        .gap(design::space::XS)
        .child(glyph)
        .children(says);
    let mark = crate::ui::accessory::hinted(mark, lock.said.to_owned(), theme);
    mark.when(!lock.opens, |mark| mark.role(Role::Image))
}

pub(crate) fn card(
    chat: &Conversation,
    menu: &Menu,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let facts = facts(chat, menu, cx, theme, ladder);
    div()
        .w(WIDTH)
        .p(design::space::BLOCK)
        .children(facts)
        .into_any_element()
}

pub(crate) fn sheet(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let menu = (chat.menu.as_ref()).filter(|menu| menu.mode == Mode::Proof)?;
    let facts = facts(chat, menu, cx, theme, ladder)?;
    let close = cx.listener(|chat, _: &(), _window, cx| {
        chat.close_menu();
        cx.notify();
    });
    let body = div()
        .px(design::space::BLOCK)
        .pb(design::space::BLOCK)
        .child(facts);
    Some(
        design::sheet("chat-proof-sheet", ENCRYPTED, ladder, theme)
            .on_dismiss(close)
            .child(body)
            .into_any_element(),
    )
}

fn facts(
    chat: &Conversation,
    menu: &Menu,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    let messages = chat.messages(menu.pane);
    let message = messages.iter().find(|message| message.seq == menu.seq)?;
    let card = Card {
        id: "chat-proof",
        ladder,
        theme,
        given: &chat.answers,
        answers: |chat: &mut Conversation| &mut chat.answers,
    };
    let wrote = chat.holds_words(message.seq).then(|| {
        let whose = match chat.wrote(menu.pane, message.seq) {
            true => words::YOU_WROTE.to_owned(),
            false => words::wrote(&message.author),
        };
        card.words(whose, message.body.clone())
    });
    let held: Vec<AnyElement> = match &chat.proof.held {
        Loadable::Ready(held) | Loadable::Reloading(held, _) => {
            let bytes = match &held.bytes {
                Some(bytes) => card.sealed(words::ENCRYPTED_MESSAGE, bytes, cx),
                None => proof_view::section().child(card.remark(words::ENCRYPTED_NOT_FOUND)),
            };
            let names = chat.names();
            let whose =
                |account| names.author(&conversations_contract::Principal::Account(account));
            let keys = card.keys(words::PUBLIC_KEYS, &held.keys, whose, cx);
            vec![bytes.into_any_element(), keys.into_any_element()]
        }
        Loadable::Failed(refusal) => {
            vec![card.remark(design::sentence(refusal)).into_any_element()]
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let reading = card.reading(words::ENCRYPTED_MESSAGE, words::LOADING_ENCRYPTED);
            vec![reading.into_any_element()]
        }
    };
    let column = proof_view::column(theme).child(card.title());
    Some(column.children(wrote).children(held))
}
