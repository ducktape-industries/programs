//! Sharing a screen in a call: your own screen's piece, sent while you share it and drawn over
//! the stage once a picture of it has come and while no one else's is, and the screen someone else
//! shares, drawn over it whole or as close as you look at it (`closer`), with what each one points
//! at (`pointing`) over either.
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::call::{Call, Piece};
use crate::look::{black, glass, white};
use crate::{Huddle, closer, people, pointing, words};

const SHARE: &str = "screen-share";

pub(crate) fn mark(view: &Huddle, side: Rems) -> Stateful<Div> {
    design::struck_icon(SHARE, is_on(view), side)
}

/// Your screen is on its way to the others. One only asked for is not: the system may still be asking
/// which to share, and there is nothing to stop yet.
pub(crate) fn is_on(view: &Huddle) -> bool {
    view.sharing && view.shared
}

pub(crate) fn yours_shown(view: &Huddle) -> bool {
    let someones = view.call.as_ref().and_then(Call::shown_screen);
    is_on(view) && view.screen_track().is_some() && someones.is_none()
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

pub(crate) fn yours(view: &Huddle, touch: bool, cx: &mut Context<Huddle>) -> Stateful<Div> {
    let points = (view.session.account).and_then(|me| pointing::over(view, me, touch, cx));
    div()
        .id("huddle-sharing-yours")
        .absolute()
        .top(px(0.))
        .left(px(0.))
        .size_full()
        .child(says(say!(youre_sharing_your_screen).into()))
        .children(points)
}

pub(crate) fn sets_you_aside(view: &Huddle) -> bool {
    view.call.as_ref().is_some_and(Call::looks_closer)
}

fn says(whose: SharedString) -> Div {
    div()
        .absolute()
        .left(design::space::SM)
        .top(design::space::SM)
        .px(design::space::XS)
        .bg(glass())
        .text_color(white())
        .text_type(design::text::SECONDARY)
        .child(whose)
}

pub(crate) fn shown(view: &Huddle, touch: bool, cx: &mut Context<Huddle>) -> Option<Stateful<Div>> {
    let call = view.call.as_ref()?;
    let who = call.shown_screen()?;
    let track = LiveTrack {
        room: call.id.clone(),
        name: huddle_contract::screen_track(who),
    };
    let name = words::screen_of(&view.name(who));
    let watched = call.screens.get(&who);
    let missing = watched.and_then(|watched| people::unseen(&watched.told));
    let said = match missing {
        Some(missing) => format!("{name} {missing}"),
        None => name.clone(),
    };
    let picture = remote_video(SharedString::from(format!("huddle-screen-{who}")), track)
        .object_fit(ObjectFit::Contain)
        .on_state(people::told(who, Piece::Screen, cx));
    let drawn = call.drawn_closer(who);
    let picture = match drawn {
        Some(lies) => (picture.absolute())
            .left(lies.origin.x)
            .top(lies.origin.y)
            .w(lies.size.width)
            .h(lies.size.height),
        None => picture.size_full(),
    };
    let in_the_way = drawn.is_some() & missing.is_none();
    let shared = div()
        .id("huddle-shared-screen")
        .relative()
        .size_full()
        .overflow_hidden()
        .bg(black())
        .role(Role::Group)
        .aria_label(name)
        .child(picture)
        .children((!in_the_way).then(|| says(said.into())))
        .children(pointing::over(view, who, touch, cx));
    Some(closer::hears_your_hands(
        shared,
        who,
        drawn.is_some(),
        touch,
        cx,
    ))
}
