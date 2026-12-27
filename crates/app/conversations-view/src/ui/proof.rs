//! The lock by a sealed message, open while it is on its way and closed once the network holds it,
//! and the card it opens: the message's words over the bytes, hash, block and keys the network has.
use sha2::{Digest, Sha256};
use view::design::{Ladder, ValueToCopy};
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::message::ChatMessage;
use crate::proof::Held;
use crate::ui::message::pending_delivery;
use crate::{Conversation, Menu, Mode, words};

const WIDTH: Rems = design::rem(396.);
const BYTES_SHOWN: usize = 64;
const WORDS_SHOWN: usize = 3;
pub(crate) const BLOCK: &str = "chat-proof-block";

pub(crate) struct Lock {
    pub(crate) said: Words,
    is_closed: bool,
    pub(crate) opens: bool,
}

pub(crate) fn lock(chat: &Conversation, message: &ChatMessage) -> Option<Lock> {
    let sent = Lock {
        said: words::SENT_ENCRYPTED,
        is_closed: true,
        opens: message.just_sealed,
    };
    if message.just_sealed {
        return Some(sent);
    }
    let post = pending_delivery(chat, message).filter(|_| message.sealed)?;
    if post.counts_as_sent() {
        return Some(sent);
    }
    crate::ui::message::on_its_way(&post).map(|said| Lock {
        said,
        is_closed: false,
        opens: false,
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
    let side = ladder.caption.size;
    let glyph = design::closing_lock(lock.is_closed, side, theme);
    let (seen, said) = match lock.is_closed {
        true => (1., Some(lock.said)),
        false => (0., None),
    };
    let says = message.show_author.then(|| {
        div()
            .id("says")
            .text_type(ladder.caption)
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
        design::sheet("chat-proof-sheet", words::ENCRYPTED, ladder, theme)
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
    let title = div()
        .id("chat-proof-title")
        .flex()
        .items_center()
        .gap(design::space::SM)
        .role(Role::Heading)
        .aria_level(2)
        .text_type(ladder.title)
        .child(design::icon("lock", ladder.icon))
        .child(words::ENCRYPTED);
    let wrote = chat.holds_words(message.seq).then(|| {
        let whose = match chat.wrote(menu.pane, message.seq) {
            true => words::YOU_WROTE.to_owned(),
            false => words::wrote(&message.author),
        };
        let said = div()
            .id("chat-proof-words")
            .text_type(ladder.body)
            .line_clamp(WORDS_SHOWN)
            .child(message.body.clone());
        section().child(about(whose, theme, ladder)).child(said)
    });
    let held: Vec<AnyElement> = match &chat.proof.held {
        Loadable::Ready(held) | Loadable::Reloading(held, _) => {
            let bytes = bytes(chat, held, message.height, cx, theme, ladder);
            let keys = keys(chat, held, cx, theme, ladder);
            vec![bytes.into_any_element(), keys.into_any_element()]
        }
        Loadable::Failed(refusal) => {
            let why = design::sentence(refusal);
            vec![remark(why, theme, ladder).into_any_element()]
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let reading = design::dots("chat-proof-reading", words::LOADING_ENCRYPTED, theme);
            let section = section().child(about(words::ENCRYPTED_MESSAGE, theme, ladder));
            vec![section.child(reading).into_any_element()]
        }
    };
    Some(
        div()
            .flex()
            .flex_col()
            .gap(design::space::LG)
            .text_color(theme.foreground)
            .child(title)
            .children(wrote)
            .children(held),
    )
}

fn section() -> Div {
    div().flex().flex_col().gap(design::space::XS)
}

fn about(said: impl Into<SharedString>, theme: &Theme, ladder: &Ladder) -> Div {
    div()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(said.into())
}

fn remark(said: impl Into<SharedString>, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let said: SharedString = said.into();
    about(said.clone(), theme, ladder)
        .id("chat-proof-remark")
        .role(Role::Status)
        .aria_live(view::accesskit::Live::Polite)
        .aria_label(said.clone())
        .aria_value(said)
}

fn bytes(
    chat: &Conversation,
    held: &Held,
    height: u64,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let Some(bytes) = &held.bytes else {
        return section().child(remark(words::ENCRYPTED_NOT_FOUND, theme, ladder));
    };
    let size = says!(
        design::plural(bytes.len() as u64, "byte", "bytes"),
        format!("{}바이트", design::grouped(bytes.len() as u64))
    );
    let head = div()
        .flex()
        .justify_between()
        .child(about(words::ENCRYPTED_MESSAGE, theme, ladder))
        .child(about(size, theme, ladder));
    let shown = &bytes[..bytes.len().min(BYTES_SHOWN)];
    let rest = (bytes.len() > shown.len()).then_some(" …");
    let written = format!("{}{}", grouped(shown, 1), rest.unwrap_or_default());
    let plate = div()
        .id("chat-proof-bytes")
        .p(design::space::SM)
        .bg(theme.surface_raised)
        .child(data(written, ladder));
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        chat.close_menu();
        cx.host().open_link(&crate::links::block_link(height));
        cx.notify();
    });
    let block = div()
        .id(BLOCK)
        .resource(crate::links::block_link(height))
        .role(Role::Link)
        .aria_label(says!(
            format!("Open block {} in Explorer", design::grouped(height)),
            format!("Explorer에서 블록 {} 열기", design::grouped(height))
        ))
        .focusable()
        .text_type(ladder.caption)
        .text_decoration_1()
        .on_click(open)
        .child(design::grouped(height));
    let hash = Sha256::digest(bytes);
    let hash = value("chat-proof-hash", "SHA-256", &hash, ladder, theme).shown(grouped(&hash, 4));
    section()
        .child(head)
        .child(plate)
        .child(fact(
            "SHA-256",
            hash.copies(&chat.answers, |chat| &mut chat.answers, cx)
                .text_type(ladder.caption),
            theme,
            ladder,
        ))
        .child(fact(says!("Block", "블록"), block, theme, ladder))
}

fn keys(
    chat: &Conversation,
    held: &Held,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let names = chat.names();
    let mut keys = held.keys.clone();
    keys.sort();
    let named = keys.iter().enumerate().map(|(at, (account, key))| {
        let is_first = at == 0 || keys[at - 1].0 != *account;
        let whose = names.author(&chat_contract::Principal::Account(*account));
        let (head, tail) = (grouped(&key[..6], 2), grouped(&key[30..], 2));
        let id = format!("chat-proof-key-{at}");
        let key = value(id, words::public_key_of(&whose), key, ladder, theme)
            .shown(format!("{head} … {tail}"))
            .heard(grouped(key, 2))
            .copies(&chat.answers, |chat| &mut chat.answers, cx)
            .text_type(ladder.caption)
            .flex_none();
        let name = is_first.then_some(whose);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(design::space::MD)
            .child(
                div()
                    .min_w(px(0.))
                    .truncate()
                    .text_type(ladder.body)
                    .children(name),
            )
            .child(key)
    });
    section()
        .pt(design::space::LG)
        .border_t_1()
        .border_color(theme.border)
        .child(about(words::PUBLIC_KEYS, theme, ladder))
        .children(named.collect::<Vec<_>>())
}

fn fact(name: &'static str, value: impl IntoElement, theme: &Theme, ladder: &Ladder) -> Div {
    let name = about(name, theme, ladder)
        .w(design::widths::NUMBER)
        .flex_none();
    let value = div().flex_1().min_w(px(0.)).child(value);
    div().flex().gap(design::space::MD).child(name).child(value)
}

/// Bytes a person compares elsewhere: read in groups, copied as the hex every tool takes.
fn value<'a>(
    id: impl Into<SharedString>,
    what: impl Into<SharedString>,
    bytes: &[u8],
    ladder: &'a Ladder,
    theme: &'a Theme,
) -> ValueToCopy<'a> {
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    design::value_to_copy(id, what, hex, ladder, theme).mono()
}

fn data(said: String, ladder: &Ladder) -> Div {
    let said = design::mono(said).whitespace_normal();
    said.text_type(ladder.caption)
}

fn grouped(bytes: &[u8], each: usize) -> String {
    let hex = |group: &[u8]| group.iter().map(|byte| format!("{byte:02x}")).collect();
    bytes
        .chunks(each)
        .map(hex)
        .collect::<Vec<String>>()
        .join(" ")
}
