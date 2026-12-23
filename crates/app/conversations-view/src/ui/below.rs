//! A thread open below its message, or alone where a frame's address names it: in a place with
//! threads an indented box under its root holding its replies and reply field (alone, that body
//! bare); in a place without them its replies, drawn as rows in the conversation's own flow.
use view::design::{Ladder, space};
use view::prelude::*;

use crate::{Conversation, words};

pub(crate) fn thread(
    chat: &Conversation,
    root: u64,
    phone: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let room = chat.room.as_ref()?;
    let thread = room.threads.get(&root)?;
    let boxed = chat.boxed_below_its_message(root);
    let pane = crate::Pane::Thread(root);
    let body = match (boxed, phone) {
        (false, true) => vec![super::phone::thread_replies(chat, root, cx, theme, ladder)],
        (false, false) => vec![in_flow(chat, pane, cx, theme, ladder)],
        (true, true) => super::phone::thread_body(chat, room, root, cx, theme, ladder),
        (true, false) => body(chat, room, thread, cx, theme, ladder),
    };
    let mut body = body.into_iter();
    let replies = div().w_full().flex().flex_col().children(body.next());
    let id = format!("chat-thread-below-{root}-replies");
    if !boxed {
        return Some(replies.id(id).into_any_element());
    }
    let replies_settled = thread.replies.ready().is_some() && thread.paging.is_none();
    let room_id = room.id.clone();
    let drawn = cx.listener(move |chat, bounds: &Bounds<Pixels>, _, _| {
        let height = f32::from(bounds.size.height);
        chat.threads_open
            .drawn(&room_id, root, height, replies_settled);
    });
    let replies = sensor(id, replies).on_bounds(drawn);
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
        .when(chat.list_fit(pane).cap().is_some(), |below| {
            below.child(edge(room.id.clone(), root, theme, cx))
        });
    Some(below.into_any_element())
}

pub(crate) fn alone(
    chat: &Conversation,
    room: &crate::Room,
    root: u64,
    phone: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let Some(thread) = room.threads.get(&root) else {
        return Vec::new();
    };
    match phone {
        true => super::phone::thread_body(chat, room, root, cx, theme, ladder),
        false => body(chat, room, thread, cx, theme, ladder),
    }
}

pub(crate) fn wrap(
    chat: &Conversation,
    seq: u64,
    id: &str,
    root: AnyElement,
    thread: AnyElement,
    theme: &Theme,
) -> AnyElement {
    let shaded = chat.boxed_below_its_message(seq);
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

fn edge(
    room: String,
    root: u64,
    theme: &Theme,
    cx: &mut Context<Conversation>,
) -> impl IntoElement {
    design::edge(
        format!("chat-thread-below-{root}-edge"),
        words::RESIZE_THREAD,
        |_: &Conversation, _| None,
        theme,
        cx,
        move |chat: &mut Conversation, dy, size| {
            let pane = size.height.into();
            chat.threads_open.drag(&room, root, dy, pane);
        },
    )
}

fn body(
    chat: &Conversation,
    room: &crate::Room,
    thread_state: &crate::Thread,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let pane = crate::Pane::Thread(thread_state.root);
    let list = super::timeline::list(chat, pane, px(0.), cx, theme, ladder);
    let mut body = vec![list.into_any_element()];
    if thread_state.replies.is_loading() {
        let loading = div()
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .flex()
            .items_center()
            .gap(design::space::XS)
            .child("Loading replies")
            .child(view::design::spinner(
                "replies-spinner",
                "Loading replies",
                theme,
            ));
        body.push(loading.into_any_element());
    }
    if chat.inline_post().is_some() {
        return body;
    }
    let field = match chat.write_gate() {
        Some(gate) => {
            let failure = chat.key_failure().to_owned();
            super::room::write_gate(gate, &failure, pane, cx, theme, ladder).into_any_element()
        }
        None => {
            let target = crate::composer::Target::Post {
                channel: room.id.clone(),
                thread: Some(thread_state.root),
            };
            div()
                .p(design::space::BLOCK)
                .child(super::room::composer(
                    chat,
                    target,
                    crate::words::REPLY_IN_THREAD,
                    chat.session.connected && !thread_state.replies.is_loading(),
                    cx,
                ))
                .into_any_element()
        }
    };
    body.extend(super::foot::foot(
        chat,
        thread_state.root,
        cx,
        theme,
        ladder,
    ));
    body.push(field);
    body
}

fn in_flow(
    chat: &Conversation,
    pane: crate::Pane,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let replies = chat.messages(pane);
    let count = replies.len();
    let mut rows = Vec::with_capacity(count);
    for (at, reply) in replies.iter().enumerate() {
        let worn = crate::worn::worn(chat, pane, reply, cx);
        let shown = reply.clone();
        let (body, _) = super::message::card(chat, shown, pane, (None, worn), cx, theme, ladder);
        let set = (at + 1, count);
        rows.push(super::message::row(chat, reply, pane, set, body, cx));
    }
    div()
        .w_full()
        .flex()
        .flex_col()
        .children(rows)
        .into_any_element()
}
