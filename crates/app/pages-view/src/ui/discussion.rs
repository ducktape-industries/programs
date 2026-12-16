//! A page's discussion: a block's conversation, conversations-view in an embed, in a box of the
//! page's flow right under its block, as tall as it holds up to its most or as the person drags
//! it; and the side panel at the page's own conversation, where the page's activity is told.
use pages::BlockId;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Cx, Kit, Pages, words};

const COMMENTS_MOST_H: f32 = 440.;

pub(crate) fn drag_start(view: &Pages) -> f32 {
    (view.comments_h)
        .or(view.comments_drawn_h)
        .unwrap_or(COMMENTS_MOST_H)
}

pub(crate) fn bubble(
    view: &Pages,
    block: BlockId,
    count: usize,
    cx: Cx,
    k: &Kit,
) -> Option<AnyElement> {
    let link = view.embedded_conversation_link(Some(block))?;
    let theme = k.theme;
    let id = |part: &str| ElementId::Name(format!("pages-bubble-{block}{part}").into());
    let close = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.close_comments(cx));
    let close = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_end()
        .pr(space::MD)
        .child(super::close_button(id("-close"), k, close));
    let frame = view::embed(id("-frame"), link)
        .given(view.framing())
        .min_h_0()
        .w_full();
    let frame = match view.comments_h {
        Some(_) => frame.flex_1(),
        None => frame.fits().max_h(px(COMMENTS_MOST_H)),
    };
    let bubble = div()
        .id(id(""))
        .w_full()
        .map(|bubble| match view.comments_h {
            Some(dragged) => bubble.h(px(dragged)),
            None => bubble.max_h(px(COMMENTS_MOST_H)),
        })
        .flex()
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .rounded_md()
        .overflow_hidden()
        .occlude()
        .role(Role::Group)
        .aria_label(words::COMMENTS);
    let bubble = match count {
        0 => bubble.flex_row().child(frame.min_w_0()).child(close),
        _ => bubble.flex_col().child(close).child(frame),
    };
    let drawn = cx.listener(|view: &mut Pages, bounds: &Bounds<Pixels>, _, _| {
        view.comments_drawn_h = Some(f32::from(bounds.size.height));
    });
    let bubble = sensor(id("-drawn"), bubble).w_full().on_bounds(drawn);
    let resize = design::edge(
        id("-resize"),
        words::RESIZE_COMMENTS,
        None,
        &theme,
        cx,
        |view: &mut Pages, dy| view.drag_comments(dy),
    );
    Some(
        div()
            .w_full()
            .flex()
            .flex_col()
            .child(bubble)
            .child(resize)
            .into_any_element(),
    )
}

pub(crate) fn panel(view: &Pages, cx: Cx, k: &Kit, close: Option<AnyElement>) -> Stateful<Div> {
    let head = design::Section::COMPACT.title_bar(words::DISCUSSION, close, &k.ladder, &k.theme);
    let frame = (view.embedded_conversation_link(None)).map(|link| {
        view::embed("pages-discussion-frame", link)
            .given(view.framing())
            .when(view.talk.destination().is_some(), |frame| {
                frame.on_ask(
                    cx.listener(|view: &mut Pages, asked, _, cx| view.discussion_asked(asked, cx)),
                )
            })
            .flex_1()
            .min_h_0()
            .w_full()
    });
    div()
        .id("pages-discussion-panel")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head)
        .children(view.only_on_blocks().map(|n| on_blocks(n, k)))
        .children(frame)
}

fn on_blocks(n: usize, k: &Kit) -> Stateful<Div> {
    div()
        .id("pages-discussion-on-blocks")
        .px(space::MD)
        .py(space::SM)
        .text_color(k.theme.muted)
        .text_size(design::text::SECONDARY)
        .child(words::on_blocks(n))
}
