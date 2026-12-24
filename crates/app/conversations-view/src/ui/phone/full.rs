//! A phone's messages where words take the whole width (`Given::full_width`): the reader's own in a
//! soft box at the right with their time beside it, anyone else's from edge to edge under a small
//! face and a name. What a name no longer says opens from it, or from a long press.
use conversations_contract::frame::Slot;
use view::design::{Face, Ladder, space};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful};

use super::message::{beside_the_name, lock, profile, said, under};
use crate::message::ChatMessage;
use crate::ui::message::taken;
use crate::ui::{accessory, answering};
use crate::worn::Beside;
use crate::{Conversation, Pane};

const ASIDE: Rems = design::rem(40.);
const HEADED_TOP: Rems = space::XL;
const UNHEADED_TOP: Rems = space::SM;
const BETWEEN: Rems = space::XXS;
const HEAD_TAKES: Rems = Rems(HEADED_TOP.0 - UNHEADED_TOP.0);
const OWN_TAKES: Rems = Rems(HEAD_TAKES.0 - BETWEEN.0);
const FACE: Face = Face::of(design::height::AVATAR_SM as f32);

pub(super) fn beside_its_words() -> Rems {
    ASIDE + space::SM + space::LG * 2.
}

pub(super) fn is_own(chat: &Conversation, message: &ChatMessage) -> bool {
    let is_mine = chat.me().is_some_and(|me| me == message.from);
    let is_said = message.system.is_none() && !message.joined;
    chat.full_width && is_mine && is_said
}

pub(super) fn edge(chat: &Conversation, pane: Pane) -> Rems {
    match chat.on_thread_shade(pane) {
        true => space::LG,
        false => space::BLOCK,
    }
}

pub(super) fn edges<E: Styled>(
    row: E,
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
) -> E {
    row.pl(edge(chat, pane))
        .pr(space::BLOCK)
        .pt(match message.stands_headed() {
            true => HEADED_TOP,
            false => UNHEADED_TOP,
        })
}

pub(super) fn content(
    chat: &Conversation,
    (message, worn): (&ChatMessage, &Beside),
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let is_own = is_own(chat, message);
    let its_theme = match is_own {
        true => theme.on_ground(),
        false => *theme,
    };
    let said = said(chat, message, pane, cx, &its_theme, ladder);
    let said = div()
        .min_w(px(0.))
        .flex()
        .flex_col()
        .gap(space::XXS)
        .children(said);
    let under = under(chat, message, pane, cx, theme, ladder);
    let column = div().flex_1().min_w(px(0.)).flex().flex_col().gap(BETWEEN);
    let took = message.took.head;
    let key = (message.id.as_str(), "head");
    if !is_own {
        let byline = message.show_author.then(|| {
            let beside = beside_the_name(chat, message, pane, cx, theme, ladder);
            let byline = byline((message, worn), pane, beside, cx, theme, ladder);
            taken(took, key, (HEAD_TAKES, BETWEEN), byline)
        });
        return column.children(byline).child(said).children(under);
    }
    let (aside, unsent) = aside(chat, message, pane, cx, theme, ladder);
    let words = said
        .id(format!("chat-message-{}-own", message.id))
        .px(space::LG)
        .py(space::SM)
        .bg(theme.surface_raised);
    let line = div()
        .max_w_full()
        .flex()
        .items_end()
        .gap(space::SM)
        .child(aside)
        .child(words);
    column
        .items_end()
        .children(took.then(|| taken(took, key, (OWN_TAKES, BETWEEN), div())))
        .child(line)
        .children(unsent)
        .children(under)
}

fn aside(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> (Div, Option<AnyElement>) {
    let sending = crate::ui::message::in_flight(chat, message, theme);
    let unsent = match sending {
        Some(_) => None,
        None => crate::ui::message::delivery(chat, message, cx, theme, ladder),
    };
    let slot = match message.show_author {
        true => Slot::Byline,
        false => Slot::Gutter,
    };
    let time = message.time.filter(|_| message.show_author).map(|time| {
        div()
            .id(format!("chat-message-{}-time", message.id))
            .whitespace_nowrap()
            .child(design::clock(time))
    });
    let saved =
        (chat.is_saved(message.seq)).then(|| crate::saved::saved_mark(&message.id, theme, ladder));
    let aside = div()
        .min_w(ASIDE)
        .flex_none()
        .pb(space::XXS)
        .flex()
        .items_center()
        .justify_end()
        .gap(space::XS)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .children(sending)
        .children(lock(chat, message, pane, cx, theme, ladder))
        .children(accessory::pressed(
            chat,
            message,
            slot,
            pane,
            cx,
            (theme, ladder),
        ))
        .children(saved)
        .children(time);
    (aside, unsent)
}

pub(super) fn in_the_margin(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let stands_elsewhere = message.show_author || is_own(chat, message);
    if stands_elsewhere {
        return None;
    }
    let look = (theme, ladder);
    let mark = crate::ui::message::in_flight(chat, message, theme)
        .map(IntoElement::into_any_element)
        .or_else(|| lock(chat, message, pane, cx, theme, ladder))
        .or_else(|| accessory::pressed(chat, message, Slot::Gutter, pane, cx, look))?;
    let margin = div()
        .id(format!("chat-message-{}-margin", message.id))
        .absolute()
        .top(space::XXS)
        .right(space::HAIR)
        .child(crate::ui::message::beside_the_first_line(mark, ladder));
    Some(margin)
}

fn byline(
    (message, worn): (&ChatMessage, &Beside),
    pane: Pane,
    beside: Vec<AnyElement>,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let id = format!("chat-message-{}-face", message.id);
    let face = worn.clone().drawn(id, FACE, theme);
    let face = div()
        .id(format!("chat-message-{}-avatar", message.id))
        .flex_none()
        .child(design::network_badge(
            face,
            message.home(),
            FACE.side,
            theme,
        ));
    let name = div()
        .min_w(px(0.))
        .truncate()
        .text_type(ladder.small)
        .font_weight(FontWeight::MEDIUM)
        .child(message.author.clone());
    let who = div()
        .id(format!("chat-message-{}-author", message.id))
        .flex_shrink_1()
        .min_w(px(0.))
        .pt(space::BLOCK)
        .mt(-space::BLOCK)
        .pb(space::XS)
        .mb(-space::XS)
        .flex()
        .items_center()
        .gap(space::SM)
        .child(face)
        .child(name);
    let who = profile(design::dense(who), message, pane, cx, theme, ladder);
    let time = message.time.map(|time| {
        div()
            .id(format!("chat-message-{}-time", message.id))
            .text_type(ladder.caption)
            .map(|said| design::on_baseline(said, ladder.caption.size, ladder.small.size))
            .text_color(theme.muted)
            .whitespace_nowrap()
            .child(design::clock(time))
    });
    div()
        .id(format!("chat-message-{}-header", message.id))
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::XS)
        .child(who)
        .children(time)
        .children(beside)
}

pub(super) fn typing(
    chat: &Conversation,
    draft: &crate::typing::Typist,
    pane: Pane,
    held: Option<Stateful<Div>>,
    (theme, ladder): (&Theme, &Ladder),
) -> AnyElement {
    let wearer = chat.faces().by(&draft.author);
    let network = chat.names().network(&draft.author);
    let face = design::face(wearer, FACE, theme);
    let face = design::network_badge(face, network, FACE.side, theme).into_any_element();
    let edge = edge(chat, pane);
    let frame = |row: Stateful<Div>| row.gap(space::SM).pl(edge).pr(space::BLOCK);
    answering::row(chat, draft, (theme, ladder), frame, face, held)
}
