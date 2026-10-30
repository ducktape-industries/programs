//! A photo message's picture opened whole over the chat: Back, the backdrop or its close button
//! shuts it.
use crate::files::Fetch;
use crate::history::Picture;
use crate::{Telegram, words};
use view::prelude::*;
use view::{Div, ObjectFit, Stateful};

const INSET: f32 = 16.;
const GAP: f32 = 8.;
const WHOLE: &str = "photo-whole";

pub(super) fn over(
    view: &Telegram,
    page: AnyElement,
    window: &Window,
    cx: &mut Context<Telegram>,
) -> AnyElement {
    let whole = view
        .shown_photo()
        .map(|picture| whole(view, picture, window, cx));
    let label = match whole {
        Some(_) => words::PHOTO_WORD,
        None => "",
    };
    let dismiss = cx.listener(|view: &mut Telegram, _: &(), _, cx| view.shrink(cx));
    modal_overlay("photo-overlay", label, page, whole)
        .flex()
        .items_center()
        .justify_center()
        .p(px(INSET))
        .backdrop(hsla(0., 0., 0., 0.55))
        .on_dismiss(dismiss)
        .into_any_element()
}

fn whole(
    view: &Telegram,
    picture: &Picture,
    window: &Window,
    cx: &mut Context<Telegram>,
) -> Stateful<Div> {
    let theme = *cx.global::<Theme>();
    let ladder = design::ladder(window.touch());
    let viewport = window.viewport_size();
    let (width, height): (f32, f32) = (viewport.width.into(), viewport.height.into());
    let bar = ladder.hit.0 * design::ROOT as f32 + GAP;
    let room = (width - 2. * INSET, height - 2. * INSET - bar);
    let natural = (picture.width.max(1) as u32, picture.height.max(1) as u32);
    let (width, height) = view::picture::fit(natural, room);
    let frame = div()
        .id(format!("{WHOLE}/image"))
        .w(px(width))
        .h(px(height))
        .flex_none()
        .bg(theme.surface_raised)
        .role(Role::Image)
        .aria_label(words::PHOTO_WORD);
    let frame = match view.picture(picture.id) {
        Some(Fetch::Ready(image)) => frame.child(
            img(image.clone())
                .size_full()
                .object_fit(ObjectFit::Contain),
        ),
        _ => frame,
    };
    let close = design::icon_button(
        format!("{WHOLE}/close"),
        design::icon("x", ladder.icon),
        words::CLOSE_PHOTO,
        &ladder,
        &theme,
        cx.listener(|view: &mut Telegram, _: &ClickEvent, _, cx| view.shrink(cx)),
    );
    div()
        .id(WHOLE)
        .flex()
        .flex_col()
        .items_end()
        .gap(px(GAP))
        .child(div().bg(theme.surface).child(close))
        .child(frame)
}
