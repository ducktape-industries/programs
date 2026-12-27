//! A thread open below its message, or alone where a frame's address names it. In a place with threads
//! what is said in it is comments on its root: a label under the root says how many, and beside a line
//! from the root's face, or from the row's edge where words take the whole width, stand the replies,
//! each in a bubble, and the reply field, set in to where the root's words begin. Alone, the same body
//! stands bare. In a place without threads the replies are rows in the flow.
use view::design::{Ladder, bar_room, space};
use view::prelude::*;
use view::{Div, FontWeight, Rems, Stateful};

use super::columns::{Columns, Head};
use super::dropped::{keeps_the_pointer, lit};
use super::full;
use crate::composer::Target;
use crate::markup::Part;
use crate::message::ChatMessage;
use crate::threads_open::{KEPT_OF_THE_REPLIES, ListFit, box_tallest};
use crate::ui::reply_mark::ThreadButton;
use crate::{Conversation, Pane, words};

const LINE: Pixels = px(2.);

/// The room over a bubble that goes on under the name above it.
const BETWEEN_BUBBLES: Rems = space::XXS;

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
    let pane = Pane::Thread(root);
    let hangs = chat.hangs(pane);
    let body = match (hangs, phone) {
        (false, true) => vec![super::phone::thread_replies(chat, root, cx, theme, ladder)],
        (false, false) => vec![in_flow(chat, pane, cx, theme, ladder)],
        (true, true) => super::phone::thread_body(chat, room, root, cx, theme, ladder),
        (true, false) => body(chat, room, &thread, cx, theme, ladder),
    };
    let mut body = body.into_iter();
    let replies = div().w_full().flex().flex_col().children(body.next());
    let id = format!("chat-thread-below-{root}-replies");
    if !hangs {
        return Some(replies.id(id).into_any_element());
    }
    let fit = chat.list_fit(pane);
    let shrinks = fit == ListFit::Boxed;
    let room_id = room.id.clone();
    let drawn = cx.listener(move |chat, bounds: &Bounds<Pixels>, _, _| {
        let top_to_foot = bounds.top().into()..bounds.bottom().into();
        chat.threads_open.drawn(&room_id, root, top_to_foot);
    });
    let replies = replies.when(shrinks, |replies| {
        replies.flex_initial().min_h(px(0.)).overflow_hidden()
    });
    let replies = sensor(id, replies)
        .on_bounds(drawn)
        .flex()
        .flex_col()
        .when(shrinks, |replies| {
            replies
                .flex_initial()
                .min_h(KEPT_OF_THE_REPLIES)
                .mr(-bar_room(ladder.touch))
        });
    let room_id = room.id.clone();
    let drawn = cx.listener(move |chat, bounds: &Bounds<Pixels>, _, _| {
        let tall = bounds.size.height.into();
        chat.threads_open.drawn_under(&room_id, root, tall);
    });
    let under = div().w_full().flex().flex_col().children(body);
    let under = sensor(format!("chat-thread-below-{root}-under"), under)
        .on_bounds(drawn)
        .flex_none()
        .when(shrinks, |under| under.mr(-bar_room(ladder.touch)));
    let comments = div()
        .id(format!("chat-thread-below-{root}"))
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .role(Role::Group)
        .aria_label(words::THREAD);
    let comments = keeps_the_pointer(chat, comments, pane, cx)
        .child(replies)
        .child(under)
        .children(lit(chat, pane, theme));
    let comments = match shrinks {
        true => fitted(comments.overflow_y_scroll(), |size, style| {
            style.max_h(box_tallest(size.height))
        })
        .into_any_element(),
        false => comments.into_any_element(),
    };
    let columns = Columns::of(chat, Pane::Timeline, ladder);
    let under_the_face = div()
        .id(format!("chat-thread-below-{root}-line"))
        .absolute()
        .top_0()
        .bottom_0()
        .left(columns.edge)
        .w(columns.face)
        .flex()
        .justify_center()
        .child(line(theme));
    let hung = div()
        .id(format!("chat-thread-below-{root}-hung"))
        .relative()
        .w_full()
        .pl(columns.set_in())
        .when(chat.inline, |hung| hung.pr(chat.sides()))
        .flex()
        .flex_col()
        .child(under_the_face)
        .child(comments)
        .when(fit.has_an_edge(), |hung| {
            let edge = edge(room.id.clone(), root, theme, cx);
            hung.child(div().pl(faces_begin(chat, pane, ladder)).child(edge))
        });
    let below = div().w_full().pb(space::BLOCK).child(hung);
    Some(below.into_any_element())
}

/// What stands under a root whose thread is open below it, over the replies and in line with them: how
/// many comments these are, and that a press on it hides them.
pub(super) fn label(
    chat: &Conversation,
    (root, thread): (u64, ThreadButton),
    who_answers: Option<Stateful<Div>>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let replies = Pane::Thread(root);
    let columns = Columns::of(chat, Pane::Timeline, ladder);
    let their_faces = columns.set_in() + faces_begin(chat, replies, ladder);
    let its_words = full::edge_or(chat, Pane::Timeline, columns.words());
    let gap = match chat.full_width {
        true => space::SM,
        false => space::MD,
    };
    let icon = design::icon("message-square", ladder.icon_row).text_color(theme.foreground);
    div()
        .relative()
        .w_full()
        .pl(their_faces - its_words)
        .flex()
        .items_center()
        .gap(gap)
        .text_type(ladder.secondary)
        .child(
            div()
                .w(Head::of(chat, replies, ladder).face.side)
                .flex_none()
                .flex()
                .justify_center()
                .child(icon),
        )
        .child(thread.said.font_weight(FontWeight::MEDIUM))
        .children(thread.unread.dot(theme))
        .children(who_answers)
        .child(div().flex_1())
        .child(div().text_color(theme.muted).child(words::HIDE))
}

/// Where the faces of a pane's messages begin. What lies across a hung thread begins there too: from
/// the line it would read as a branch.
fn faces_begin(chat: &Conversation, pane: Pane, ladder: &Ladder) -> Rems {
    full::edge_or(chat, pane, Columns::of(chat, pane, ladder).edge)
}

fn stands_in_bubbles(chat: &Conversation, pane: Pane) -> bool {
    chat.hangs(pane) && !chat.full_width
}

/// What a message says. A reply hung below its message says it in one bubble, as wide as its words and
/// what stands among them, and what is told of the reply, over or after them, stands bare. Where words
/// take the whole width a ground is the reader's own words, so there nobody else's are in one.
pub(super) fn said(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    said: Vec<(Part, AnyElement)>,
    theme: &Theme,
) -> Vec<AnyElement> {
    let between = full::between(chat, message);
    if !stands_in_bubbles(chat, pane) {
        return vec![full::parts(said, between).into_any_element()];
    }
    let mut runs: Vec<(bool, Vec<AnyElement>)> = Vec::new();
    for (part, piece) in said {
        let is_words = part == Part::Words;
        match runs.last_mut() {
            Some((last, run)) if *last == is_words => run.push(piece),
            _ => runs.push((is_words, vec![piece])),
        }
    }
    let id = format!("chat-message-{}-bubble", message.id);
    (runs.into_iter())
        .map(|(is_words, run)| match is_words {
            true => (div().w_full().flex()).child(full::boxed(id.clone(), run, theme)),
            false => (div().w_full().flex().flex_col().gap(between)).children(run),
        })
        .map(IntoElement::into_any_element)
        .collect()
}

/// The room over a message that goes on under the name above it, where it stands in a bubble.
pub(super) fn over_a_bubble(chat: &Conversation, pane: Pane) -> Rems {
    match stands_in_bubbles(chat, pane) {
        true => BETWEEN_BUBBLES,
        false => Rems(0.),
    }
}

/// A mark in the gutter beside a message's first line, which a bubble sets lower.
pub(super) fn beside_the_words(chat: &Conversation, pane: Pane, mark: AnyElement) -> AnyElement {
    match stands_in_bubbles(chat, pane) {
        true => div().pt(full::IN_A_BOX).child(mark).into_any_element(),
        false => mark,
    }
}

/// A day that begins among the replies, said over the words it begins: a rule across would read as
/// the room's own.
pub(super) fn day(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    day: String,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let beside_the_face = Columns::of(chat, pane, ladder).words();
    div()
        .id(format!("chat-day-{}", message.id))
        .pl(full::edge_or(chat, pane, beside_the_face))
        .pt(space::SM)
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(day)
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

/// A root over the thread open below it: a wheel that goes up over the replies brings the root into
/// sight before it moves them.
pub(crate) fn wrap(
    chat: &Conversation,
    root: &ChatMessage,
    row: AnyElement,
    thread: AnyElement,
) -> AnyElement {
    div()
        .id(format!("chat-message-{}-unfolded", root.id))
        .w_full()
        .flex()
        .flex_col()
        .leads(chat.list_of(Pane::Thread(root.seq)))
        .child(row)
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
            let fit = chat.list_fit(Pane::Thread(root));
            chat.threads_open.drag((&room, root), dy, fit, pane);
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
    let pane = Pane::Thread(thread_state.root);
    let list = super::timeline::list(pane, Rems(0.), cx, theme, ladder);
    let mut body = vec![list.into_any_element()];
    if chat.hangs(pane) {
        let (theme, ladder) = (*theme, *ladder);
        let edited = cx.part("edited", move |chat, _, cx| {
            super::timeline::edited(chat, pane, Rems(0.), cx, &theme, &ladder)
        });
        body.push(edited.into_any_element());
    }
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
            .child(says!("Reading replies", "답글을 불러오는 중"))
            .child(view::design::spinner(
                "replies-spinner",
                says!("Reading replies", "답글을 불러오는 중"),
                theme,
            ));
        body.push(loading.into_any_element());
    }
    if chat.inline {
        return body;
    }
    let target = Target::to(room, Some(thread_state.root));
    let written_in = match chat.hangs(pane) && chat.full_width {
        true => full::inset(div(), chat, pane),
        false => div().px(space::BLOCK),
    };
    let field = match chat.write_gate() {
        Some(gate) => {
            let notice = super::room::write_gate(&gate, pane, cx, theme, ladder);
            super::room::over_what_is_written(chat, &target, notice, cx, theme, ladder)
        }
        None => written_in
            .py(space::BLOCK)
            .child(super::room::composer(
                target,
                &crate::words::REPLY_IN_THREAD,
                chat.session.connected,
                cx,
            ))
            .into_any_element(),
    };
    let foot = match super::strip::stands(chat) {
        true => super::strip::strip(chat, pane, cx, theme, ladder),
        false => super::foot::foot(chat, thread_state.root, cx, theme, ladder),
    };
    let foot = foot.map(|foot| full::in_column(chat, foot));
    let field = full::in_column(chat, field);
    if chat.hangs(pane) {
        body.extend(foot);
        body.push(field);
        return body;
    }
    let under = full::beside_the_bar(chat, pane, ladder)
        .flex_none()
        .scrolls(chat.list_of(pane))
        .children(foot)
        .child(field);
    body.push(under.into_any_element());
    body
}

fn in_flow(
    chat: &Conversation,
    pane: Pane,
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
