//! The line over a thread's reply field: the work its messages link that is not finished, the one
//! waiting on the reader first, else the one that moved last; pressing its count unfolds the rest,
//! and pressing a line opens its work.
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::linked::Unfinished;
use crate::{Conversation, words};

pub(crate) fn foot(
    chat: &Conversation,
    root: u64,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if !chat.has_unfinished(root) {
        return None;
    }
    let (theme, ladder) = (*theme, *ladder);
    let foot = cx.part(id(root), move |chat, _, cx| {
        drawn(chat, root, cx, &theme, &ladder)
    });
    Some(foot.into_any_element())
}

fn id(root: u64) -> String {
    format!("chat-thread-{root}-foot")
}

fn drawn(
    chat: &Conversation,
    root: u64,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let works = chat.unfinished(root);
    let count = works.len();
    let is_unfolded = (chat.thread(root)).is_some_and(|thread| thread.links.unfolded);
    let unfolded = is_unfolded && count > 1;
    let shown = if unfolded { count } else { 1 };
    let mut fold = (count > 1).then(|| fold(root, count, unfolded, cx, theme, ladder));
    let rows: Vec<Div> = (works.iter().take(shown).enumerate())
        .map(|(index, work)| {
            div()
                .flex()
                .items_center()
                .gap(space::SM)
                .px(space::BLOCK)
                .child(opens(chat, root, index, work, cx, theme, ladder))
                .children(fold.take())
        })
        .collect();
    div()
        .id(id(root))
        .w_full()
        .flex_none()
        .flex()
        .flex_col()
        .when(!chat.hangs(crate::Pane::Thread(root)), |foot| {
            foot.border_t_1()
                .border_color(theme.border)
                .bg(theme.surface_raised)
        })
        .role(Role::Group)
        .aria_label(words::UNFINISHED)
        .children(rows)
}

fn opens(
    chat: &Conversation,
    root: u64,
    index: usize,
    work: &Unfinished,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let id = format!("chat-thread-{root}-foot-{index}");
    let title = chat.link_reads(&work.link);
    let link = work.link.clone();
    let open = cx.listener(move |chat: &mut Conversation, _: &ClickEvent, _, cx| {
        chat.open_in_pane(link.clone(), cx)
    });
    let line = working_view::line(id, &work.line, Some(&title), theme, ladder)
        .flex_1()
        .min_h(ladder.hit)
        .cursor_pointer();
    design::pressed_row(line, ladder)
        .role(Role::Button)
        .aria_label(format!("Open {title}, {}", work.line.words()))
        .focusable()
        .on_click(open)
}

fn fold(
    root: u64,
    count: usize,
    unfolded: bool,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let (said, name) = match unfolded {
        true => (count.to_string(), words::FOLD_UNFINISHED),
        false => (format!("+{}", count - 1), words::UNFOLD_UNFINISHED),
    };
    let toggle = cx.listener(move |chat: &mut Conversation, _: &ClickEvent, _, _| {
        let threads = chat.room.as_ref().map(|room| &room.threads);
        if let Some(mut thread) = threads.and_then(|threads| threads.get_mut(root)) {
            thread.links.unfolded = !unfolded;
        }
    });
    let fold = div()
        .id(format!("chat-thread-{root}-foot-fold"))
        .flex_none()
        .min_h(ladder.hit)
        .flex()
        .items_center()
        .gap(space::XXS)
        .cursor_pointer()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(said)
        .child(design::fold_mark(unfolded, ladder.icon_row).text_color(theme.muted));
    design::pressed(fold, ladder)
        .role(Role::Button)
        .aria_label(name)
        .focusable()
        .on_click(toggle)
}
