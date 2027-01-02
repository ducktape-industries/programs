//! What both designs draw alike, once. Over the camera's picture the
//! picture is the ground, so what sits on it is dark glass with white
//! words, not the theme's; the glyphs both trees draw for the same thing;
//! the glyph a device's trouble shows; and your face while the camera is
//! off. The desktop's tree (`ui`) and the phone's (`ui::phone`) both read
//! these; neither draws them its own way.
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::Huddle;
use crate::words::Device;

// the glyphs both trees draw, by the Lucide names `design::icon` draws
pub(crate) const MIC: &str = "mic";
pub(crate) const MIC_OFF: &str = "mic-off";
pub(crate) const VIDEO: &str = "video";
pub(crate) const VIDEO_OFF: &str = "video-off";
pub(crate) const SPEAKER: &str = "volume-2";
pub(crate) const HEADPHONES: &str = "headphones";
pub(crate) const SPEAKING: &str = "audio-lines";
pub(crate) const ALERT: &str = "circle-alert";
pub(crate) const PLAY: &str = "play";
pub(crate) const STOP: &str = "square";
pub(crate) const LEAVE: &str = "phone-off";
pub(crate) const CHECK: &str = "check";
const CAMERA_OFF: &str = "camera-off";
const NETWORK: &str = "wifi-off";
pub(crate) const NOTE: &str = "info";
pub(crate) const CLOSE: &str = "x";
const PERSON: &str = "user-round";

/// How big the person's glyph is in their face, of the face's side.
const FACE_GLYPH: f32 = 0.4;

/// The room's line's glyph: a note on the call while the line says it,
/// else the network's.
pub(crate) fn line_glyph(view: &Huddle) -> &'static str {
    match view.noting() {
        true => NOTE,
        false => NETWORK,
    }
}

/// The close at the end of the room's line while it says a note.
pub(crate) fn close_note(glyph: Rems, cx: &mut Context<Huddle>) -> Stateful<Div> {
    div()
        .id("huddle-note-close")
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .role(Role::Button)
        .aria_label(say!(close))
        .focusable()
        .on_click(cx.listener(|view: &mut Huddle, _: &ClickEvent, _, cx| view.close_note(cx)))
        .child(design::icon(CLOSE, glyph))
}

/// `close`, with which the note goes by itself once it was read.
pub(crate) fn once_read(
    view: &Huddle,
    close: Stateful<Div>,
    cx: &mut Context<Huddle>,
) -> AnyElement {
    let Some(note) = view.note_to_read() else {
        return close.into_any_element();
    };
    let goes = cx.listener(|view: &mut Huddle, _: &(), _, cx| view.close_note(cx));
    design::goes_once_read(note, close, goes).into_any_element()
}

/// The glass over the picture.
pub(crate) fn glass() -> Hsla {
    hsla(0., 0., 0., 0.55)
}

/// The words and glyphs on the glass.
pub(crate) fn white() -> Hsla {
    hsla(0., 0., 1., 1.)
}

/// The ground under a picture not drawn yet.
pub(crate) fn black() -> Hsla {
    hsla(0., 0., 0., 1.)
}

fn is_picture_seen(view: &Huddle) -> bool {
    view.camera_placed() && !view.camera_opening()
}

pub(crate) fn picture_ground(view: &Huddle, theme: &Theme) -> Hsla {
    match is_picture_seen(view) {
        true => black(),
        false => theme.surface_raised,
    }
}

/// Your thumbnail lies over another person's picture. With no picture in either, both are one grey,
/// and only its edge tells them apart.
pub(crate) fn thumbnail(view: &Huddle, you: Stateful<Div>, theme: &Theme) -> Stateful<Div> {
    let edge = match is_picture_seen(view) {
        true => white().opacity(0.25),
        false => theme.border_strong,
    };
    you.occlude().border_1().border_color(edge)
}

/// The muted mark on the glass: the dark theme's danger, legible on black
/// in either theme.
pub(crate) fn muted_mark() -> Hsla {
    Theme::dark().danger
}

/// Your thumbnail has no room for the chip: the muted mark alone stands in its corner, `glyph` large.
pub(crate) fn thumbnail_muted(glyph: Rems, theme: &Theme) -> Stateful<Div> {
    div()
        .id("huddle-thumbnail-muted")
        .absolute()
        .left_0()
        .bottom_0()
        .p(px(3.))
        .flex()
        .bg(theme.danger)
        .text_color(theme.ink_on(theme.danger))
        .role(Role::Image)
        .aria_label(say!(muted))
        .child(design::icon(MIC_OFF, glyph))
}

/// What the ids of `device`'s fixes begin with, in both designs
/// (`huddle-camera-retry`, `huddle-microphone-settings`).
pub(crate) fn fixes_id(device: Device) -> &'static str {
    match device {
        Device::Camera => "huddle-camera",
        Device::Microphone => "huddle-microphone",
    }
}

/// The control that tries `device` again, in both designs.
pub(crate) fn retry_id(device: Device) -> &'static str {
    match device {
        Device::Camera => "huddle-camera-retry",
        Device::Microphone => "huddle-microphone-retry",
    }
}

/// `words` of why `device` is in trouble. While it is tried again that may be over, so they only keep
/// their room, and that it is tried stands in it.
pub(crate) fn why(view: &Huddle, device: Device, words: impl Into<SharedString>) -> Div {
    let words = div().child(words.into());
    if !view.is_tried_again(device) {
        return words;
    }
    let tried = div()
        .absolute()
        .inset_0()
        .whitespace_nowrap()
        .child(say!(trying_again));
    div().relative().child(words.invisible()).child(tried)
}

/// The glyph `device`'s trouble shows.
pub(crate) fn trouble_glyph(device: Device, status: &MediaStatus) -> &'static str {
    match (status, device) {
        (MediaStatus::NoDevice | MediaStatus::Gone, Device::Camera) => CAMERA_OFF,
        (MediaStatus::Busy, Device::Camera) => VIDEO_OFF,
        (MediaStatus::NoDevice | MediaStatus::Gone | MediaStatus::Busy, Device::Microphone) => {
            MIC_OFF
        }
        _ => ALERT,
    }
}

pub(crate) fn face(side: Pixels, theme: &Theme) -> Div {
    let glyph = px((f32::from(side) * FACE_GLYPH).round());
    div()
        .size(side)
        .flex_none()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .text_color(theme.muted)
        .child(design::icon(PERSON, design::of_px(glyph)))
}

pub(crate) fn middle(face: impl IntoElement) -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(design::space::SM)
        .child(face)
}
