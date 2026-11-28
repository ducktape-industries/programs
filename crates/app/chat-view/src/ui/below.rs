//! A thread open below its message, drawn as Pages draws a block's discussion: a box under its
//! root holding the side pane's body; its replies as tall as they are up to the height its reader
//! left them, scrolled inside, with an edge dragged to make them taller or shorter.
use view::FontWeight;
use view::design::{Ladder, space};
use view::prelude::*;

use crate::{Chat, words};

pub(crate) fn thread(
    chat: &Chat,
    root: u64,
    phone: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let room = chat.room.as_ref()?;
    let thread = room.threads.get(&root)?;
    let pane = chat.layout.pane.as_ref().map_or(0., |pane| pane.height);
    let tallest = chat.threads_open.tallest(&room.id, root, pane);
    let collapse = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.toggle_thread(root, cx));
    let huddle = cx.listener(move |chat, _: &ClickEvent, _, cx| chat.open_huddle(Some(root), cx));
    let huddle_label = crate::huddles::label(chat.huddles.threads.get(&root));
    let head = div()
        .id(format!("chat-thread-below-{root}-head"))
        .px(space::MD)
        .py(space::SM)
        .flex()
        .items_center()
        .gap(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .id(format!("chat-thread-below-{root}-title"))
                .flex_1()
                .font_weight(FontWeight::MEDIUM)
                .role(Role::Heading)
                .aria_level(3)
                .child(words::THREAD),
        )
        .child(super::button(
            format!("chat-thread-below-{root}-huddle"),
            huddle_label,
            ladder,
            theme,
            huddle,
        ))
        .child(super::button(
            format!("chat-thread-below-{root}-close"),
            words::COLLAPSE_THREAD,
            ladder,
            theme,
            collapse,
        ));
    let body = match phone {
        true => super::phone::thread_body(chat, room, root, cx, theme, ladder),
        false => super::side::body(chat, room, thread, cx, theme, ladder),
    };
    let mut body = body.into_iter();
    let replies = body.next();
    let replies_settled = thread.replies.ready().is_some() && thread.paging.is_none();
    let id = room.id.clone();
    let drawn = cx.listener(move |chat, bounds: &Bounds<Pixels>, _, _| {
        let height = f32::from(bounds.size.height);
        chat.threads_open.drawn(&id, root, height, replies_settled);
    });
    let replies = sensor(
        format!("chat-thread-below-{root}-replies"),
        div()
            .w_full()
            .max_h(px(tallest))
            .flex()
            .flex_col()
            .children(replies),
    )
    .on_bounds(drawn);
    let boxed = div()
        .id(format!("chat-thread-below-{root}"))
        .w_full()
        .flex()
        .flex_col()
        .bg(theme.surface_raised)
        .border_1()
        .border_color(theme.border)
        .rounded_md()
        .occlude()
        .role(Role::Group)
        .aria_label(words::THREAD)
        .child(head)
        .child(replies)
        .children(body);
    let below = div()
        .px_4()
        .pb(space::SM)
        .flex()
        .flex_col()
        .child(boxed)
        .child(edge(room.id.clone(), root, theme, cx));
    Some(below.into_any_element())
}

fn edge(room: String, root: u64, theme: &Theme, cx: &mut Context<Chat>) -> impl IntoElement {
    design::edge(
        format!("chat-thread-below-{root}-edge"),
        words::RESIZE_THREAD,
        theme,
        cx,
        move |chat: &mut Chat, dy| {
            let pane = chat.layout.pane.as_ref().map_or(0., |pane| pane.height);
            chat.threads_open.drag(&room, root, dy, pane);
        },
    )
}
