//! A phone's messages where words take the whole width (`Given::full_width`): the reader's own words
//! in a soft box at the right with their time beside it, anyone else's from edge to edge under a face
//! and a name. What a name no longer says opens from it.
use conversations_contract::frame::Slot;
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful};

use super::message::{beside_the_name, lock, profile, said, under};
use crate::message::ChatMessage;
use crate::ui::full::{self, FACE};
pub(super) use crate::ui::full::{between, edge, far_edge, is_own, parts, unconfirmed};
use crate::ui::message::taken;
use crate::ui::{accessory, answering};
use crate::worn::Beside;
use crate::{Conversation, Pane};

const HEADED_TOP: Rems = full::TURN;
const UNHEADED_TOP: Rems = space::SM;
const BETWEEN: Rems = space::XXS;
const HEAD_TAKES: Rems = Rems(HEADED_TOP.0 - UNHEADED_TOP.0);
const OWN_TAKES: Rems = Rems(HEAD_TAKES.0 - BETWEEN.0);

pub(super) fn top(message: &ChatMessage) -> Rems {
    match message.stands_headed() {
        true => HEADED_TOP,
        false => UNHEADED_TOP,
    }
}

pub(super) fn edges<E: Styled>(
    row: E,
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
) -> E {
    row.pl(edge(chat, pane)).pr(far_edge(chat)).pt(top(message))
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
    let said = said(chat, message, pane, cx, theme, ladder);
    let under = under(chat, message, pane, cx, theme, ladder);
    let column = div().flex_1().min_w(px(0.)).flex().flex_col().gap(BETWEEN);
    let took = message.took.head;
    let key = (message.id.as_str(), "head");
    if !is_own {
        let byline = message.show_author.then(|| {
            let beside = beside_the_name(chat, message, pane, cx, theme, ladder);
            let of = (message, worn, chat.layout.narrow());
            let byline = byline(of, pane, beside, cx, theme, ladder);
            let byline = (chat.accounts).once_named(byline, [message.author.as_str()]);
            taken(took, key, (HEAD_TAKES, BETWEEN), byline)
        });
        let said = full::parts(said, full::between(chat, message));
        return column.children(byline).child(said).children(under);
    }
    let aside = aside(chat, message, pane, cx, theme, ladder);
    let unsent = full::unsent(chat, message, cx, theme, ladder);
    column
        .items_end()
        .children(took.then(|| taken(took, key, (OWN_TAKES, BETWEEN), div())))
        .child(full::own(chat, &message.id, said, aside, theme))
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
) -> Div {
    let sending = crate::ui::message::in_flight(chat, message, theme);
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
    full::aside(theme, ladder)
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
        .children(time)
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
    Some(full::margin(&message.id, mark, ladder))
}

fn byline(
    (message, worn, narrow): (&ChatMessage, &Beside, bool),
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
        .when(!narrow, |name| name.truncate())
        .text_type(ladder.body)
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
            .map(|said| design::on_baseline(said, ladder.caption.size, ladder.body.size))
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
    let face = full::still_face(chat, &draft.author, theme);
    let (near, far) = (edge(chat, pane), far_edge(chat));
    let frame = |row: Stateful<Div>| row.gap(space::SM).pl(near).pr(far);
    answering::row(chat, draft, (theme, ladder), frame, face, held)
}
