//! A thread open below its message, drawn as Pages draws a block's discussion: an indented box
//! under its root, one grey with it, holding the side pane's body; its replies list as tall as it
//! is up to the height its reader left (`Chat::thread_cap`), with an edge dragged to resize it.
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
    let flat = chat.flat();
    let pane = crate::Pane::Thread(root);
    let body = match (flat, phone) {
        (true, true) => vec![super::phone::thread_replies(chat, root, cx, theme, ladder)],
        (true, false) => {
            let replies = super::timeline::list(chat, pane, px(0.), cx, theme, ladder);
            vec![replies.into_any_element()]
        }
        (false, true) => super::phone::thread_body(chat, room, root, cx, theme, ladder),
        (false, false) => super::side::body(chat, room, thread, cx, theme, ladder),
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
        div().w_full().flex().flex_col().children(replies),
    )
    .on_bounds(drawn);
    if flat {
        return Some(replies.into_any_element());
    }
    let boxed = div()
        .id(format!("chat-thread-below-{root}"))
        .w_full()
        .pl(space::XL)
        .flex()
        .flex_col()
        .bg(crate::threads_open::shade(true, theme).rest)
        .occlude()
        .role(Role::Group)
        .aria_label(words::THREAD)
        .child(replies)
        .children(body);
    let below = div()
        .pb(space::SM)
        .flex()
        .flex_col()
        .child(boxed)
        .child(edge(room.id.clone(), root, theme, cx));
    Some(below.into_any_element())
}

pub(crate) fn wrap(
    chat: &Chat,
    id: &str,
    root: AnyElement,
    thread: AnyElement,
    theme: &Theme,
) -> AnyElement {
    let shaded = !chat.flat();
    div()
        .id(format!("chat-message-{id}-unfolded"))
        .w_full()
        .flex()
        .flex_col()
        .when(shaded, |wrap| {
            wrap.rounded_md()
                .bg(crate::threads_open::shade(true, theme).rest)
        })
        .child(root)
        .child(thread)
        .into_any_element()
}

fn edge(room: String, root: u64, theme: &Theme, cx: &mut Context<Chat>) -> impl IntoElement {
    design::edge(
        format!("chat-thread-below-{root}-edge"),
        words::RESIZE_THREAD,
        None,
        theme,
        cx,
        move |chat: &mut Chat, dy| {
            let pane = chat.room_place().map_or(0., |room| room.height);
            chat.threads_open.drag(&room, root, dy, pane);
        },
    )
}
