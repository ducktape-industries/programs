//! The desktop's call (`call.rs` is its model, `people.rs` what both trees
//! draw of the people): the grid the stage lays them in, your thumbnail,
//! the bar's Invite with Start a call or Copy link beside it, the knocks at
//! the door and the network's line over the stage, and the rings on the check.
//! `mod.rs` places them in the room and on the check.
use view::prelude::*;
use view::{Div, FontWeight, Stateful, relative};

use super::{CARET, MENU_POPUP, anchor, f, glass_line, keys_stay_in_room, open};
use crate::call::{COPY_LINK, Room, STAGE};
use crate::look::{self, white};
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

pub(super) fn network(view: &Huddle, line: String, cx: &mut Context<Huddle>) -> Stateful<Div> {
    let drawn = glass_line("huddle-network")
        .child(design::icon(look::line_glyph(view), design::rem(12.)))
        .child(div().min_w(px(0.)).child(line.clone()))
        .when(view.waits(), |row| {
            row.child(design::spinner_toned("waiting", line, white()))
        })
        .when(view.noting(), |row| {
            let close = look::close_note(design::rem(12.), cx);
            let close = close.size(design::POINTER.hit).m(px(-1.));
            row.child(look::once_read(view, close, cx))
        });
    keys_stay_in_room(drawn, cx)
}

/// Whom the call rings, while someone else is in it too.
pub(super) fn ringing(view: &Huddle) -> Option<Stateful<Div>> {
    let said = view.rings_said_beside_others()?;
    let glyph = design::icon(START, design::rem(12.));
    let line = glass_line("huddle-ringing").child(glyph);
    Some(line.child(div().min_w(px(0.)).child(said)))
}

/// Your thumbnail over what fills the stage: your tile a `share` of the
/// window wide, top right.
pub(super) fn thumbnail(view: &Huddle, you: Stateful<Div>, share: f32) -> Stateful<Div> {
    let aside = sharing::sets_you_aside(view);
    you.absolute()
        .top(design::space::SM)
        .right(design::space::SM)
        .w(relative(if aside { 0. } else { share }))
        .aspect_ratio(16. / 9.)
        .when(!aside, |you| {
            (you.occlude().border_1()).border_color(hsla(0., 0., 1., 0.25))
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
        .when(worded, |button| button.child(say!(invite)))
        .when(!worded, |button| button.aria_label(say!(invite)))
        .child(design::icon(CARET, design::rem(12.)).text_color(theme.muted));
    anchor(id, button, cx)
}

pub(super) fn link_control(view: &Huddle) -> (&'static str, &'static str, &'static str) {
    match view.call.is_some() | view.is_starting_a_call() {
        true => (COPY_LINK, LINK, say!(copy_link)),
        false => ("huddle-start", START, say!(start_call)),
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
    let press = cx.listener(
        |view: &mut Huddle, _: &ClickEvent, _, cx| match view.call.is_some() {
            true => view.copy_link(cx),
            false => view.start_alone(cx),
        },
    );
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
        .role(Role::Button)
        .map(|button| match view.is_starting_a_call() {
            true => button.opacity(0.5).aria_disabled(true),
            false => button
                .hover(move |style| style.bg(theme.surface))
                .focusable()
                .on_click(press),
        })
        .child(design::done_icon(
            icon,
            say!(link_copied),
            view.answers.of(id, cx),
            design::rem(14.),
            &theme,
        ))
        .when(worded, |button| {
            button.child(div().id("huddle-link-word").child(label))
        })
        .when(!worded, |button| button.aria_label(label))
}

pub(super) fn over_the_top<const N: usize>(said: [Option<Stateful<Div>>; N]) -> Option<Div> {
    let said: Vec<Stateful<Div>> = said.into_iter().flatten().collect();
    (!said.is_empty()).then(|| {
        div()
            .absolute()
            .top(design::space::SM)
            .left(design::space::SM)
            .right(design::space::SM)
            .flex()
            .flex_col()
            .items_center()
            .gap(design::space::XS)
            .children(said)
    })
}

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
        let card = div()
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
                view.once_named(div(), who)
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
                    say!(let_in),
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
                    say!(turn_away),
                    &design::POINTER,
                    theme,
                    turn_away,
                )
                .named(words::turn_away(&name))
                .kind(design::Kind::Outline),
            );
        keys_stay_in_room(card, cx)
    });
    Some(
        div()
            .id("huddle-knocks")
            .max_w_full()
            .flex()
            .flex_col()
            .gap(design::space::XS)
            .children(cards),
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
        let (answer, decline) = (listed.clone(), id.clone());
        let answer = cx.listener(move |view: &mut Huddle, _: &ClickEvent, window, cx| {
            view.answer(answer.clone(), Room::Floated, cx);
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
                            say!(answer),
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
                            say!(decline),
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
