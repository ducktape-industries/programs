//! How Crosspond reads on screen: its links, with an opened packet beside them, or as a page of its
//! own over them on a phone and where the two do not fit.
use view::design::{self, Ladder, Nav};
use view::prelude::*;
use view::{AnyElement, Div, Rems};

use crate::link::OpenLink;
use crate::{Links, crossing};

pub(crate) const PACKET: Rems = design::rem(320.);
const FIGURE: Rems = design::rem(140.);

pub(crate) fn render(links: &Links, window: &mut Window, cx: &mut Context<Links>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = window.ladder();
    let one_page = design::one_page(PACKET, cx);
    let told = (links.open.as_ref()).map(|open| open.get().results.told(cx));
    let root = div()
        .id("crosspond")
        .relative()
        .size_full()
        .flex()
        .children(told);
    let beside = (links.open.as_ref()).and_then(|open| open.get().packet.clone());
    let row = (beside.as_ref()).map(|packet| crossing::packet_key(packet.get().packet.seq));
    let packet =
        beside.map(|packet| crossing::packet(&packet.get(), !one_page, &ladder, &theme, cx));
    match (packet, one_page) {
        (Some((title, packet)), true) => {
            let step = cx.listener(move |links: &mut Links, _: &ClickEvent, window, cx| {
                links.in_open(cx, OpenLink::close_packet);
                let row = row.clone().filter(|_| !window.touch());
                if let Some(row) = row {
                    window.focus(row);
                }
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
                    design::page(
                        "crosspond-links",
                        say!(crosspond),
                        Nav::Child,
                        &ladder,
                        &theme,
                    )
                    .child(links),
                )
                .into_any_element()
        }
        (Some((_, packet)), false) => root
            .child(crossing::page(links, &ladder, &theme, cx))
            .child(
                packet
                    .w(PACKET)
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
                row.child(design::room(div(), FIGURE).child(figure))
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
            .text_type(ladder.secondary)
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
