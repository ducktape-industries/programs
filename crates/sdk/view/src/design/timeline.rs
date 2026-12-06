//! A timeline as forge's change and a task draw it: a line's head (the avatar, the name, what they
//! did and when), the body under the name, an event of one line, and the reply box that ends it.
use std::sync::Arc;

use super::{Kind, Ladder, avatar_with, button, mono, quiet, size, space, text};
use crate::prelude::*;
use crate::{Div, FontWeight, Image, Pixels, Stateful, TextField, Textarea};

pub const UNDER_NAME: Pixels = px(::design::height::AVATAR as f32 + ::design::spacing::SM as f32);

pub fn timeline_head(
    avatar: &str,
    picture: Option<Arc<Image>>,
    who: Option<String>,
    what: &str,
    when: impl Into<SharedString>,
    theme: &Theme,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(
            avatar_with(avatar, picture, size::AVATAR, theme)
                .border_1()
                .border_color(theme.border)
                .font_weight(FontWeight::SEMIBOLD),
        )
        .children(who.map(|who| div().font_weight(FontWeight::MEDIUM).child(who)))
        .child(
            div()
                .flex_1()
                .min_w(px(0.))
                .child(quiet(what.to_owned(), theme)),
        )
        .child(mono(when).text_size(text::CAPTION).text_color(theme.faint))
}

pub fn timeline_event(
    id: impl Into<ElementId>,
    who: Option<String>,
    picture: Option<Arc<Image>>,
    what: &str,
    when: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    let avatar = who.clone().unwrap_or_default();
    div()
        .id(id)
        .child(timeline_head(&avatar, picture, who, what, when, theme))
}

pub fn timeline_body(body: impl IntoElement) -> Div {
    div().pl(UNDER_NAME).child(body)
}

pub fn reply_box(
    id: &str,
    reply: &TextField,
    placeholder: &'static str,
    sendable: bool,
    ladder: &Ladder,
    theme: &Theme,
    send: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let field = ElementId::Name(format!("{id}-reply").into());
    div()
        .id(ElementId::Name(format!("{id}-composer").into()))
        .flex()
        .gap(space::SM)
        .items_start()
        .pt(space::SM)
        .border_t_1()
        .border_color(theme.border)
        .child(
            Textarea::new(field, reply, "Reply")
                .min_h(size::CONTROL)
                .flex_1()
                .px_2()
                .py(space::XS)
                .border_1()
                .border_color(theme.border_strong)
                .bg(theme.background)
                .text_color(theme.foreground)
                .placeholder(placeholder),
        )
        .child(
            button(
                ElementId::Name(format!("{id}-reply-send").into()),
                "Send",
                ladder,
                theme,
                send,
            )
            .kind(Kind::Outline)
            .enabled(sendable && !reply.is_blank()),
        )
}
