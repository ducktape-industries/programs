//! A thread open below its message, or alone where a frame's address names it: in a place with
//! threads its replies and reply field, set in to its root's words beside a line from the root's
//! face, or from the row's edge where words take the whole width (alone, that body bare); in a place
//! without them its replies as rows in the flow.
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, Stateful};

use super::columns::Columns;
use super::dropped::{keeps_the_pointer, lit};
use crate::composer::Target;
use crate::{Conversation, words};

const LINE: Pixels = px(2.);

pub(crate) fn thread(
    chat: &Conversation,
    root: u64,
    phone: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let room = chat.room.as_ref()?;
    let thread = room.threads.get(root)?;
    let boxed = chat.boxed_below_its_message(root);
    let pane = crate::Pane::Thread(root);
    let body = match (boxed, phone) {
        (false, true) => vec![super::phone::thread_replies(chat, root, cx, theme, ladder)],
        (false, false) => vec![in_flow(chat, pane, cx, theme, ladder)],
        (true, true) => super::phone::thread_body(chat, room, root, cx, theme, ladder),
        (true, false) => body(chat, room, &thread, cx, theme, ladder),
    };
    let mut body = body.into_iter();
    let replies = div().w_full().flex().flex_col().children(body.next());
    let id = format!("chat-thread-below-{root}-replies");
    if !boxed {
        return Some(replies.id(id).into_any_element());
    }
    let room_id = room.id.clone();
    let drawn = cx.listener(move |chat, bounds: &Bounds<Pixels>, _, _| {
        let top_to_foot = bounds.top().into()..bounds.bottom().into();
        chat.threads_open.drawn(&room_id, root, top_to_foot);
    });
    let replies = sensor(id, replies).on_bounds(drawn);
    let boxed = div()
        .id(format!("chat-thread-below-{root}"))
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .border_t_1()
        .border_color(theme.border)
        .bg(crate::threads_open::shade(true, theme).rest)
        .role(Role::Group)
        .aria_label(words::THREAD);
    let boxed = keeps_the_pointer(chat, boxed, pane, cx)
        .child(replies)
        .children(body)
        .children(lit(chat, pane, theme));
    let Columns {
        edge: inset,
        face,
        gap,
    } = Columns::of(chat, ladder);
    let under_the_face = div()
        .id(format!("chat-thread-below-{root}-line"))
        .absolute()
        .top_0()
        .bottom_0()
        .left(inset)
        .w(face)
        .flex()
        .justify_center()
        .child(line(theme));
    let hung = div()
        .id(format!("chat-thread-below-{root}-hung"))
        .relative()
        .w_full()
        .pl(face + gap)
        .when(chat.inline, |hung| hung.pr(chat.sides()))
        .flex()
        .flex_col()
        .child(under_the_face)
        .child(boxed)
        .when(chat.list_fit(pane).cap().is_some(), |hung| {
            hung.child(edge(room.id.clone(), root, theme, cx))
        });
    let below = div().w_full().pb(space::SM).child(hung);
    Some(below.into_any_element())
}

pub(super) fn under_the_replies(field: AnyElement, theme: &Theme) -> AnyElement {
    div()
        .border_t_1()
        .border_color(theme.border)
        .child(field)
        .into_any_element()
}

fn line(theme: &Theme) -> Div {
    div().w(LINE).bg(theme.border_strong)
}

pub(super) fn from_the_face(message: &str, face: AnyElement, theme: &Theme) -> Div {
    div()
        .w(super::message::FACE)
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
        .child(face)
        .child(down_the_row(message, theme).mt(space::XXS))
}

pub(super) fn down_the_row(message: &str, theme: &Theme) -> Stateful<Div> {
    line(theme)
        .id(format!("chat-message-{message}-line"))
        .flex_1()
        .mb(-space::HAIR)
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
    let Some(thread) = room.threads.get(root) else {
        return Vec::new();
    };
    match phone {
        true => super::phone::thread_body(chat, room, root, cx, theme, ladder),
        false => body(chat, room, &thread, cx, theme, ladder),
    }
}

pub(crate) fn wrap(id: &str, root: AnyElement, thread: AnyElement) -> AnyElement {
    div()
        .id(format!("chat-message-{id}-unfolded"))
        .w_full()
        .flex()
        .flex_col()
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
            let opens = chat.threads_open_at_most();
            chat.threads_open.drag((&room, root), dy, opens, pane);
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
    let list = super::timeline::list(pane, view::Rems(0.), cx, theme, ladder);
    let mut body = vec![list.into_any_element()];
    let reads_replies = thread_state.replies.is_loading() && !thread_state.has_no_replies();
    if reads_replies {
        let loading = div()
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .flex()
            .items_center()
            .gap(design::space::XS)
            .child("Reading replies")
            .child(view::design::spinner(
                "replies-spinner",
                "Reading replies",
                theme,
            ));
        body.push(loading.into_any_element());
    }
    if chat.inline {
        return body;
    }
    let target = Target::to(room, Some(thread_state.root));
    let field = match chat.write_gate() {
        Some(gate) => {
            let notice = super::room::write_gate(&gate, pane, cx, theme, ladder);
            super::room::over_what_is_written(chat, &target, notice, cx, theme, ladder)
        }
        None => div()
            .p(design::space::BLOCK)
            .child(super::room::composer(
                target,
                crate::words::REPLY_IN_THREAD,
                chat.session.connected,
                cx,
            ))
            .into_any_element(),
    };
    let foot = match super::strip::stands(chat) {
        true => super::strip::strip(chat, pane, cx, theme, ladder),
        false => super::foot::foot(chat, thread_state.root, cx, theme, ladder),
    };
    let foot = foot.map(|foot| super::full::in_column(chat, foot));
    if chat.boxed_below_its_message(thread_state.root) {
        let field = under_the_replies(field, theme);
        body.extend(foot);
        body.push(super::full::in_column(chat, field));
        return body;
    }
    let under = div()
        .flex_none()
        .scrolls(chat.list_of(pane))
        .children(foot)
        .child(super::full::in_column(chat, field));
    body.push(under.into_any_element());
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
    let whole = std::collections::BTreeMap::new();
    let (grid, active_id, cell, _) =
        super::timeline::grid(chat, pane, &replies, &whole, |_| {}, cx);
    let mut rows = Vec::with_capacity(count);
    for (at, reply) in replies.iter().enumerate() {
        let worn = crate::worn::worn(chat, pane, reply, cx);
        let shown = reply.clone();
        let heard = crate::heard::line(chat, pane, reply, Vec::new());
        let active = (active_id.as_ref() == Some(&reply.id)).then_some(cell);
        let of = (active, worn, heard);
        let body = super::message::card(chat, shown, pane, of, cx, theme, ladder);
        let row = super::message::row(chat, reply, pane, at, body, cx);
        let look = (theme, ladder);
        rows.push(crate::listing::edged(
            chat,
            pane,
            (at, at + 1 == count),
            &reply.id,
            row,
            cx,
            look,
        ));
    }
    let rows = grid.w_full().flex().flex_col().children(rows);
    div()
        .relative()
        .w_full()
        .child(rows)
        .children(crate::heard::told(chat, pane, cx))
        .into_any_element()
}
