//! A page's discussion: a block's conversation, chat-view in an embed, floating in a bubble under
//! its block or in the side panel, either moving it to the other; and the side panel at the page's
//! own conversation, where the page's activity is told.
use pages::BlockId;
use view::design::{self, rem, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::{Cx, Kit, Pages, Side, words};

const BUBBLE_W: f32 = 420.;
const FRAME_MAX_H: f64 = 440.;
const MARGIN: f32 = 24.;

pub(crate) fn bubble(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let link = view.conversation_link(Some(block))?;
    let theme = k.theme;
    let id = |part: &str| ElementId::Name(format!("pages-bubble-{block}{part}").into());
    let close = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.close_comments(cx));
    let panel = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.move_to_panel(cx));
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
        .when(!k.ladder.touch, |head| {
            head.child(design::icon_button(
                id("-panel"),
                design::icon("panel-right", k.ladder.icon_row),
                words::IN_THE_PANEL,
                &k.ladder,
                &theme,
                panel,
            ))
        })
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
        .w(px((view.width - MARGIN).min(BUBBLE_W)))
        .flex()
        .flex_col()
        .bg(theme.surface_raised)
        .border_1()
        .border_color(theme.border)
        .rounded_md()
        .shadow_md()
        .overflow_hidden()
        .occlude()
        .role(Role::Dialog)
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
    let frame = (view.conversation_link(view.talk.at)).map(|link| {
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
    let head = match view.talk.at {
        Some(block) => at_head(view, block, cx, k),
        None => head(cx, k),
    };
    div()
        .id("pages-discussion")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head)
        .children(frame)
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

fn at_head(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> Div {
    let back = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_list(cx));
    let bubble = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.move_to_bubble(cx));
    div()
        .px(space::MD)
        .py(space::SM)
        .flex()
        .items_center()
        .gap(space::SM)
        .border_b_1()
        .border_color(k.theme.border)
        .child(design::icon_button(
            "pages-discussion-back",
            design::icon("arrow-left", k.ladder.icon_row),
            words::DISCUSSION,
            &k.ladder,
            &k.theme,
            back,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .font_weight(FontWeight::MEDIUM)
                .child(view.block_words(block)),
        )
        .child(design::icon_button(
            "pages-discussion-bubble",
            design::icon("message-square", k.ladder.icon_row),
            words::ON_ITS_BLOCK,
            &k.ladder,
            &k.theme,
            bubble,
        ))
        .when(!k.ladder.touch, |head| head.child(close(cx, k)))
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
