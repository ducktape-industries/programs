//! The line over a page that a link opens to somebody with no account: everyone who has the page open
//! sees it, and whoever may close the link closes it there.
use view::design::{self, space};
use view::prelude::*;

use crate::{Cx, Kit, Pages, words};

pub(crate) fn line(view: &Pages, cx: Cx, k: &Kit) -> Option<AnyElement> {
    if view.doc.is_none() | !view.is_open_outside() {
        return None;
    }
    let outside = &view.open_page.outside;
    let is_closed_here = view.may_close_outside();
    if is_closed_here & (outside.asks_to_close | outside.is_closing()) {
        return Some(closing(view, cx, k));
    }
    let close = is_closed_here.then(|| {
        let asks = cx.listener(|view: &mut Pages, _: &ClickEvent, _, cx| {
            view.asks_to_close_outside(true, cx)
        });
        design::button(
            "pages-outside-close",
            words::CLOSE_LINK,
            &k.ladder,
            &k.theme,
            asks,
        )
        .kind(design::Kind::Outline)
        .small()
    });
    let says = div()
        .id("pages-outside")
        .px(space::BLOCK)
        .py(space::SM)
        .flex()
        .items_center()
        .gap(space::SM)
        .border_b_1()
        .border_color(k.theme.border)
        .bg(k.theme.surface)
        .child(design::icon("globe", k.ladder.icon_row).text_color(k.theme.muted))
        .child(div().flex_1().min_w_0().child(words::OPEN_OUTSIDE))
        .children(close.map(|close| div().flex_none().child(close)));
    Some(says.into_any_element())
}

fn closing(view: &Pages, cx: Cx, k: &Kit) -> AnyElement {
    let is_on_its_way = view.open_page.outside.is_closing();
    let says = design::Says {
        slide: words::SLIDE_TO_CLOSE.said(),
        done: words::CLOSING.said(),
        glyph: "x",
    };
    let track = design::slide_to(
        "pages-outside-confirm",
        says,
        (view.open_page.outside.slid, is_on_its_way),
        &k.ladder,
        &k.theme,
        cx,
        |view| &mut view.open_page.outside.slid,
        |view, _, cx| view.close_outside(cx),
    );
    let cancel = cx
        .listener(|view: &mut Pages, _: &ClickEvent, _, cx| view.asks_to_close_outside(false, cx));
    let ids = ("pages-outside-closing", "pages-outside-cancel");
    super::asks_first(
        ids,
        words::CLOSE_LINK_ASK,
        (track, is_on_its_way),
        cancel,
        k,
    )
}
