//! A phone's messages where words take the whole width (`Given::full_width`): the reader's own words
//! in a soft box at the right with their time beside or under it, anyone else's from edge to edge
//! under a head: a face, their name and the time (`columns::Head`). What a name no longer says opens
//! from it.
use conversations_contract::frame::Slot;
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful};

use super::message::{beside_the_name, lock, profile, said, under};
use crate::message::ChatMessage;
use crate::ui::columns::{Head, Told};
pub(super) use crate::ui::full::{between, edge, far_edge, is_own, unconfirmed};
use crate::ui::message::taken;
use crate::ui::story::by_the_name;
use crate::ui::{accessory, answering};
use crate::ui::{floating, full};
use crate::worn::Beside;
use crate::{Conversation, Pane};

const TOP: Rems = space::XS;
const BETWEEN: Rems = space::XXS;

/// What a row keeps over it. Floating words have no head, and keep what `floating::over_the_oldest`
/// counts on.
pub(super) fn over(chat: &Conversation) -> Rems {
    match chat.floats {
        true => floating::BETWEEN,
        false => TOP,
    }
}

pub(super) fn edges<E: Styled>(row: E, chat: &Conversation, pane: Pane) -> E {
    full::inset(row, chat, pane).pt(over(chat))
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
    if chat.floats {
        let drawn = floating::Drawn {
            said,
            under,
            pressed_by: None,
        };
        return floating::message(chat, message, drawn, cx, (theme, ladder));
    }
    let column = div().flex_1().min_w(px(0.)).flex().flex_col().gap(BETWEEN);
    if !is_own {
        let byline = message.show_author.then(|| {
            let beside = beside_the_name(chat, message, pane, cx, theme, ladder);
            let head = Head::of(chat, pane, ladder);
            let level_with = match head.told {
                Told::BesideTheName => head.name.size,
                Told::UnderTheName => ladder.secondary.size,
            };
            let stands = by_the_name(chat, message, level_with, (theme, ladder));
            let of = (message, worn, chat.layout.narrow(), head);
            let byline = byline(of, pane, (stands, beside), cx, theme, ladder);
            let byline = (chat.accounts).once_named(byline, [message.author.as_str()]);
            let key = (message.id.as_str(), "head");
            taken(message.took.head, key, (Rems(0.), BETWEEN), byline)
        });
        let said = full::parts(said, full::between(chat, message));
        return column.children(byline).child(said).children(under);
    }
    let aside = aside(chat, message, pane, cx, theme, ladder);
    let unsent = full::unsent(chat, message, cx, theme, ladder);
    column
        .items_end()
        .child(full::own(chat, message, said, aside, (theme, ladder)))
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
) -> Option<Div> {
    let saved =
        (chat.is_saved(message.seq)).then(|| crate::saved::saved_mark(&message.id, theme, ladder));
    let aside = full::aside(theme, ladder);
    if !message.show_author {
        return saved.map(|saved| aside.child(saved));
    }
    let time = message.time.map(|time| {
        div()
            .id(format!("chat-message-{}-time", message.id))
            .whitespace_nowrap()
            .child(design::clock(time))
    });
    let look = (theme, ladder);
    let aside = aside
        .children(lock(chat, message, pane, cx, theme, ladder))
        .children(accessory::pressed(
            chat,
            message,
            Slot::Byline,
            pane,
            cx,
            look,
        ))
        .children(saved)
        .children(full::room_for_the_time_it_lands_with(chat, message, pane))
        .children(time);
    Some(aside)
}

pub(super) fn in_the_margin(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    if message.show_author {
        return None;
    }
    let look = (theme, ladder);
    let mark = crate::ui::message::in_gutter(chat, message, theme, ladder)
        .or_else(|| lock(chat, message, pane, cx, theme, ladder))
        .or_else(|| accessory::pressed(chat, message, Slot::Gutter, pane, cx, look))?;
    Some(full::margin(&message.id, mark, ladder))
}

fn byline(
    (message, worn, narrow, head): (&ChatMessage, &Beside, bool, Head),
    pane: Pane,
    (stands, beside): (Option<Stateful<Div>>, Vec<AnyElement>),
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let id = format!("chat-message-{}-face", message.id);
    let face = worn.clone().drawn(id, head.face, theme);
    let face = div()
        .id(format!("chat-message-{}-avatar", message.id))
        .flex_none()
        .child(design::network_badge(
            face,
            message.home(),
            head.face.side,
            theme,
        ));
    let name = div()
        .min_w(px(0.))
        .when(!narrow, |name| name.truncate())
        .text_type(head.name)
        .font_weight(FontWeight::MEDIUM)
        .child(message.author.clone());
    let second_line = ladder.secondary.line_h();
    let called = match head.told {
        Told::BesideTheName => name,
        Told::UnderTheName => (div().min_w(px(0.)).flex().flex_col())
            .child(name)
            .child(div().h(second_line)),
    };
    let who = div()
        .id(format!("chat-message-{}-author", message.id))
        .pt(space::BLOCK)
        .mt(-space::BLOCK)
        .flex()
        .items_center()
        .gap(space::SM)
        .child(face)
        .child(called);
    let who = profile(design::dense(who), message, pane, cx, theme, ladder);
    let time = message.time.map(|time| {
        div()
            .id(format!("chat-message-{}-time", message.id))
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .whitespace_nowrap()
            .child(design::clock(time))
    });
    let header = div()
        .id(format!("chat-message-{}-header", message.id))
        .flex();
    let wraps = narrow || stands.is_none();
    match head.told {
        Told::BesideTheName => {
            let who = (who.flex_shrink_1().min_w(px(0.)))
                .pb(space::XS)
                .mb(-space::XS);
            let (small, large) = (ladder.secondary.size, head.name.size);
            let time = time.map(|time| design::on_baseline(time, small, large));
            (header.when(wraps, Styled::flex_wrap).items_center())
                .gap(space::XS)
                .pb(space::HAIR)
                .child(who)
                .children(stands)
                .children(time)
                .children(beside)
        }
        Told::UnderTheName => {
            let under = div()
                .id(format!("chat-message-{}-under-the-name", message.id))
                .flex()
                .when(wraps, Styled::flex_wrap)
                .items_center()
                .gap(space::XS)
                .mt(-second_line)
                .ml(head.face.side + space::SM)
                .min_h(second_line)
                .children(stands)
                .children(time)
                .children(beside);
            (header.flex_col())
                .child(who.self_start().max_w_full())
                .child(under)
        }
    }
}

pub(super) fn typing(
    chat: &Conversation,
    draft: &crate::typing::Typist,
    pane: Pane,
    held: Option<Stateful<Div>>,
    (theme, ladder): (&Theme, &Ladder),
) -> AnyElement {
    let worn = Head::of(chat, pane, ladder);
    let height = worn.height(ladder);
    let face = super::message::still_face(chat, &draft.author, worn.face, theme);
    let face = div().h(height).flex().items_center().child(face);
    let head = answering::Head {
        face: face.into_any_element(),
        name: worn.name,
        least_height: height,
        told: worn.told,
    };
    let (near, far) = (edge(chat, pane), far_edge(chat));
    let frame = |row: Stateful<Div>| row.gap(space::SM).pl(near).pr(far);
    answering::row(chat, draft, (theme, ladder), frame, head, held)
}
