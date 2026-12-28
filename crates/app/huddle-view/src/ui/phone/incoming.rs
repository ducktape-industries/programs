//! A call ringing you (no board: a new screen in the Expo kit's look, as
//! the call's SPEC §8 names it): the caller's face and name in the middle,
//! and under them, in the thumb's reach, Decline and Answer, each a square.
//! It stands in for the check while the program lists a ring.
//!
//! Reads the ring and the caller's name. Writes the answer (into the room,
//! at once) or the decline.
use huddle_contract::Listed;
use view::design::Ladder;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::parts;
use crate::Huddle;
use crate::call::Room;
use crate::look::{LEAVE, white};
use crate::words;

/// The caller's face.
const FACE: Pixels = px(72.);

/// Decline and Answer: squares in the thumb's reach, as the room's bar's.
const BUTTON: Pixels = px(56.);

/// Answer's glyph, by the Lucide name `design::icon` draws.
const ANSWER: &str = "phone";

pub(super) fn screen(
    view: &Huddle,
    ring: &Listed,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let caller = view.name(ring.call.caller);
    let with = words::huddle_with(ring.call.people().count());
    let nav = super::super::entry::nav(cx);
    design::page("huddle-incoming", words::HUDDLE, nav, ladder, theme)
        .child(parts::centred(
            "huddle-incoming-caller",
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(design::space::LG)
                .px(design::space::BLOCK)
                .child(design::face(
                    view.accounts.faces().of(ring.call.caller),
                    FACE,
                    theme,
                ))
                .child(
                    div()
                        .text_type(ladder.title)
                        .font_weight(FontWeight::MEDIUM)
                        .text_center()
                        .child(words::calling(&caller)),
                )
                .when(!with.is_empty(), |caller| {
                    caller.child(
                        div()
                            .text_type(ladder.secondary)
                            .text_color(theme.muted)
                            .child(with),
                    )
                }),
        ))
        .child(
            div()
                .flex_none()
                .flex()
                .flex_wrap()
                .justify_center()
                .map(|answers| match ladder.narrow {
                    true => answers.gap_x(design::space::SM),
                    false => answers.gap_x(BUTTON),
                })
                .gap_y(design::space::LG)
                .py(design::space::BLOCK)
                .child(answer_button(
                    ("huddle-decline", LEAVE, words::DECLINE),
                    words::decline(&caller),
                    theme.danger,
                    ring.clone(),
                    |view, ring, cx| view.decline(ring.id, cx),
                    cx,
                    ladder,
                ))
                .child(answer_button(
                    ("huddle-answer", ANSWER, words::ANSWER),
                    words::answer(&caller),
                    theme.success,
                    ring.clone(),
                    |view, ring, cx| view.answer(ring, Room::InPlace, cx),
                    cx,
                    ladder,
                )),
        )
}

/// One of the two answers: a filled square with its glyph, its word under
/// it.
fn answer_button(
    (id, glyph, word): (&'static str, &'static str, &'static str),
    name: String,
    fill: Hsla,
    ring: Listed,
    act: fn(&mut Huddle, Listed, &mut Context<Huddle>),
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
) -> Div {
    let square: Stateful<Div> = div()
        .id(id)
        .size(BUTTON)
        .flex()
        .items_center()
        .justify_center()
        .bg(fill)
        .text_color(white())
        .role(Role::Button)
        .aria_label(name)
        .child(design::icon(glyph, ladder.icon));
    let square = design::pressed(square, ladder).focusable().on_click(
        cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| act(view, ring.clone(), cx)),
    );
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(design::space::SM)
        .child(square)
        .child(div().text_type(ladder.caption).child(word))
}
