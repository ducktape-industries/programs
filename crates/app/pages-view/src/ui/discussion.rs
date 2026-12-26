//! A page's discussion: a block's conversation, conversations-view in an embed, in a box of the
//! page's flow right under its block, as tall as it holds up to its most or as the person drags
//! it; and the side panel at the page's own conversation, where the page's activity is told.
use conversations_contract::frame::{self, Given};
use pages_contract::BlockId;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::{Cx, Kit, Pages, words};

const COMMENTS_MOST_H: f32 = 440.;

pub(crate) fn drag_start(view: &Pages) -> f32 {
    (view.comments_h)
        .or(view.open_page.comments_drawn_h)
        .unwrap_or(COMMENTS_MOST_H)
}

pub(crate) fn bubble(view: &Pages, block: BlockId, cx: Cx, k: &Kit) -> Option<AnyElement> {
    let link = view.embedded_conversation_link(Some(block))?;
    let theme = k.theme;
    let id = |part: &str| ElementId::Name(format!("pages-bubble-{block}{part}").into());
    let frame = view::embed(id("-frame"), link)
        .shares_layer()
        .body()
        .min_h_0()
        .w_full();
    let frame = match view.comments_h {
        Some(_) => frame.flex_1(),
        None => frame.fits().max_h(px(COMMENTS_MOST_H)),
    };
    let bubble = div()
        .id(id(""))
        .w_full()
        .when_some(view.comments_h, |bubble, dragged| bubble.h(px(dragged)))
        .flex()
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .overflow_hidden()
        .block_mouse_except_scroll()
        .consumes_keys(crate::undo::keys())
        .role(Role::Group)
        .aria_label(words::COMMENTS);
    let hears = view.host_frames_hear && !view.open_page.talk.stopped;
    let compose = view.open_page.talk.opened_to_write;
    let bubble = if hears {
        let notice = cx.listener(move |view: &mut Pages, event: &view::FrameAsked, _, cx| {
            let closes = event.ask.is_none()
                && event.kind == frame::CLOSE
                && view.open_page.talk.open == Some(block);
            if closes {
                view.close_comments(cx);
            }
        });
        let stopped = cx.listener(move |view: &mut Pages, _: &view::FrameStopped, _, cx| {
            if view.open_page.talk.open == Some(block) {
                view.open_page.talk.stopped = true;
                cx.notify();
            }
        });
        let given = frame::encode(&Given {
            close_only: true,
            compose,
            in_a_card: view.in_a_card,
            ..Given::default()
        });
        bubble
            .flex_col()
            .child(frame.given(given).on_ask(notice).on_stopped(stopped))
    } else {
        let close = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.close_comments(cx));
        bubble
            .flex_row()
            .items_center()
            .child(
                frame
                    .given(frame::encode(&Given {
                        compose,
                        in_a_card: view.in_a_card,
                        ..Given::default()
                    }))
                    .min_w_0(),
            )
            .child(super::close_button(id("-close"), k, close))
    };
    let drawn = cx.listener(|view: &mut Pages, bounds: &Bounds<Pixels>, _, _| {
        view.open_page.comments_drawn_h = Some(f32::from(bounds.size.height));
    });
    let bubble = sensor(id("-drawn"), bubble).w_full().on_bounds(drawn);
    let resize = design::edge(
        id("-resize"),
        words::RESIZE_COMMENTS,
        |_: &Pages, _| None,
        &theme,
        cx,
        |view: &mut Pages, dy, _| view.drag_comments(dy),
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
    let head = design::title_bar(words::DISCUSSION, close, &k.ladder, &k.theme);
    let given = match view.asked_in_words() {
        Some(agent) => Given {
            compose: true,
            intro: Some(words::say_what_to_keep(&agent.name)),
            in_a_card: view.in_a_card,
            ..Given::default()
        },
        None => Given {
            in_a_card: view.in_a_card,
            ..Given::default()
        },
    };
    let frame = (view.embedded_conversation_link(None)).map(|link| {
        view::embed("pages-discussion-frame", link)
            .body()
            .given(frame::encode(&given))
            .shares_layer()
            .when(view.open_page.talk.destination().is_some(), |frame| {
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
        .px(space::BLOCK)
        .py(space::SM)
        .text_color(k.theme.muted)
        .text_size(design::text::SECONDARY)
        .child(words::on_blocks(n))
}
