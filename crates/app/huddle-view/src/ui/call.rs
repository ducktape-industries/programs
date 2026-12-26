//! The desktop's call (`call.rs` is its model, `people.rs` what both trees
//! draw of the people): the grid the stage lays them in, the network row,
//! your thumbnail, the bar's Invite with Start a call or Copy link beside
//! it, the knocks at the door over the stage, and the rings on the check.
//! `mod.rs` places them in the room and on the check.
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::{CARET, MENU_POPUP, anchor, f, open};
use crate::call::{COPY_LINK, STAGE};
use crate::look::{self, glass, white};
use crate::sharing;
use crate::words;
use crate::{Huddle, Which};

const INVITE: &str = "user-plus";
const START: &str = "phone";
const LINK: &str = "link";

/// The grid `n` tiles take on a stage `w` by `h`: columns and rows.
pub(super) fn grid(n: usize, w: f32, h: f32) -> (usize, usize) {
    match n {
        0 | 1 => (1, 1),
        2 if w >= h * 1.2 => (2, 1),
        2 => (1, 2),
        3 | 4 => (2, 2),
        _ => (3, 2),
    }
}

/// How many other people a stage of the room shows beside you.
pub(super) fn shown(others: usize) -> usize {
    others.min(STAGE - 1)
}

/// The network row under the stage: one line, no numbers.
pub(super) fn network_row(
    view: &Huddle,
    line: String,
    cx: &mut Context<Huddle>,
    theme: &Theme,
) -> Stateful<Div> {
    let row = div()
        .id("huddle-network")
        .min_h(px(22.))
        .flex_none()
        .px(design::space::LG)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .bg(theme.background)
        .text_size(design::text::CAPTION)
        .text_color(theme.warning);
    network_line(row, view, line, theme.warning, cx)
}

/// The same line on the glass over the compact room's strip.
pub(super) fn network_glass(
    view: &Huddle,
    line: String,
    cx: &mut Context<Huddle>,
) -> Stateful<Div> {
    let row = div()
        .id("huddle-network")
        .absolute()
        .left(design::space::SM)
        .right(design::space::SM)
        .bottom(design::space::SM + design::size::CONTROL + design::space::XS)
        .min_h(px(22.))
        .occlude()
        .px(design::space::XS)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .bg(glass())
        .text_color(white())
        .text_size(design::text::CAPTION);
    network_line(row, view, line, white(), cx)
}

fn network_line(
    row: Stateful<Div>,
    view: &Huddle,
    line: String,
    tone: Hsla,
    cx: &mut Context<Huddle>,
) -> Stateful<Div> {
    row.child(design::icon(look::line_glyph(view), design::rem(12.)))
        .child(div().min_w(px(0.)).child(line.clone()))
        .when(view.waits(), |row| {
            row.child(design::spinner_toned("waiting", line, tone))
        })
        .when(view.noting(), |row| {
            let close = look::close_note(design::rem(12.), cx);
            row.child(close.size(design::POINTER.hit).m(px(-1.)))
        })
}

/// Your thumbnail over what fills the stage: your tile a `share` of the
/// window wide, top right.
pub(super) fn thumbnail(view: &Huddle, you: Stateful<Div>, share: f32) -> impl IntoElement {
    let aside = sharing::sets_you_aside(view);
    let you = you
        .absolute()
        .top(design::space::SM)
        .right(design::space::SM)
        .when(!aside, |you| {
            (you.occlude().border_1()).border_color(hsla(0., 0., 1., 0.25))
        });
    let share = if aside { 0. } else { share };
    fitted(you, move |size, style| {
        let width = size.width * share;
        style.w(width).h(width * (9. / 16.))
    })
}

/// Invite in the room's bar: the people to ring, in a menu over it.
pub(super) fn invite(
    view: &Huddle,
    worded: bool,
    cx: &mut Context<Huddle>,
    theme: &Theme,
) -> view::Sensor {
    let theme = *theme;
    let id = "huddle-invite";
    let expanded = view.menu.is_some_and(|menu| menu.which == Which::Invite);
    let button = div()
        .id(id)
        .flex_none()
        .h(px(32.))
        .px(design::space::MD)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .border_1()
        .border_color(theme.border_strong)
        .text_color(theme.foreground)
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface))
        .role(Role::Button)
        .aria_has_popup(MENU_POPUP)
        .aria_expanded(expanded)
        .focusable()
        .on_click(
            cx.listener(move |view: &mut Huddle, _: &ClickEvent, window, cx| {
                open(view, Which::Invite, id, window, cx)
            }),
        )
        .child(design::icon(INVITE, design::rem(14.)))
        .when(worded, |button| button.child(words::INVITE))
        .when(!worded, |button| button.aria_label(words::INVITE))
        .child(design::icon(CARET, design::rem(12.)).text_color(theme.muted));
    anchor(id, button, cx)
}

pub(super) fn link_control(view: &Huddle) -> (&'static str, &'static str, &'static str) {
    match view.call.is_some() {
        true => (COPY_LINK, LINK, words::COPY_LINK),
        false => ("huddle-start", START, words::START_CALL),
    }
}

/// Beside Invite: with no call, Start a call (one with no one rung, whose
/// link brings people to its door); in a call, Copy link, with a check over
/// its glyph for a moment once the link is copied.
pub(super) fn link_or_start(
    view: &Huddle,
    worded: bool,
    cx: &mut Context<Huddle>,
    theme: &Theme,
) -> Stateful<Div> {
    let theme = *theme;
    let (id, icon, label) = link_control(view);
    div()
        .id(id)
        .flex_none()
        .h(px(32.))
        .px(design::space::MD)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .border_1()
        .border_color(theme.border_strong)
        .text_color(theme.foreground)
        .cursor_pointer()
        .hover(move |style| style.bg(theme.surface))
        .role(Role::Button)
        .focusable()
        .on_click(cx.listener(
            |view: &mut Huddle, _: &ClickEvent, _, cx| match view.call.is_some() {
                true => view.copy_link(cx),
                false => view.start_alone(cx),
            },
        ))
        .child(design::done_icon(
            icon,
            words::LINK_COPIED,
            view.answers.of(id, cx),
            design::rem(14.),
            &theme,
        ))
        .when(worded, |button| {
            button.child(div().id("huddle-link-word").child(label))
        })
        .when(!worded, |button| button.aria_label(label))
}

/// The knocks at the door, over the stage's top: each one's face and
/// name, Let in and Turn away.
pub(super) fn knocks(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let knocks = view.call.as_ref()?.knocks();
    if knocks.is_empty() {
        return None;
    }
    let cards = knocks.iter().map(|who| {
        let who = *who;
        let name = view.name(who);
        let admit =
            cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| view.admit(who, cx));
        let turn_away =
            cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| view.turn_away(who, cx));
        div()
            .id(SharedString::from(format!("huddle-knock-{who}")))
            .occlude()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .p(design::space::SM)
            .border_1()
            .border_color(theme.border_strong)
            .bg(theme.background)
            .shadow_md()
            .role(Role::Group)
            .aria_label(words::asking_to_join(&name))
            .child(design::face(view.accounts.faces().of(who), px(28.), theme))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_size(design::text::SECONDARY)
                    .font_weight(FontWeight::MEDIUM)
                    .truncate()
                    .child(words::asking_to_join(&name)),
            )
            .child(
                design::button(
                    format!("huddle-admit-{who}"),
                    words::LET_IN,
                    &design::POINTER,
                    theme,
                    admit,
                )
                .named(words::let_in(&name))
                .kind(design::Kind::Primary),
            )
            .child(
                design::button(
                    format!("huddle-turn-away-{who}"),
                    words::TURN_AWAY,
                    &design::POINTER,
                    theme,
                    turn_away,
                )
                .named(words::turn_away(&name))
                .kind(design::Kind::Outline),
            )
    });
    // one column, centred, as wide as its widest card: every card across
    // it, so the names and the answers line up
    Some(
        div()
            .id("huddle-knocks")
            .absolute()
            .top(design::space::SM)
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(
                div()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(design::space::XS)
                    .children(cards),
            ),
    )
}

/// The rings over the check's settings, newest first, each with Answer
/// and Decline; and why the last call did not go on.
pub(super) fn rings(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> Option<Div> {
    let rings = view.rings();
    if rings.is_empty() && view.call_note.is_none() {
        return None;
    }
    let cards = rings.into_iter().map(|listed| {
        let id = listed.id.clone();
        let caller = view.name(listed.call.caller);
        let with = words::huddle_with(listed.call.people().count());
        let (answer, decline) = (id.clone(), id.clone());
        let answer = cx.listener(move |view: &mut Huddle, _: &ClickEvent, window, cx| {
            view.answer(answer.clone(), false, cx);
            window.focus(super::ROOM);
        });
        let decline = cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| {
            view.decline(decline.clone(), cx)
        });
        div()
            .id(SharedString::from(format!("huddle-ring-{id}")))
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .p(design::space::MD)
            .border_1()
            .border_color(theme.border_strong)
            .bg(theme.surface)
            .role(Role::Group)
            .aria_label(words::calling(&caller))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(design::space::SM)
                    .child(design::face(
                        view.accounts.faces().of(listed.call.caller),
                        px(28.),
                        theme,
                    ))
                    .child(
                        div()
                            .min_w(px(0.))
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(design::text::BODY)
                                    .font_weight(FontWeight::MEDIUM)
                                    .truncate()
                                    .child(words::calling(&caller)),
                            )
                            .when(!with.is_empty(), |text| {
                                text.child(
                                    div()
                                        .text_size(design::text::CAPTION)
                                        .text_color(theme.muted)
                                        .child(with),
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(design::space::SM)
                    .child(
                        design::button(
                            format!("huddle-answer-{id}"),
                            words::ANSWER,
                            &design::POINTER,
                            theme,
                            answer,
                        )
                        .named(words::answer(&caller))
                        .kind(design::Kind::Primary),
                    )
                    .child(
                        design::button(
                            format!("huddle-decline-{id}"),
                            words::DECLINE,
                            &design::POINTER,
                            theme,
                            decline,
                        )
                        .named(words::decline(&caller))
                        .kind(design::Kind::Outline),
                    ),
            )
    });
    let note = view.note().map(|note| {
        div()
            .id("huddle-call-note")
            .text_size(design::text::CAPTION)
            .text_color(theme.muted)
            .child(note)
    });
    Some(
        div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .children(note)
            .children(cards),
    )
}

/// One of `count` cells across `span`, the grid's gap between them.
pub(super) fn cell(span: f32, count: usize) -> f32 {
    let gap = f(design::space::SM);
    (span - gap * (count as f32 - 1.)) / count as f32
}
