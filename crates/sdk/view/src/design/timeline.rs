//! A timeline as forge's change and a task draw it: a line's head (the face, the name, what they
//! did and when), the body under the name, an event of one line, and the reply box that ends it.
use super::{Kind, Ladder, button, mono, quiet, size, space, text};
use crate::prelude::*;
use crate::{Div, FontWeight, Pixels, Stateful, TextField, Textarea};

pub const UNDER_NAME: Pixels = px(::design::height::AVATAR as f32 + ::design::spacing::SM as f32);

pub fn timeline_head(
    face: Div,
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
            face.border_1()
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
        .child(
            mono(when)
                .text_type(text::SECONDARY)
                .text_color(theme.muted),
        )
}

pub fn timeline_event(
    id: impl Into<ElementId>,
    face: Div,
    who: Option<String>,
    what: &str,
    when: impl Into<SharedString>,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .child(timeline_head(face, who, what, when, theme))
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
            Textarea::new(field, reply, say!(reply))
                .min_h(size::CONTROL)
                .flex_1()
                .px(space::SM)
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
                say!(send),
                ladder,
                theme,
                send,
            )
            .kind(Kind::Outline)
            .enabled(sendable && !reply.is_blank()),
        )
}
