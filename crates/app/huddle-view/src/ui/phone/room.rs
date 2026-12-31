//! The room (phone board 30, `design-phone/SPEC.md` §2; no Expo source: a
//! new screen in the Expo kit's look). Its title row holds the clock, who
//! is here and Invite; alone, your tile fills the stage, the picture
//! covering it, with the chip, a ring while you speak, and the line that
//! says no one else is here; in a call, the one speaking fills it and you
//! are a thumbnail over them, the rest a "+N" chip, as the desktop's float
//! has it. Under the stage, in the thumb's reach, the bar: the microphone,
//! the camera, the flip, the Sound route and Leave. The view stays where
//! it is (a phone keeps one window): no pin, no float.
//!
//! Beside Invite in the title row: Start a call with no call, Copy link in
//! one, and before it, where the device keeps cards on its lock screen,
//! the call's card, pressed while it is up. The knocks at the door are a strip over the stage, each with Let in
//! and Turn away. So is what is said of a microphone in trouble: your thumbnail lies over the top
//! of the stage and covers what stands there. Whatever else the room says stands over the stage's
//! foot, one line under the other, so none covers another however long it is.
//!
//! Reads the picks and switches, what the pieces told, the call's people,
//! its door and the room's clock. Writes the toggles, the flip, a retry or
//! the system's settings for a device in trouble, the sound and invite
//! sheets' opening, a call's start, its link, a knock's answer and the
//! check (`leave_room`).
use view::design::{IconButton, Ladder};
use view::prelude::*;
use view::{Div, FontWeight, Stateful, relative};

use super::SOUND;
use super::parts::{self, FLIP, SMARTPHONE};
use crate::call::COPY_LINK;
use crate::look::{self, LEAVE, MIC, SPEAKER, VIDEO, black, glass, white};
use crate::people;
use crate::sharing;
use crate::ui::f;
use crate::words::{self, Device};
use crate::{Huddle, Kind, Which};

// the title row's glyphs, by the Lucide names `design::icon` draws
const INVITE: &str = "user-plus";
const START: &str = "phone";
const LINK: &str = "link";

/// Your face while the camera is off (SPEC §2.1), and in your thumbnail.
const FACE: Pixels = px(72.);
const THUMBNAIL_FACE: Pixels = px(24.);

/// The bar's buttons, square in the thumb's reach (SPEC §2).
const BAR_BUTTON: Pixels = px(56.);
const BAR_MOST: f32 = 0.4;

const SAID_ABOVE: Pixels = px(68.);
const LINE_WIDTH: Pixels = px(320.);
const LINE_GLYPH: view::Rems = design::rem(14.);

pub(super) fn screen(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    // the check's page, in the room: the phone's own Back leaves it
    design::page(
        "huddle-room",
        view.room_called(),
        design::Nav::Child,
        ladder,
        theme,
    )
    .caption(words::in_room(&view.clock(), view.people_here()))
    .when_some(card(view, cx, ladder, theme), |page, card| {
        page.trailing(card)
    })
    .trailing(link_or_start(view, cx, ladder, theme))
    .trailing(invite(cx, ladder, theme))
    .children(people::voices(view, cx))
    .children(over_the_bar(view, cx, ladder, theme))
    .child(bar(view, cx, ladder, theme))
}

fn over_the_bar(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let agents = people::agents(view, false, cx, theme);
    let knocks = knocks(view, cx, ladder, theme);
    let mic_trouble = view.trouble_said(Device::Microphone);
    let mic_trouble = mic_trouble.map(|state| mic_trouble_card(view, state, cx, ladder, theme));
    let network = view.network().map(|line| network(view, line, cx, ladder));
    let lines: Vec<Stateful<Div>> = network.into_iter().chain(ringing(view, ladder)).collect();
    let (above, over) = match ladder.narrow {
        true => (lines, Vec::new()),
        false => (Vec::new(), lines),
    };
    let above = above.into_iter().map(|line| {
        let row = div().flex_none().p(design::space::SM);
        row.flex().justify_center().child(line)
    });
    let held_on = view.held_on().map(|(thing, link)| {
        let opens = say!(open_thing, thing);
        design::link("huddle-held-on", opens, link, ladder, theme)
            .flex_none()
            .px(design::space::BLOCK)
    });
    let held = (held_on.into_iter())
        .map(IntoElement::into_any_element)
        .chain(agents.into_iter().map(IntoElement::into_any_element))
        .chain(knocks.into_iter().map(IntoElement::into_any_element))
        .chain(mic_trouble.into_iter().map(IntoElement::into_any_element))
        .chain(above.map(IntoElement::into_any_element))
        .chain([stage(view, over, cx, ladder, theme).into_any_element()]);
    if !ladder.narrow {
        return held.collect();
    }
    let body = div()
        .id("huddle-room-body")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .children(held);
    vec![body.into_any_element()]
}

/// Invite, at the title row's end: the people to ring, in a sheet.
fn invite(cx: &mut Context<Huddle>, ladder: &Ladder, theme: &Theme) -> impl IntoElement {
    let glyph = design::icon(INVITE, ladder.icon);
    let open = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| {
        view.open_menu(Which::Invite, "huddle-invite", cx)
    });
    design::icon_button(
        "huddle-invite",
        glyph,
        say!(invite_people),
        ladder,
        theme,
        open,
    )
}

/// Beside Invite: Start a call with no call (one with no one rung, whose
/// link brings people to its door); Copy link in one, a check over its
/// glyph for a moment once copied.
fn link_or_start(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let (id, glyph, name) = match view.call.is_some() | view.is_starting_a_call() {
        true => (COPY_LINK, LINK, say!(copy_link)),
        false => ("huddle-start", START, say!(start_call)),
    };
    let answer = view.answers.of(id, cx);
    let press = cx.listener(
        |view: &mut Huddle, _: &ClickEvent, _, cx| match view.call.is_some() {
            true => view.copy_link(cx),
            false => view.start_alone(cx),
        },
    );
    design::icon_button(
        id,
        design::done_icon(glyph, say!(link_copied), answer, ladder.icon, theme),
        name,
        ladder,
        theme,
        press,
    )
    .enabled(!view.is_starting_a_call())
}

fn card(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<impl IntoElement> {
    let up = view.card_up()?;
    let name = match up {
        true => say!(take_off_lock_screen),
        false => say!(show_on_lock_screen),
    };
    let press = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.press_card(cx));
    let glyph = design::icon(SMARTPHONE, ladder.icon);
    Some(design::icon_button("huddle-card", glyph, name, ladder, theme, press).opened(up))
}

/// The knocks at the door, a strip over the stage: each one's face and
/// name, Let in and Turn away.
fn knocks(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let knocks = view.call.as_ref()?.knocks();
    if knocks.is_empty() {
        return None;
    }
    let rows = knocks.iter().map(|who| {
        let who = *who;
        let name = view.name(who);
        let admit =
            cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| view.admit(who, cx));
        let turn_away =
            cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| view.turn_away(who, cx));
        div()
            .id(SharedString::from(format!("huddle-knock-{who}")))
            .flex()
            .items_center()
            .gap(design::space::SM)
            .map(|knock| design::wraps(knock, ladder))
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .role(Role::Group)
            .aria_label(words::asking_to_join(&name))
            .child(design::face(
                view.accounts.faces().of(who),
                ladder.avatar,
                theme,
            ))
            .child(
                // wraps: a long name keeps its words
                design::beside(view.once_named(div(), who))
                    .text_type(ladder.secondary)
                    .font_weight(FontWeight::MEDIUM)
                    .child(words::asking_to_join(&name)),
            )
            .child(
                design::button(
                    format!("huddle-admit-{who}"),
                    say!(let_in),
                    ladder,
                    theme,
                    admit,
                )
                .named(words::let_in(&name))
                .small()
                .kind(design::Kind::Primary),
            )
            .child(
                design::button(
                    format!("huddle-turn-away-{who}"),
                    say!(turn_away),
                    ladder,
                    theme,
                    turn_away,
                )
                .named(words::turn_away(&name))
                .small(),
            )
    });
    Some(
        div()
            .id("huddle-knocks")
            .flex_none()
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .children(rows),
    )
}

/// `lines` over the stage's foot, the last at the bottom, clear of what lies in the foot's corners.
fn over_the_foot(lines: impl IntoIterator<Item = Stateful<Div>>) -> Div {
    div()
        .absolute()
        .left(design::space::LG)
        .right(design::space::LG)
        .bottom(SAID_ABOVE)
        .flex()
        .flex_col()
        .items_center()
        .gap(design::space::XS)
        .children(lines)
}

fn stage(
    view: &Huddle,
    lines: Vec<Stateful<Div>>,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let others = view
        .call
        .as_ref()
        .map(|call| call.order())
        .unwrap_or_default();
    let least = parts::least_picture(ladder, cx);
    let stage = div()
        .id("huddle-stage")
        .relative()
        .map(|stage| match least {
            Some(least) => stage.flex_none().min_h(least),
            None => stage.flex_1().min_h_0(),
        })
        .flex()
        .flex_col()
        .children(sharing::own_screen(view, cx));
    if let Some(shared) = sharing::shown(view, true, cx) {
        return stage
            .child(shared.flex_1().min_h(least.unwrap_or_default()))
            .child(thumbnail(view, tile(view, false, cx, ladder, theme), theme))
            .child(over_the_foot(lines));
    }
    if sharing::yours_shown(view) {
        return stage
            .child(sharing::yours(view, true, cx))
            .child(thumbnail(view, tile(view, false, cx, ladder, theme), theme))
            .child(over_the_foot(lines));
    }
    let Some(main) = others.first().copied() else {
        let solo = solo(view, ladder).filter(|_| !ladder.narrow);
        return stage
            .child(tile(view, true, cx, ladder, theme))
            .child(over_the_foot(lines.into_iter().chain(solo)));
    };
    let face = cx.measure(|size| people::face_in(size.width.into()));
    stage
        .child(
            people::tile(view, main, face, cx, ladder, theme)
                .flex_1()
                .min_h(least.unwrap_or_default())
                .child(people::chip(view, main, ladder)),
        )
        .child(thumbnail(view, tile(view, false, cx, ladder, theme), theme))
        .children((others.len() > 1).then(|| {
            let open = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| {
                view.open_menu(Which::Here, people::MORE, cx)
            });
            people::more(view, others.len() - 1, ladder, open)
                .absolute()
                .left(design::space::LG)
                .top(design::space::LG)
        }))
        .child(over_the_foot(lines))
}

/// Your tile over whoever fills the stage: a third of the window wide.
fn thumbnail(view: &Huddle, you: Stateful<Div>, theme: &Theme) -> Stateful<Div> {
    let aside = sharing::sets_you_aside(view);
    you.absolute()
        .top(design::space::LG)
        .right(design::space::LG)
        .w(relative(if aside { 0. } else { 1. / 3. }))
        .aspect_ratio(9. / 16.)
        .when(!aside, |you| look::thumbnail(view, you, theme))
}

fn glass_line(id: &'static str, ladder: &Ladder) -> Stateful<Div> {
    div()
        .id(id)
        .max_w(LINE_WIDTH)
        .px(design::space::SM)
        .py(design::space::XXS)
        .bg(glass())
        .text_color(white())
        .text_type(ladder.secondary)
}

/// `glass_line` whose words stand after a glyph.
fn marked_line(id: &'static str, glyph: &'static str, ladder: &Ladder) -> Stateful<Div> {
    glass_line(id, ladder)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .map(|line| design::wraps(line, ladder))
        .child(design::icon(glyph, LINE_GLYPH))
}

/// Whom the call rings, while someone else is in it too.
fn ringing(view: &Huddle, ladder: &Ladder) -> Option<Stateful<Div>> {
    let said = view.rings_said_beside_others()?;
    let line = marked_line("huddle-ringing", START, ladder);
    Some(line.child(div().min_w_0().child(said)))
}

fn network(
    view: &Huddle,
    line: String,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
) -> Stateful<Div> {
    marked_line("huddle-network", look::line_glyph(view), ladder)
        .child(div().min_w_0().child(line.clone()))
        .when(view.waits(), |row| {
            row.child(design::spinner_toned("waiting", line, white()))
        })
        .when(view.noting(), |row| {
            let close = look::close_note(LINE_GLYPH, cx).size(ladder.hit);
            row.child(look::once_read(view, close, cx))
        })
}

fn mic_trouble_card(
    view: &Huddle,
    state: &MediaState,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let line = words::phone_line(Device::Microphone, state);
    div()
        .id("huddle-mic-trouble")
        .flex_none()
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .px(design::space::BLOCK)
        .py(design::space::LG)
        .bg(theme.danger_soft)
        .border_b_1()
        .border_color(theme.danger)
        .child(
            look::why(view, Device::Microphone, line)
                .text_type(ladder.secondary)
                .text_color(theme.danger),
        )
        .child(parts::fixes(view, Device::Microphone, cx, ladder, theme))
}

/// Your tile: the picture covering it, mirrored as the model says (or
/// your face, the camera off), the camera's card, a ring while you speak,
/// the chip; `alone`, filling the stage, else a thumbnail the caller sizes, with the muted mark alone.
fn tile(
    view: &Huddle,
    alone: bool,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let off = view.camera_off;
    let speaking = view.speaking();
    let least = parts::least_picture(ladder, cx);
    let troubled = view.trouble_said(Device::Camera).is_some();
    let ground = match alone && view.camera_placed() && !troubled {
        true => black(),
        false => look::picture_ground(view, theme),
    };
    div()
        .id("huddle-tile-you")
        .relative()
        .when(alone, |tile| match least {
            Some(least) => tile.flex_1().min_h(least).flex().flex_col(),
            None => tile.flex_1().min_h_0(),
        })
        .overflow_hidden()
        .role(Role::Group)
        .aria_label(say!(you))
        .bg(ground)
        .when(view.camera_placed(), |tile| {
            let piece = parts::camera_piece(view, cx);
            tile.child(piece.absolute().inset_0().size_full())
        })
        // the microphone has nothing to draw in the room: it is there to
        // be heard, and to say who is speaking
        .when(view.mic_placed(), |tile| {
            tile.child(parts::mic_piece(view, cx).absolute().size(px(0.)))
        })
        .when(off, |tile| {
            let side = if alone { FACE } else { THUMBNAIL_FACE };
            let yours = look::face(side, theme);
            let voiced = people::voiced(yours, view.speaks(), theme);
            let face = look::middle(voiced);
            tile.child(match ladder.narrow {
                true => face.relative().flex_1(),
                false => face,
            })
        })
        .when(alone, |tile| {
            tile.children(parts::state_card(view, cx, ladder, theme))
        })
        .children((view.speaks().filter(|_| !off)).map(|speaks| people::ring(speaks, theme)))
        .when(!alone & view.is_off(Device::Microphone), |tile| {
            tile.child(look::thumbnail_muted(parts::MARK, theme))
        })
        .when(alone, |tile| {
            let solo = solo(view, ladder).filter(|_| ladder.narrow);
            tile.child(parts::chip(view, speaking, ladder, theme))
                .children(solo.map(|solo| {
                    let foot = div().relative().mt_auto().p(design::space::SM);
                    foot.flex().justify_center().child(solo)
                }))
        })
}

/// The room says when no one else is in it: over the stage's foot, or in a narrow room at the foot of
/// your tile, which scrolls.
fn solo(view: &Huddle, ladder: &Ladder) -> Option<Stateful<Div>> {
    let alone = view.said_alone().filter(|_| !view.away())?;
    let line = glass_line("huddle-solo", ladder);
    Some(line.text_center().child(alone))
}

fn bar(view: &Huddle, cx: &mut Context<Huddle>, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let squares = 5. + f32::from(u8::from(view.screen_hosted));
    let (hit, gap) = (f(ladder.hit), f(design::space::SM));
    let least = squares * hit + (squares - 1.) * gap + 2. * f(design::space::BLOCK);
    let wraps = cx.measure(move |size| size.width < px(least));
    let mic = mic_toggle(view, cx, ladder, theme).into_any_element();
    let camera = camera_toggle(view, cx, ladder, theme).into_any_element();
    let flip = flip(view, cx, ladder, theme).into_any_element();
    let sound = sound(view, cx, ladder, theme).into_any_element();
    let share =
        (view.screen_hosted).then(|| share_toggle(view, cx, ladder, theme).into_any_element());
    let leave = leave(cx, ladder, theme).into_any_element();
    let rest = [camera, flip, sound].into_iter().chain(share);
    let squares: Vec<AnyElement> = match ladder.narrow {
        true => [mic, leave].into_iter().chain(rest).collect(),
        false => [mic].into_iter().chain(rest).chain([leave]).collect(),
    };
    let bar = div()
        .id("huddle-bar")
        .flex_none()
        .flex()
        .when(wraps, |bar| bar.flex_wrap().justify_center())
        .gap(design::space::SM)
        .pt(design::space::LG)
        .pb(design::space::SM)
        .px(design::space::BLOCK)
        .border_t_1()
        .border_color(theme.border)
        .bg(theme.background)
        .children(squares);
    if !ladder.narrow {
        return bar.into_any_element();
    }
    let bar = bar.overflow_y_scroll();
    fitted(bar, |size, style| style.max_h(size.height * BAR_MOST)).into_any_element()
}

fn share_toggle(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let glyph = sharing::mark(view, ladder.icon);
    let toggle = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.toggle_sharing(cx));
    let name = say!(share_screen);
    let button = design::icon_button("huddle-share", glyph, name, ladder, theme, toggle);
    square(button.toggled(sharing::is_on(view)), false, ladder, theme)
}

/// A square of the bar (SPEC §2), the kit's glyph button grown to the
/// thumb's reach: its glyph in a strong hairline, the danger fill while
/// `off`.
fn square<F>(button: IconButton<F>, off: bool, ladder: &Ladder, theme: &Theme) -> IconButton<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let button = button.size(BAR_BUTTON).flex_shrink(1.).min_w(ladder.hit);
    match off {
        true => button
            .bg(theme.danger)
            .text_color(theme.ink_on(theme.danger)),
        false => button.border_1().border_color(theme.border_strong),
    }
}

/// The microphone: slashed on the danger fill while muted or in trouble
/// (the line over the stage says what the trouble is).
fn mic_toggle(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let off = view.is_off(Device::Microphone);
    let glyph = design::struck_icon(MIC, off, ladder.icon);
    let toggle = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.toggle_mute(cx));
    let name = say!(microphone);
    let button = design::icon_button("huddle-mic", glyph, name, ladder, theme, toggle);
    square(button.toggled(!off), off, ladder, theme)
}

fn camera_toggle(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let off = view.is_off(Device::Camera);
    let glyph = design::struck_icon(VIDEO, off, ladder.icon);
    let toggle = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.toggle_camera(cx));
    let name = say!(camera);
    let button = design::icon_button("huddle-camera", glyph, name, ladder, theme, toggle);
    square(button.toggled(!off), off, ladder, theme)
}

/// The flip to the camera on the other side; standing still while the
/// camera is off, or where the host lists no camera on the other side.
fn flip(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let other = view.other_camera().map(|camera| camera.facing);
    let glyph = design::icon(FLIP, ladder.icon);
    let flip = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.flip(cx));
    let name = words::flip(other.unwrap_or(Facing::Back));
    let button = design::icon_button("huddle-flip", glyph, name, ladder, theme, flip);
    square(
        button.enabled(other.is_some() && !view.camera_off),
        false,
        ladder,
        theme,
    )
}

/// The Sound route, named with it: it opens the sound sheet.
fn sound(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let glyph = design::icon(SPEAKER, ladder.icon);
    let open = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| {
        view.open_menu(SOUND, "huddle-sound", cx)
    });
    let name = words::sound(view.shown_device(Kind::Speaker).as_deref());
    let button = design::icon_button("huddle-sound", glyph, name, ladder, theme, open);
    square(button, false, ladder, theme)
}

/// Leave: back to the check.
fn leave(cx: &mut Context<Huddle>, ladder: &Ladder, theme: &Theme) -> impl IntoElement {
    let glyph = design::icon(LEAVE, ladder.icon);
    let leave = cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.leave_room(cx));
    let button = design::icon_button("huddle-leave", glyph, say!(leave), ladder, theme, leave);
    square(button, true, ladder, theme)
}
