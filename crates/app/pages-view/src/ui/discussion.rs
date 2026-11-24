//! A page's discussion beside it as a chat room: the page's own notes and each discussed block's
//! thread in one timeline, oldest first and kept at its newest, over the field; a block's thread
//! opens in its place, its block above its notes, with Back to the page's.
use pages::{BlockId, Threaded};
use view::design::{self, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::talk::{self, Message};
use crate::comments::Entry;
use crate::{Cx, Kit, Pages, Side, words};

pub(crate) fn panel(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    let open = view.talk.on.filter(|block| *block != pages::TITLE);
    let (head, body) = match open {
        Some(block) => (thread_head(view, block, cx, k), thread(view, block, cx, k)),
        None => (page_head(cx, k), timeline(view, cx, k)),
    };
    div()
        .id("pages-discussion")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head)
        .child(body)
}

fn head(k: &Kit) -> Div {
    div()
        .px(space::MD)
        .py(space::SM)
        .flex()
        .items_center()
        .gap(space::SM)
        .border_b_1()
        .border_color(k.theme.border)
}

fn title(words: &'static str) -> Div {
    div().flex_1().font_weight(FontWeight::MEDIUM).child(words)
}

fn page_head(cx: Cx, k: &Kit) -> Div {
    let close =
        cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_side(Side::Discussion, cx));
    head(k)
        .child(title(words::DISCUSSION))
        .when(!k.ladder.touch, |head| {
            head.child(design::icon_button(
                "pages-discussion-close",
                design::icon("x", k.ladder.icon_row),
                words::CLOSE,
                &k.ladder,
                &k.theme,
                close,
            ))
        })
}

fn thread_head(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> Div {
    let back = cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| {
        view.open_comments(pages::TITLE, window, cx)
    });
    head(k)
        .child(design::icon_button(
            "pages-discussion-back",
            design::icon("chevron-left", k.ladder.icon_row),
            words::TO_PAGE,
            &k.ladder,
            &k.theme,
            back,
        ))
        .child(title(words::THREAD))
        .children(talk::tools(view, block, cx, k))
}

fn timeline(view: &Pages, cx: Cx, k: &Kit) -> Div {
    let entries = view.timeline();
    let keys: Vec<String> = entries.iter().map(Entry::key).collect();
    let state = view.talk.feed.rows(&keys);
    let mut rows: Vec<Option<AnyElement>> = (entries.iter().zip(&keys))
        .map(|(entry, key)| Some(row(view, entry, key, cx, k)))
        .collect();
    let feed = match rows.is_empty() {
        true => div()
            .flex_1()
            .p(space::MD)
            .child(design::quiet(words::NOTHING_SAID, &k.theme))
            .into_any_element(),
        false => list("pages-discussion-feed", state, move |at, _, _| {
            (rows.get_mut(at).and_then(Option::take)).unwrap_or_else(|| div().into_any_element())
        })
        .flex_1()
        .into_any_element(),
    };
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(feed)
        .children(talk::refused(view, k))
        .child(talk::draft(view, cx, k))
}

fn row(view: &Pages, entry: &Entry, key: &str, cx: Cx, k: &Kit) -> AnyElement {
    let said = match entry {
        Entry::Note(_, note) => {
            talk::message(view, Message::of(key.to_owned(), note), None, None, k)
        }
        Entry::Thread(threaded) => thread_message(view, key, threaded, cx, k),
        Entry::Sending(pending) => {
            let sending = Message {
                key: key.to_owned(),
                by: view.me.unwrap_or_default(),
                height: None,
                text: &pending.text,
                marks: &pending.marks,
            };
            talk::message(view, sending, None, None, k).opacity(0.6)
        }
    };
    div()
        .id(ElementId::Name(key.to_owned().into()))
        .px(space::MD)
        .py(space::SM)
        .child(said)
        .into_any_element()
}

fn thread_message(view: &Pages, key: &str, threaded: &Threaded, cx: Cx, k: &Kit) -> Div {
    let theme = k.theme;
    let block = threaded.thread.block;
    let open = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
        view.open_discussion(block, window, cx)
    });
    let replies = words::replies(threaded.thread.notes.saturating_sub(1));
    let replies = div()
        .id(ElementId::Name(format!("{key}-replies").into()))
        .role(Role::Button)
        .focusable()
        .cursor_pointer()
        .aria_label(replies.clone())
        .text_size(design::text::SECONDARY)
        .text_color(theme.link)
        .on_click(open)
        .child(replies);
    let on = on_block(view, block, threaded.thread.resolved, key, cx, k);
    let said = Message::of(key.to_owned(), &threaded.opening);
    talk::message(
        view,
        said,
        Some(on.into_any_element()),
        Some(replies.into_any_element()),
        k,
    )
}

fn on_block(
    view: &Pages,
    block: BlockId,
    resolved: bool,
    key: &str,
    cx: Cx,
    k: &Kit,
) -> Stateful<Div> {
    let theme = k.theme;
    let label = view
        .block_text(block)
        .unwrap_or_else(|| words::BLOCK.to_owned());
    let reveal = cx.listener(move |view: &mut Pages, _: &ClickEvent, _, cx| {
        view.reveal_block(block);
        cx.notify();
    });
    div()
        .id(ElementId::Name(format!("{key}-on").into()))
        .flex()
        .items_center()
        .gap(space::XS)
        .min_w_0()
        .pl(space::SM)
        .border_l_2()
        .border_color(theme.border_strong)
        .text_size(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(words::ON)
        .child(
            div()
                .id(ElementId::Name(format!("{key}-block").into()))
                .min_w_0()
                .truncate()
                .cursor_pointer()
                .role(Role::Link)
                .focusable()
                .text_color(theme.link)
                .on_click(reveal)
                .child(label),
        )
        .when(resolved, |on| {
            on.child(design::badge(
                ElementId::Name(format!("{key}-resolved").into()),
                words::RESOLVED,
                &k.ladder,
                theme.success,
                theme.success_soft,
            ))
        })
}

fn thread(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> Div {
    let resolved = view
        .discussion_of(block)
        .is_some_and(|threaded| threaded.thread.resolved);
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(div().px(space::MD).pt(space::MD).child(on_block(
            view,
            block,
            resolved,
            "pages-discussion-thread",
            cx,
            k,
        )))
        .child(talk::notes(view, block, true, cx, k))
        .children(talk::refused(view, k))
        .child(talk::draft(view, cx, k))
}
