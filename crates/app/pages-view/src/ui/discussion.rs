//! A page's discussions beside it: the page's own first, then each block's newest thread, newest
//! first, a row each that opens in place to its notes and its draft.
use pages::{BlockId, Threaded};
use view::design::{self, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::{Cx, Kit, Pages, words};

pub(crate) fn panel(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    let theme = k.theme;
    let close = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_discussion(cx));
    let head = div()
        .px(space::BLOCK)
        .py(space::MD)
        .flex()
        .items_center()
        .gap(space::MD)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .font_weight(FontWeight::MEDIUM)
                .child(words::DISCUSSION),
        )
        .when(!k.ladder.touch, |head| {
            head.child(design::icon_button(
                "pages-discussion-close",
                design::icon("x", k.ladder.icon_row),
                words::CLOSE,
                &k.ladder,
                &theme,
                close,
            ))
        });
    let (page, blocks) = view.discussions();
    let open = view.talk.on;
    let page_part = match open == Some(pages::TITLE) {
        true => opened(view, pages::TITLE, cx, k),
        false => page_row(view, page, cx, k),
    };
    let unlisted = open.filter(|block| {
        let listed = blocks.iter().any(|shown| shown.thread.block == *block);
        (*block != pages::TITLE) & !listed
    });
    let fresh = unlisted.map(|block| opened(view, block, cx, k));
    let empty = blocks.is_empty() & fresh.is_none();
    let mut rows = Vec::new();
    for threaded in blocks {
        let block = threaded.thread.block;
        rows.push(match open == Some(block) {
            true => opened(view, block, cx, k),
            false => block_row(view, threaded, cx, k),
        });
    }
    div()
        .id("pages-discussion")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head)
        .child(
            div()
                .id("pages-discussion-list")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(space::MD)
                .flex()
                .flex_col()
                .gap(space::SM)
                .child(section(words::THIS_PAGE, k))
                .child(page_part)
                .child(section(words::BLOCKS, k))
                .children(fresh)
                .children(rows)
                .when(empty, |list| {
                    list.child(design::quiet(words::NO_DISCUSSIONS, &theme))
                }),
        )
}

fn section(label: &'static str, k: &Kit) -> Div {
    div()
        .pt(space::SM)
        .text_size(design::text::SECONDARY)
        .font_weight(FontWeight::MEDIUM)
        .text_color(k.theme.muted)
        .child(label)
}

fn opened(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> AnyElement {
    div()
        .id(ElementId::Name(format!("pages-discussion-{block}").into()))
        .max_h(rem(super::talk::TALL))
        .flex()
        .flex_col()
        .bg(k.theme.surface_raised)
        .border_1()
        .border_color(k.theme.border)
        .rounded_md()
        .child(super::talk::discussion(view, block, cx, k))
        .into_any_element()
}

fn page_row(view: &Pages, page: Option<&Threaded>, cx: Cx, k: &Kit) -> AnyElement {
    let open = cx.listener(|view: &mut Pages, _: &ClickEvent, window, cx| {
        view.open_discussion(pages::TITLE, window, cx)
    });
    match page {
        Some(threaded) => row(view, threaded, None, open, k),
        None => div()
            .id("pages-discussion-page")
            .p(space::SM)
            .flex()
            .items_center()
            .gap(space::SM)
            .rounded_md()
            .cursor_pointer()
            .role(Role::Button)
            .focusable()
            .aria_label(words::ASK_ABOUT_PAGE)
            .on_click(open)
            .text_color(k.theme.muted)
            .child(design::icon("messages-square", k.ladder.icon_row))
            .child(words::ASK_ABOUT_PAGE)
            .into_any_element(),
    }
}

fn block_row(view: &Pages, threaded: &Threaded, cx: Cx, k: &Kit) -> AnyElement {
    let block = threaded.thread.block;
    let open = cx.listener(move |view: &mut Pages, _: &ClickEvent, window, cx| {
        view.open_discussion(block, window, cx)
    });
    let label = view
        .block_text(block)
        .unwrap_or_else(|| words::BLOCK.to_owned());
    row(view, threaded, Some(label), open, k)
}

fn row(
    view: &Pages,
    threaded: &Threaded,
    label: Option<String>,
    open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    k: &Kit,
) -> AnyElement {
    let theme = k.theme;
    let block = threaded.thread.block;
    let who = view.name_of(threaded.opening.by);
    let replies = words::replies(threaded.thread.notes.saturating_sub(1));
    let resolved = threaded.thread.resolved;
    let caption = div()
        .flex()
        .items_center()
        .gap(space::XS)
        .min_w_0()
        .text_size(design::text::SECONDARY)
        .text_color(theme.muted)
        .children(label.map(|label| {
            div()
                .min_w_0()
                .truncate()
                .text_color(theme.link)
                .child(label)
        }))
        .child(replies)
        .when(resolved, |caption| {
            caption.child(design::badge(
                ElementId::Name(format!("pages-discussion-{block}-resolved").into()),
                words::RESOLVED,
                &k.ladder,
                theme.success,
                theme.success_soft,
            ))
        });
    div()
        .id(ElementId::Name(format!("pages-discussion-{block}").into()))
        .p(space::SM)
        .flex()
        .items_center()
        .gap(space::SM)
        .rounded_md()
        .cursor_pointer()
        .role(Role::Button)
        .focusable()
        .on_click(open)
        .child(design::avatar(&who, k.ladder.avatar, &theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().truncate().child(threaded.opening.text.clone()))
                .child(caption),
        )
        .child(design::icon("chevron-right", k.ladder.icon_row).text_color(theme.muted))
        .into_any_element()
}
