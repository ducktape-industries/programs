//! The device check (phone boards 10, 11, 12, 20 and 21, `design-phone/
//! SPEC.md` §1; no Expo source: a new screen in the Expo kit's look). Your
//! picture, square, with the microphone, the camera and the flip over it;
//! then the Sound route with the speaker test, the microphone with its
//! level, Record and play back, Hear myself live, Mirror my picture; and
//! Join at the foot, never scrolled away. A phone's route sets the
//! microphone and the speaker together, so the Sound row's press, which
//! opens the sound sheet, picks both, and the Microphone row has none; what
//! is wrong with the microphone is said there, never under the speaker's
//! name. The flip stands for a camera menu.
//!
//! Reads the picks and switches, the device lists and what the pieces
//! told. Writes the toggles, the flip, the mirror, the live loop, a
//! recording, the speaker test, a retry or the system's settings for a
//! device in trouble, the sound sheet's opening and the room
//! (`enter_room`: a phone keeps one window, so Join floats nothing).
use view::design::{IconButton, Kind as ButtonKind, Ladder};
use view::prelude::*;
use view::{Div, Stateful};

use super::SOUND;
use super::parts::{self, CHIP, FLIP};
use crate::look::{self, MIC, PLAY, SPEAKER, STOP, VIDEO, black, glass, white};
use crate::words::{self, Device};
use crate::{Huddle, Kind, RECORD_SECONDS};

/// Your face while the camera is off (SPEC §1.1).
const FACE: Pixels = px(56.);

/// A glyph over the picture (SPEC §1.1).
const GLASS_GLYPH: view::Rems = design::rem(20.);

/// How tall the microphone's level is (SPEC §1.2).
const METER: Pixels = px(4.);

pub(super) fn screen(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let narrow = ladder.narrow;
    let picture = fitted(preview(view, cx, ladder, theme), move |size, style| {
        let insets = px(2. * super::super::f(design::space::BLOCK));
        let side = (size.width - insets).max(px(0.));
        match narrow {
            true => style.w(side),
            false => style.size(side),
        }
    });
    let nav = super::super::entry::nav(cx);
    design::page("huddle-check", view.way_in_drawn(), nav, ladder, theme)
        .caption(say!(check_your_camera_and_microphone))
        .child(
            div()
                .id("huddle-check-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(div().p(design::space::BLOCK).child(picture))
                .child(design::section_head(
                    "huddle-sound-head",
                    words::SOUND,
                    ladder,
                    theme,
                ))
                .child(sound(view, cx, ladder, theme))
                .child(microphone(view, cx, ladder, theme))
                .child(record(view, cx, ladder, theme))
                .child(monitor(view, cx, ladder, theme))
                .child(design::section_head(
                    "huddle-picture-head",
                    say!(picture),
                    ladder,
                    theme,
                ))
                .child(mirror(view, cx, ladder, theme)),
        )
        .child(join(view, cx, ladder, theme))
}

/// Your picture, square across the body less its insets (a phone held
/// upright gives a tall picture; cut square it leaves the Sound rows above
/// the fold), the chip, the camera's card, and the buttons over its foot.
fn preview(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let off = view.camera_off;
    let card = parts::state_card(view, cx, ladder, theme);
    // the flip stands down while a card says what is wrong
    let flip = card
        .is_none()
        .then(|| flip(view, cx, ladder, theme))
        .flatten();
    let least = parts::least_picture(ladder, cx);
    div()
        .id("huddle-preview")
        .relative()
        .flex_none()
        .overflow_hidden()
        .when_some(least, |preview, least| {
            preview.min_h(least).flex().flex_col()
        })
        .bg(match off || view.trouble_said(Device::Camera).is_some() {
            true => theme.surface_raised,
            false => black(),
        })
        .when(view.camera_placed(), |preview| {
            let piece = parts::camera_piece(view, cx);
            preview.child(piece.absolute().inset_0().size_full())
        })
        .when(off, |preview| {
            preview.child(
                look::middle(look::face(FACE, theme))
                    .when(ladder.narrow, |face| {
                        face.relative().mt(design::space::LG).pt(CHIP)
                    })
                    .child(
                        div()
                            .text_type(ladder.secondary)
                            .text_color(theme.muted)
                            .child(say!(your_camera_is_off)),
                    ),
            )
        })
        .children(card)
        .child(parts::chip(view, false, ladder, theme))
        .child(
            div()
                .map(|foot| match ladder.narrow {
                    true => foot.relative().mt_auto().py(design::space::SM),
                    false => foot.absolute().left_0().right_0().bottom(design::space::LG),
                })
                .flex()
                .flex_wrap()
                .justify_center()
                .gap(design::space::SM)
                .child(mic_toggle(view, cx, ladder, theme))
                .child(camera_toggle(view, cx, ladder, theme))
                .children(flip),
        )
}

/// A glyph button over the picture (SPEC §1.1), the kit's, a finger's
/// size: on the dark glass with a white glyph, the danger fill while
/// `off`; over no picture (the camera off or in trouble), the window's
/// ground in a strong hairline.
fn over_picture<F>(button: IconButton<F>, off: bool, view: &Huddle, theme: &Theme) -> IconButton<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    match (off, view.is_off(Device::Camera)) {
        (true, _) => button
            .bg(theme.danger)
            .text_color(theme.ink_on(theme.danger)),
        (false, false) => button.bg(glass()).text_color(white()),
        (false, true) => button
            .bg(theme.background)
            .border_1()
            .border_color(theme.border_strong),
    }
}

fn mic_toggle(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let off = view.is_off(Device::Microphone);
    let glyph = design::struck_icon(MIC, off, GLASS_GLYPH);
    let toggle = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.toggle_mute(cx));
    let name = say!(microphone);
    let button = design::icon_button("huddle-mic", glyph, name, ladder, theme, toggle);
    over_picture(button.toggled(!off), off, view, theme)
}

fn camera_toggle(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let off = view.is_off(Device::Camera);
    let glyph = design::struck_icon(VIDEO, off, GLASS_GLYPH);
    let toggle = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.toggle_camera(cx));
    let name = say!(camera);
    let button = design::icon_button("huddle-camera", glyph, name, ladder, theme, toggle);
    over_picture(button.toggled(!off), off, view, theme)
}

/// The flip to the camera on the other side, where the host lists a front
/// and a back one; standing still while the camera is off.
fn flip(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<impl IntoElement + use<>> {
    let other = view.other_camera()?;
    let glyph = design::icon(FLIP, GLASS_GLYPH);
    let flip = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.flip(cx));
    let name = words::flip(other.facing);
    let button = design::icon_button("huddle-flip", glyph, name, ladder, theme, flip);
    Some(over_picture(
        button.enabled(!view.camera_off),
        false,
        view,
        theme,
    ))
}

/// The Sound route (SPEC §1.2), its name the press that opens the sound
/// sheet; then the speaker test, which sounds with the microphone in
/// trouble too (an output, apart from it).
fn sound(view: &Huddle, cx: &mut Context<Huddle>, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let route = view.shown_device(Kind::Speaker);
    let open = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| {
        view.open_menu(SOUND, "huddle-sound", cx)
    });
    // the route's words and the chevron are the press; the test beside them
    // is one of its own, never inside it
    let press = div()
        .id("huddle-sound")
        .map(design::beside)
        .flex()
        .items_center()
        .gap(design::space::LG)
        .role(Role::Button)
        .aria_label(words::sound(route.as_deref()))
        .focusable()
        .on_click(open)
        .child(design::lead(
            design::icon(SPEAKER, ladder.icon_row).text_color(theme.muted),
        ))
        .child(
            design::row_words(design::row_title(route.unwrap_or_default(), ladder, theme))
                .children(
                    view.speaker_line()
                        .map(|why| design::row_caption(why, ladder, theme)),
                ),
        )
        .child(design::chevron(ladder, theme));
    let test = design::button(
        "huddle-sound-test",
        if view.chiming {
            say!(playing)
        } else {
            say!(test)
        },
        ladder,
        theme,
        cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.chime(cx)),
    )
    .turns([say!(test), say!(playing)])
    .busy(view.chiming)
    .small()
    .enabled(view.can_test());
    let test = div()
        .flex()
        .flex_col()
        .flex_none()
        .min_w(crate::ui::TEST_ROOM)
        .child(test);
    design::row("huddle-sound-row", ladder, theme)
        .min_h(ladder.row_tall)
        .flex_wrap()
        .child(design::pressed(press, ladder))
        .child(test)
}

/// The microphone (SPEC §1.2): its level, or what is wrong with it over
/// what fixes that.
fn microphone(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let name = design::row_words(design::row_title(say!(microphone), ladder, theme));
    let said = match view.trouble_said(Device::Microphone) {
        Some(state) => {
            let is_tried = view.is_tried_again(Device::Microphone);
            let piece = is_tried.then(|| parts::mic_piece(view, cx).absolute().size(px(0.)));
            let line = words::phone_line(Device::Microphone, state);
            let trouble = look::why(view, Device::Microphone, line)
                .id("huddle-mic-trouble")
                .text_type(ladder.secondary)
                .text_color(theme.danger)
                .children(piece);
            let fixes = parts::fixes(view, Device::Microphone, cx, ladder, theme);
            name.child(trouble).child(fixes.mt(design::space::SM))
        }
        None => name.child(meter(view, cx, theme)),
    };
    design::row("huddle-microphone-row", ladder, theme)
        .min_h(ladder.row_tall)
        .child(design::lead(
            design::icon(MIC, ladder.icon_row).text_color(theme.muted),
        ))
        .child(said)
}

// SDK gap: #417 has no level meter for a microphone piece; swap when the
// kit has one
/// The microphone's level, which the host draws as a bar in the text's
/// colour over the track; the track alone while the microphone is muted.
fn meter(view: &Huddle, cx: &mut Context<Huddle>, theme: &Theme) -> Stateful<Div> {
    div()
        .id("huddle-meter")
        .mt(design::space::XS)
        .h(METER)
        .w_full()
        .bg(theme.surface_raised)
        .role(Role::Meter)
        .aria_label(say!(microphone_level))
        .aria_value(words::level(view.speaking()))
        .when(view.mic_placed(), |meter| {
            meter.child(
                parts::mic_piece(view, cx)
                    .size_full()
                    .bg(theme.surface_raised)
                    .text_color(theme.foreground),
            )
        })
}

/// Record five seconds and play them back (SPEC §1.3): the whole row the
/// press while the microphone is live, or to stop what is under way.
fn record(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let playback = view.mic_state.playback.clone();
    let under_way = playback != Playback::Idle;
    let line = words::record_line(view.muted, &playback);
    let under = design::row_caption(line, ladder, theme).id("huddle-record-line");
    let under = match playback {
        // the countdown in the data face
        Playback::Recording if !view.muted => design::wraps(under.flex(), ladder).child(
            div()
                .font_family(design::fonts::FAMILY_MONO)
                .child(view.countdown()),
        ),
        Playback::Playing if !view.muted => {
            design::dots_after(design::wraps(under.flex(), ladder), theme)
        }
        _ => under,
    };
    let row = design::row("huddle-record", ladder, theme)
        .min_h(ladder.row_tall)
        .role(Role::Button)
        .child(design::lead(
            design::icon(if under_way { STOP } else { PLAY }, ladder.icon_row)
                .text_color(theme.muted),
        ))
        .child(
            design::row_words(design::row_title(words::record(&playback), ladder, theme))
                .child(under),
        );
    match view.can_record() {
        true => design::pressed(row, ladder)
            .focusable()
            .on_click(
                cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| {
                    match under_way {
                        true => view.recorder.stop(),
                        false => view.recorder.record(RECORD_SECONDS),
                    }
                    cx.notify();
                }),
            ),
        false => row.opacity(0.5).aria_disabled(true),
    }
}

/// Hear myself live (SPEC §1.4): refused where the sound loops back into
/// the microphone (the phone's speaker is a hand's width from it), and the
/// line under it says so, or what the loop does. Until the routes are
/// listed the line keeps the room of the longest and is not seen: which
/// one holds is not known yet.
fn monitor(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let loops = view.loops_back();
    let route = view.speaker_in_use().map(|speaker| speaker.kind);
    let switch = design::switch(
        "huddle-monitor",
        say!(hear_myself_live),
        view.monitor && !loops,
        view.mic_live() && !loops,
        ladder,
        theme,
        cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| {
            view.monitor = !view.monitor;
            cx.notify();
        }),
    );
    let unlisted = matches!(view.audio, Loadable::Idle | Loadable::Loading(_));
    let tone = match (unlisted, loops) {
        (true, _) => theme.muted.opacity(0.),
        (false, true) => theme.warning,
        (false, false) => theme.muted,
    };
    switch_row(
        ("huddle-monitor-row", say!(hear_myself_live)),
        (words::hear_myself_line(route), tone),
        switch,
        ladder,
        theme,
    )
}

/// Mirror my picture (SPEC §1.5): on until switched off, and standing
/// still while the back camera is in use, which is never mirrored.
fn mirror(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let switch = design::switch(
        "huddle-mirror",
        say!(mirror_my_picture),
        !view.unmirrored,
        !view.facing_away(),
        ladder,
        theme,
        cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| {
            view.unmirrored = !view.unmirrored;
            cx.notify();
        }),
    );
    switch_row(
        ("huddle-mirror-row", say!(mirror_my_picture)),
        (say!(front_camera_only_back_camera), theme.muted),
        switch,
        ladder,
        theme,
    )
}

/// A row a switch ends: its title over a line in `tone`, which wraps.
fn switch_row(
    (id, title): (&'static str, &'static str),
    (line, tone): (&'static str, Hsla),
    switch: Stateful<Div>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    design::row(id, ladder, theme)
        .min_h(ladder.row_tall)
        .child(
            design::row_words(design::row_title(title, ladder, theme)).child(
                div()
                    .id(SharedString::from(format!("{id}-line")))
                    .text_type(ladder.secondary)
                    .text_color(tone)
                    .child(line),
            ),
        )
        .child(switch)
}

/// Join, at the foot under a hairline, never scrolled away; why the last
/// call did not go on over it.
fn join(view: &Huddle, cx: &mut Context<Huddle>, ladder: &Ladder, theme: &Theme) -> Div {
    let note = view.note().map(|note| {
        div()
            .id("huddle-call-note")
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(note)
    });
    let join = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.enter_room(cx));
    div()
        .flex_none()
        // a column stretches the button it holds across its width
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .p(design::space::BLOCK)
        .border_t_1()
        .border_color(theme.border)
        .children(note)
        .children(super::super::who_will_know(view, ladder, theme))
        .child(match view.before_joining() {
            Some(first) => crate::ui::entry::said(first, ladder, theme).into_any_element(),
            None => design::button(
                "huddle-join",
                view.way_in_on_the_button(),
                ladder,
                theme,
                join,
            )
            .named(view.way_in())
            .kind(ButtonKind::Primary)
            .into_any_element(),
        })
}
