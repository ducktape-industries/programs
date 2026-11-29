//! A page's discussion beside it: chat-view in an embed at the page's own conversation or at one
//! block's, under a head that names which, goes back to the page's, sets whether comments sit
//! beside their blocks and closes; and the card a block's conversation takes beside it.
use pages::BlockId;
use view::design::{self, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::{Cx, Kit, Pages, Side, words};

const CARD_W: f32 = 300.;
const CARD_H: f32 = 260.;

pub(crate) fn panel(view: &Pages, cx: Cx, k: &Kit) -> Stateful<Div> {
    let frame = (view.conversation_link(view.talk.at)).map(|link| {
        view::embed("pages-discussion-frame", link)
            .flex_1()
            .min_h_0()
            .w_full()
    });
    div()
        .id("pages-discussion")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(head(view, cx, k))
        .children(frame)
}

pub(crate) fn card(view: &Pages, block: BlockId, k: &Kit) -> Option<AnyElement> {
    let link = view.conversation_link(Some(block))?;
    let frame = view::embed(
        ElementId::Name(format!("pages-card-{block}-frame").into()),
        link,
    )
    .flex_1()
    .min_h_0()
    .w_full();
    Some(
        div()
            .id(ElementId::Name(format!("pages-card-{block}").into()))
            .flex_none()
            .w(px(CARD_W))
            .h(px(CARD_H))
            .border_1()
            .border_color(k.theme.border)
            .rounded_md()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(frame)
            .into_any_element(),
    )
}

fn head(view: &Pages, cx: Cx, k: &Kit) -> Div {
    let close =
        cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.show_side(Side::Discussion, cx));
    let page = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.discuss_page(cx));
    let beside = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.toggle_beside(cx));
    let title = match view.talk.at {
        None => words::DISCUSSION.to_owned(),
        Some(block) => view.block_words(block),
    };
    let back = view.talk.at.map(|_| {
        design::icon_button(
            "pages-discussion-page",
            design::icon("arrow-left", k.ladder.icon_row),
            words::PAGE_DISCUSSION,
            &k.ladder,
            &k.theme,
            page,
        )
    });
    let toggle = design::icon_button(
        "pages-discussion-beside",
        design::icon("message-square", k.ladder.icon_row),
        words::COMMENTS_BESIDE,
        &k.ladder,
        &k.theme,
        beside,
    )
    .toggled(view.beside);
    let toggle = match view.beside {
        true => toggle.text_color(k.theme.link),
        false => toggle,
    };
    div()
        .px(space::MD)
        .py(space::SM)
        .flex()
        .items_center()
        .gap(space::SM)
        .border_b_1()
        .border_color(k.theme.border)
        .children(back)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .font_weight(FontWeight::MEDIUM)
                .child(title),
        )
        .when(!k.ladder.touch, |head| {
            head.child(toggle).child(design::icon_button(
                "pages-discussion-close",
                design::icon("x", k.ladder.icon_row),
                words::CLOSE,
                &k.ladder,
                &k.theme,
                close,
            ))
        })
}
