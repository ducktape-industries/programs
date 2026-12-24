//! How Crosspond reads on screen: its links, with an opened packet beside them on a desktop and as
//! a page of its own over them on a phone.
use view::design::{self, Ladder, Nav};
use view::prelude::*;
use view::{AnyElement, Div};

use crate::link::OpenLink;
use crate::{Links, crossing};

pub(crate) fn render(links: &Links, window: &mut Window, cx: &mut Context<Links>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = design::ladder(window.touch());
    let root = div().id("crosspond").size_full().flex();
    let beside = (links.open.as_ref()).and_then(|open| open.get().packet.clone());
    let packet = beside.map(|packet| crossing::packet(&packet.get(), &ladder, &theme, cx));
    match (packet, ladder.touch) {
        (Some((title, packet)), true) => {
            let step = cx.listener(|links: &mut Links, _: &ClickEvent, _, cx| {
                links.in_open(cx, OpenLink::close_packet);
            });
            let back = cx.listener(|links: &mut Links, _: &BackEvent, _, cx| {
                links.in_open(cx, OpenLink::close_packet);
            });
            let nav = Nav::back(1, step);
            root.flex_col()
                .on_back(back)
                .child(
                    design::page("crosspond-over", title, nav, &ladder, &theme)
                        .child(packet.flex_1().min_h(px(0.))),
                )
                .into_any_element()
        }
        (None, true) => {
            let links = crossing::page(links, &ladder, &theme, cx);
            root.flex_col()
                .child(
                    design::page("crosspond-links", Links::NAME, Nav::Child, &ladder, &theme)
                        .child(links),
                )
                .into_any_element()
        }
        (Some((_, packet)), false) => root
            .child(crossing::page(links, &ladder, &theme, cx))
            .child(
                packet
                    .w(design::rem(320.))
                    .flex_none()
                    .border_l_1()
                    .border_color(theme.border),
            )
            .into_any_element(),
        (None, false) => root
            .flex_col()
            .child(crossing::page(links, &ladder, &theme, cx))
            .into_any_element(),
    }
}

pub(crate) fn figures(cells: Vec<design::Figure>, ladder: &Ladder, theme: &Theme) -> Div {
    let frame = div()
        .flex()
        .px(design::space::BLOCK)
        .py(design::space::LG)
        .border_b_1()
        .border_color(theme.border);
    if !ladder.touch {
        return cells
            .into_iter()
            .fold(frame.flex_wrap().gap(design::space::XL), |row, figure| {
                row.child(div().flex_1().min_w(design::rem(140.)).child(figure))
            });
    }
    let mut column = frame.flex_col().gap(design::space::LG);
    let mut cells = cells.into_iter();
    while let Some(first) = cells.next() {
        let second = cells.next();
        column = column.child(
            div()
                .flex()
                .gap(design::space::XL)
                .child(div().flex_1().min_w_0().child(first))
                .child(div().flex_1().min_w_0().children(second)),
        );
    }
    column
}

pub(crate) fn caption(text: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    match ladder.touch {
        true => div()
            .text_type(ladder.caption)
            .text_color(theme.muted)
            .child(text.into()),
        false => design::row_caption(text, ladder, theme),
    }
}

pub(crate) fn title(text: impl Into<SharedString>, ladder: &Ladder, theme: &Theme) -> Div {
    match ladder.touch {
        true => div()
            .text_type(ladder.body)
            .text_color(theme.foreground)
            .child(text.into()),
        false => design::row_title(text, ladder, theme),
    }
}
