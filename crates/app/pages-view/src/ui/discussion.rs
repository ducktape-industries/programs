//! A page's discussion beside it: each discussed block's newest thread in one timeline, oldest
//! first and kept at its newest; a thread's replies open its box under its block, and the page's
//! own comments open under its title.
use pages::{BlockId, Threaded};
use view::design::{self, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::talk::{self, Message};
use crate::{Cx, Kit, Pages, Side, words};

pub(crate) fn panel(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    div()
        .id("pages-discussion")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head(cx, k))
        .child(timeline(view, cx, k))
}

fn head(cx: Cx, k: &Kit) -> Div {
    let close =
        cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_side(Side::Discussion, cx));
    let page = cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| {
        view.open_discussion(pages::TITLE, window, cx)
    });
    div()
        .px(space::MD)
        .py(space::SM)
        .flex()
        .items_center()
        .gap(space::SM)
        .border_b_1()
        .border_color(k.theme.border)
        .child(
            div()
                .flex_1()
                .font_weight(FontWeight::MEDIUM)
                .child(words::DISCUSSION),
        )
        .child(design::icon_button(
            "pages-discussion-page",
            design::icon("message-square-plus", k.ladder.icon_row),
            words::COMMENT_ON_PAGE,
            &k.ladder,
            &k.theme,
            page,
        ))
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

fn timeline(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let threads = view.timeline();
    let keys: Vec<String> = (threads.iter())
        .map(|threaded| format!("thread-{}", threaded.thread.thread))
        .collect();
    let state = view.talk.feed.rows(&keys);
    let mut rows: Vec<Option<AnyElement>> = (threads.iter().zip(&keys))
        .map(|(threaded, key)| Some(row(view, threaded, key, cx, k)))
        .collect();
    match rows.is_empty() {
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
    }
}

fn row(view: &Pages, threaded: &Threaded, key: &str, cx: Cx, k: &Kit) -> AnyElement {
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
    let on = on_block(view, block, threaded.resolved, key, cx, k);
    let said = Message::of(key.to_owned(), &threaded.opening);
    let said = talk::message(
        view,
        said,
        Some(on.into_any_element()),
        Some(replies.into_any_element()),
        k,
    );
    div()
        .id(ElementId::Name(key.to_owned().into()))
        .px(space::MD)
        .py(space::SM)
        .child(said)
        .into_any_element()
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
