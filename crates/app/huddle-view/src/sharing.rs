//! Sharing a screen in a call: your own screen's piece, sent while you share it and drawn over
//! the stage while no one else's is, and the screen someone else shares, drawn whole over it.
use view::prelude::*;
use view::{Div, Stateful};

use crate::Huddle;
use crate::look::{black, glass, white};
use crate::words;

pub(crate) const SHARE: &str = "screen-share";
pub(crate) const SHARE_OFF: &str = "screen-share-off";

pub(crate) fn glyph(view: &Huddle) -> &'static str {
    match view.sharing {
        true => SHARE_OFF,
        false => SHARE,
    }
}

pub(crate) fn yours_shown(view: &Huddle) -> bool {
    view.sharing && view.screen_track().is_some() && shown(view).is_none()
}

pub(crate) fn own_screen(view: &Huddle, cx: &mut Context<Huddle>) -> Option<view::Screen> {
    let track = view.screen_track().filter(|_| view.sharing)?;
    let sound = view.sound_track()?;
    let heard =
        cx.listener(|view: &mut Huddle, state: &MediaState, _, cx| view.heard_sharing(state, cx));
    let piece = screen("huddle-own-screen")
        .publish(track)
        .audio(sound)
        .on_state(heard)
        .absolute();
    let piece = match yours_shown(view) {
        true => piece.top(px(0.)).left(px(0.)).size_full().bg(black()),
        false => piece.size(px(0.)),
    };
    Some(piece)
}

pub(crate) fn yours() -> Stateful<Div> {
    div()
        .id("huddle-sharing-yours")
        .absolute()
        .left(design::space::SM)
        .top(design::space::SM)
        .px(design::space::XS)
        .bg(glass())
        .text_color(white())
        .text_size(design::text::CAPTION)
        .child(words::SHARING_YOURS)
}

pub(crate) fn shown(view: &Huddle) -> Option<Stateful<Div>> {
    let call = view.call.as_ref()?;
    let who = call.shown_screen()?;
    let track = LiveTrack {
        room: call.id.clone(),
        name: huddle_contract::screen_track(who),
    };
    let name = words::screen_of(&view.name(who));
    let picture = remote_video(SharedString::from(format!("huddle-screen-{who}")), track)
        .object_fit(ObjectFit::Contain)
        .size_full();
    let label = div()
        .absolute()
        .left(design::space::SM)
        .top(design::space::SM)
        .px(design::space::XS)
        .bg(glass())
        .text_color(white())
        .text_size(design::text::CAPTION)
        .child(name.clone());
    let shared = div()
        .id("huddle-shared-screen")
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(black())
        .role(Role::Group)
        .aria_label(name)
        .child(picture)
        .child(label);
    Some(shared)
}
