//! A page's discussion: a block's conversation, chat-view in an embed, in a box in the page's flow
//! right under its block, as tall as its content up to a cap; and the side panel at the page's own
//! conversation, where the page's activity is told.
use pages::BlockId;
use view::design::{self, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::{Cx, Kit, Pages, Side, words};

const FRAME_MAX_H: f64 = 440.;

pub(crate) fn bubble(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let link = view.embedded_conversation_link(Some(block))?;
    let theme = k.theme;
    let id = |part: &str| ElementId::Name(format!("pages-bubble-{block}{part}").into());
    let close = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.close_comments(cx));
    let head = div()
        .px(space::MD)
        .py(space::SM)
        .flex()
        .items_center()
        .gap(space::SM)
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .font_weight(FontWeight::MEDIUM)
                .child(words::COMMENTS),
        )
        .child(design::icon_button(
            id("-close"),
            design::icon("x", k.ladder.icon_row),
            words::CLOSE,
            &k.ladder,
            &theme,
            close,
        ));
    let frame = view::embed(id("-frame"), link)
        .w_full()
        .max_h(rem(FRAME_MAX_H));
    let bubble = div()
        .id(id(""))
        .w_full()
        .flex()
        .flex_col()
        .bg(theme.surface_raised)
        .border_1()
        .border_color(theme.border)
        .rounded_md()
        .overflow_hidden()
        .occlude()
        .role(Role::Group)
        .aria_label(words::COMMENTS)
        .child(head)
        .child(frame);
    Some(bubble.into_any_element())
}

pub(crate) fn panel(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    let heard = cx.listener(|view: &mut Pages, bounds: &Bounds<Pixels>, _, cx| {
        view.talk.panel_h = f32::from(bounds.size.height);
        cx.notify();
    });
    let cap = view.talk.panel_h;
    let frame = (view.embedded_conversation_link(None)).map(|link| {
        let frame = view::embed("pages-discussion-frame", link)
            .flex_1()
            .min_h_0()
            .w_full()
            .when(cap > 0., |frame| frame.max_h(px(cap)));
        sensor("pages-discussion-room", frame)
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .on_bounds(heard)
    });
    div()
        .id("pages-discussion")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head(cx, k))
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

fn close(cx: Cx, k: &Kit) -> AnyElement {
    let close =
        cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_side(Side::Discussion, cx));
    design::icon_button(
        "pages-discussion-close",
        design::icon("x", k.ladder.icon_row),
        words::CLOSE,
        &k.ladder,
        &k.theme,
        close,
    )
    .into_any_element()
}

fn head(cx: Cx, k: &Kit) -> Div {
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
        .when(!k.ladder.touch, |head| head.child(close(cx, k)))
}
