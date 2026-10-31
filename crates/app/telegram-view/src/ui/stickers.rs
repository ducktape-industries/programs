//! Stickers as a message draws them, and the picker: recent stickers, then each installed set, one
//! tab at a time; a press sends the sticker.
use super::lone_line;
use crate::stickers::{Sticker, Tab};
use crate::{Telegram, words};
use view::prelude::*;
use view::{Div, ObjectFit};

const CELL: f32 = 72.;
const GRID_HEIGHT: f32 = 320.;

pub(super) fn drawn(view: &Telegram, sticker: &Sticker, size: Option<&str>, side: f32) -> Div {
    let frame = div()
        .size(px(side))
        .flex_none()
        .flex()
        .items_center()
        .justify_center();
    match size.and_then(|size| view.sticker_image(sticker, size)) {
        Some(image) => frame.child(img(image).size_full().object_fit(ObjectFit::Contain)),
        None => frame.text_size(px(side / 2.)).child(sticker.alt.clone()),
    }
}

pub(super) fn picker(
    view: &Telegram,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> Option<AnyElement> {
    let picker = &view.stickers;
    if !view.picking_stickers() {
        return None;
    }
    let mut tabs = vec![(Tab::Recent, words::RECENT.to_owned())];
    tabs.extend(
        picker
            .sets
            .iter()
            .flatten()
            .map(|set| (Tab::Set(set.id), set.title.clone())),
    );
    let tabs = tabs.into_iter().map(|(tab, title)| {
        let id = match tab {
            Tab::Recent => "sticker-tab-recent".to_owned(),
            Tab::Set(id) => format!("sticker-tab-{id}"),
        };
        let kind = match picker.tab == tab {
            true => design::Kind::Primary,
            false => design::Kind::Quiet,
        };
        design::button(
            id,
            title,
            ladder,
            theme,
            cx.listener(move |view: &mut Telegram, _, _, cx| view.pick_sticker_tab(tab, cx)),
        )
        .kind(kind)
    });
    let tabs = div()
        .id("sticker-tabs")
        .flex()
        .gap(design::space::XXS)
        .overflow_x_scroll()
        .children(tabs);
    let body = match picker.stickers() {
        None => lone_line(words::READING_STICKERS, theme).into_any_element(),
        Some([]) => lone_line(words::NO_STICKERS, theme).into_any_element(),
        Some(stickers) => div()
            .id("sticker-grid")
            .max_h(px(GRID_HEIGHT))
            .overflow_y_scroll()
            .flex()
            .flex_wrap()
            .gap(design::space::XXS)
            .children(
                view::keyed(stickers, |sticker| format!("sticker-{}", sticker.id)).map(
                    |(id, sticker)| {
                        let send = {
                            let sticker = sticker.clone();
                            cx.listener(move |view: &mut Telegram, _: &ClickEvent, _, cx| {
                                view.send_sticker(sticker.clone(), cx)
                            })
                        };
                        div()
                            .id(id)
                            .cursor_pointer()
                            .role(Role::Button)
                            .aria_label(format!("{} {}", sticker.alt, words::STICKER))
                            .focusable()
                            .on_click(send)
                            .child(drawn(view, sticker, sticker.small(), CELL))
                    },
                ),
            )
            .into_any_element(),
    };
    let dismiss = cx.listener(|view: &mut Telegram, _: &(), _, cx| view.close_stickers(cx));
    Some(
        design::sheet("sticker-sheet", words::STICKERS, ladder, theme)
            .on_dismiss(dismiss)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(design::space::SM)
                    .p(design::space::SM)
                    .child(tabs)
                    .child(body),
            )
            .into_any_element(),
    )
}
