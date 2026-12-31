//! What the check and the room both draw (the phone boards, `design-phone/
//! SPEC.md` §0: no Expo source, the Expo kit's look): the two pieces, the
//! chip that says it is you, and the card a camera in trouble or slow to
//! open shows over its picture. They draw what the model says; the card's
//! buttons write through its verbs. What the desktop draws alike (the
//! glass, the shared glyphs, your face) is `look`'s. The ones marked "SDK
//! gap" are pieces the kit (#417) lacks, drawn here until it has them.
use view::design::{Kind as ButtonKind, Ladder};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::look::{self, MIC_OFF, SPEAKING, VIDEO, glass, muted_mark, white};
use crate::words::{self, Device};
use crate::{Huddle, Screen};

// the phone's own glyphs, by the Lucide names `design::icon` draws
pub(super) const FLIP: &str = "switch-camera";
pub(super) const SMARTPHONE: &str = "smartphone";

/// How tall the chip is, and its mark (SPEC §1.1), which stands alone in your thumbnail.
pub(super) const CHIP: view::Rems = design::rem(24.);
pub(super) const MARK: view::Rems = design::rem(12.);

/// A camera opening says so in the kit's empty state's measures: its
/// glyph, and how wide its line runs (SPEC §3).
const CARD_GLYPH: view::Rems = design::rem(28.);
const CARD_TEXT: Pixels = px(280.);

/// What the kit's empty state leaves over and under, and beside, what it says.
const CARD_ROOM: [view::Rems; 2] = [design::rem(40.), design::rem(32.)];

pub(super) fn least_picture(ladder: &Ladder, cx: &mut Context<Huddle>) -> Option<Pixels> {
    let narrow = ladder.narrow;
    narrow.then(|| cx.measure(|size| size.width))
}

pub(super) fn centred(id: &'static str, held: impl IntoElement) -> Stateful<Div> {
    div()
        .id(id)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .child(div().w_full().flex_none().my_auto().child(held))
}

/// The camera's piece, covering its box, mirrored as the model says, on
/// the camera picked (the flip's), else the system's default.
pub(super) fn camera_piece(view: &Huddle, cx: &mut Context<Huddle>) -> view::Camera {
    camera(view.camera_key())
        .mirror(view.mirrored())
        .object_fit(ObjectFit::Cover)
        .on_state(cx.listener(|view: &mut Huddle, state: &MediaState, _, cx| {
            view.heard_camera(state, cx);
            cx.notify();
        }))
        .when_some(view.own_track(Device::Camera), |piece, track| {
            piece.publish(track)
        })
        .when_some(view.camera.clone(), |piece, id| piece.device(id))
}

/// The microphone's piece. It names no microphone: a phone's follows the
/// route, which the speaker picked sets (`output`). The live loop runs on
/// the check only, and never where the sound loops back.
pub(super) fn mic_piece(view: &Huddle, cx: &mut Context<Huddle>) -> view::Microphone {
    microphone(view.mic_key())
        .monitor(view.monitor && view.screen == Screen::Check && !view.loops_back())
        .track(&view.recorder)
        .on_state(cx.listener(|view: &mut Huddle, state: &MediaState, _, cx| {
            view.heard_mic(state, cx);
            cx.notify();
        }))
        .when_some(view.own_track(Device::Microphone), |piece, track| {
            piece.publish(track).muted(!view.sends_voice())
        })
        .when_some(view.speaker.clone(), |piece, id| piece.output(id))
}

// SDK gap: #417's badge holds a label alone, and the chip leads with a
// mark and trails the mirror's tag; swap when the kit has a chip over a
// picture
/// "You" at the picture's top left: the muted mark before it whenever the
/// microphone's control is drawn off (or, while `speaking`, the speaking one), "· mirrored" after it while the picture
/// is (not while the camera is still opening: there is no picture yet).
/// On the glass over the picture; with the camera off, on the window's
/// ground in a hairline.
pub(super) fn chip(view: &Huddle, speaking: bool, ladder: &Ladder, theme: &Theme) -> Div {
    let picture = !view.camera_off;
    let (danger, tone) = match picture {
        true => (muted_mark(), white()),
        false => (theme.danger, theme.foreground),
    };
    let mark = match (view.is_off(Device::Microphone), speaking) {
        (true, _) => Some(("huddle-mark-muted", MIC_OFF, say!(muted), danger)),
        (false, true) => Some(("huddle-mark-speaking", SPEAKING, say!(speaking), tone)),
        (false, false) => None,
    };
    let tagged = view.camera_placed() && !view.camera_opening() && view.mirrored();
    div()
        .absolute()
        .top(design::space::LG)
        .left(design::space::LG)
        .map(|chip| design::wraps(design::tall(chip, CHIP, ladder), ladder))
        .px(design::space::XS)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .text_type(ladder.secondary)
        .text_color(tone)
        .map(|chip| match picture {
            true => chip.bg(glass()),
            false => chip
                .bg(theme.background)
                .border_1()
                .border_color(theme.border),
        })
        .children(mark.map(|(id, glyph, name, color)| {
            div()
                .id(id)
                .flex()
                .role(Role::Image)
                .aria_label(name)
                .child(design::icon(glyph, MARK).text_color(color))
        }))
        .child(say!(you))
        .when(tagged, |chip| {
            chip.child(
                div()
                    .font_family(design::fonts::FAMILY_MONO)
                    .opacity(0.7)
                    .child(words::MIRRORED.said()),
            )
        })
}

/// The card over the picture (SPEC §3) while the camera is still opening
/// (the system asking first) or in trouble; none while it is neither.
pub(super) fn state_card(
    view: &Huddle,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let card = match (view.trouble_said(Device::Camera), view.camera_opening()) {
        (Some(state), _) => trouble(view, state, cx, ladder, theme),
        (None, true) => opening(ladder),
        (None, false) => return None,
    };
    Some(
        div()
            .id("huddle-camera-card")
            .map(|over| match ladder.narrow {
                true => over.relative().mt(design::space::LG).pt(CHIP),
                false => over.absolute().inset_0(),
            })
            .flex()
            .items_center()
            .justify_center()
            .child(card),
    )
}

// SDK gap: #417's empty_state draws on the window's ground, and this card
// sits white on the black of a picture not drawn yet; swap when the kit
// has a card over a picture
/// A camera still opening: its glyph, what is happening and what the
/// phone is about to ask, white on the black under the picture.
fn opening(ladder: &Ladder) -> Stateful<Div> {
    div()
        .id("huddle-camera-opening")
        .flex()
        .flex_col()
        .items_center()
        .gap(design::space::SM)
        .map(|card| match ladder.narrow {
            true => card.p(design::space::SM),
            false => card.p(design::space::XL),
        })
        .text_center()
        .text_color(white())
        .child(design::icon(VIDEO, CARD_GLYPH))
        .child(
            div()
                .text_type(ladder.body)
                .font_weight(FontWeight::MEDIUM)
                .flex()
                .items_center()
                .justify_center()
                .gap(design::space::XS)
                .map(|title| design::wraps(title, ladder))
                .child(say!(waiting_for_camera))
                .child(design::spinner_toned(
                    "opening",
                    say!(waiting_for_camera),
                    white(),
                )),
        )
        .child(
            div()
                .max_w(CARD_TEXT)
                .text_type(ladder.secondary)
                .opacity(0.7)
                .child(say!(allow_camera_when_your_phone)),
        )
}

/// A camera in trouble: the kit's empty state on the raised ground behind
/// it (its glyph, title and line), and what fixes it under them. While the camera is tried again its
/// words only keep their room, as [`look::why`] has it, and what fixes it stays where it is.
fn trouble(
    view: &Huddle,
    state: &MediaState,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let (title, text) = words::phone_trouble(Device::Camera, state);
    let glyph = look::trouble_glyph(Device::Camera, &state.status);
    let card = |id: &'static str, title: &'static str, text: String| {
        design::empty_state(id, glyph, title, text, ladder, theme).p_0()
    };
    let why = card("huddle-camera-why", title, text);
    let why = match view.is_tried_again(Device::Camera) {
        false => div().child(why),
        true => {
            let tried = card("huddle-camera-tried", say!(trying_again), String::new());
            let tried = tried.absolute().inset_0().justify_start();
            let tried = tried.whitespace_nowrap();
            div().relative().child(why.invisible()).child(tried)
        }
    };
    let fixes = fixes(view, Device::Camera, cx, ladder, theme);
    div()
        .id("huddle-camera-trouble")
        .flex()
        .flex_col()
        .items_center()
        .gap(design::space::SM)
        .py(CARD_ROOM[0])
        .px(CARD_ROOM[1])
        .child(why)
        .child(fixes.mt(design::space::SM).justify_center())
}

/// What fixes `device`'s trouble, in a row that wraps: Open Settings where
/// the host says its settings can (a refused device), Try again (a grant in
/// Settings does not reopen a piece let go), and on the check, for a phone
/// without the device, joining without it; in the room, keeping it off. The
/// caller places the row.
pub(super) fn fixes(
    view: &Huddle,
    device: Device,
    cx: &mut Context<Huddle>,
    ladder: &Ladder,
    theme: &Theme,
) -> Div {
    let prefix = look::fixes_id(device);
    let id = |what: &str| format!("{prefix}-{what}");
    let retry = look::retry_id(device);
    let open_settings =
        cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| view.open_settings(device, cx));
    let try_again =
        cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| view.retry(device, cx));
    let keep_off =
        cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| view.keep_off(device, cx));
    let without = cx.listener(move |view: &mut Huddle, _: &ClickEvent, _, cx| {
        view.do_without(device);
        view.enter_room(cx)
    });
    div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .when(view.settings_page(device).is_some(), |row| {
            let open = design::button(
                id("settings"),
                say!(open_settings),
                ladder,
                theme,
                open_settings,
            );
            row.child(open.named(words::open_settings(device)).small())
        })
        .child(
            design::button(retry, say!(try_again), ladder, theme, try_again)
                .named(words::try_again(device))
                .busy(view.is_tried_again(device))
                .result(say!(try_again), view.answers.of(retry, cx))
                .small(),
        )
        .when(view.can_do_without(device), |row| {
            let join = design::button(
                id("without"),
                words::join_without(device),
                ladder,
                theme,
                without,
            );
            row.child(join.small().kind(ButtonKind::Quiet))
        })
        .when(view.screen == Screen::Room, |row| {
            let off = design::button(id("off"), say!(keep_it_off), ladder, theme, keep_off);
            row.child(
                off.named(words::keep_off(device))
                    .small()
                    .kind(ButtonKind::Quiet),
            )
        })
}
