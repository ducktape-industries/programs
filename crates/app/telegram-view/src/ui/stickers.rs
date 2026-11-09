//! Stickers as a message draws them, and the picker: recent stickers, then each installed set, in
//! one list with a heading per section and as many cells a row as its width holds; a press sends.
use super::lone_line;
use crate::stickers::{Row, Sticker, Tab};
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

fn tab_key(tab: Tab) -> String {
    match tab {
        Tab::Recent => "recent".to_owned(),
        Tab::Set(id) => id.to_string(),
    }
}

pub(super) fn picker(
    view: &Telegram,
    window: &Window,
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
    let titles = tabs.clone();
    let tabs = tabs.into_iter().map(|(tab, title)| {
        let kind = match picker.tab == tab {
            true => design::Kind::Primary,
            false => design::Kind::Quiet,
        };
        design::button(
            format!("sticker-tab-{}", tab_key(tab)),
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
    let width = picker
        .width
        .unwrap_or(f32::from(window.viewport_size().width));
    let columns = ((width / CELL).floor() as usize).max(1);
    let rows = picker.rows(columns);
    let reading = picker.recent.is_none() || picker.sets.is_none();
    let body = match (rows.is_empty(), reading) {
        (true, true) => lone_line(words::READING_STICKERS, theme).into_any_element(),
        (true, false) => lone_line(words::NO_STICKERS, theme).into_any_element(),
        (false, _) => {
            let state = picker.drawn(rows.clone());
            state.set_scroll_handler(cx.listener(|view: &mut Telegram, event, _, cx| {
                view.sticker_rows_scrolled(event, cx)
            }));
            let (ladder, theme) = (*ladder, *theme);
            view::list(
                "sticker-rows",
                state,
                cx.processor(move |view: &mut Telegram, index: usize, _window, cx| {
                    let row = rows[index];
                    view.sticker_row_drawn(row, columns, cx);
                    let seen: &Telegram = view;
                    sticker_row(seen, row, columns, &titles, &ladder, &theme, cx)
                }),
            )
            .h(px(GRID_HEIGHT))
            .into_any_element()
        }
    };
    let measured = cx.listener(|view: &mut Telegram, bounds: &Bounds<Pixels>, _, cx| {
        view.sticker_body_measured(f32::from(bounds.size.width), cx)
    });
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
                    .child(sensor("sticker-body", div().w_full().child(body)).on_bounds(measured)),
            )
            .into_any_element(),
    )
}

fn sticker_row(
    view: &Telegram,
    row: Row,
    columns: usize,
    titles: &[(Tab, String)],
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Telegram>,
) -> AnyElement {
    match row {
        Row::Heading(tab) => {
            let title = titles
                .iter()
                .find(|(titled, _)| *titled == tab)
                .map(|(_, title)| title.clone())
                .unwrap_or_default();
            div()
                .id(format!("sticker-heading-{}", tab_key(tab)))
                .pt(design::space::SM)
                .pb(design::space::XXS)
                .text_color(theme.muted)
                .child(title)
                .into_any_element()
        }
        Row::Reading(tab) => div()
            .id(format!("sticker-reading-{}", tab_key(tab)))
            .child(lone_line(words::READING_STICKERS, theme))
            .into_any_element(),
        Row::Stickers(tab, at) => {
            let stickers = view.stickers.row_stickers(row, columns);
            let cells = stickers.iter().map(|sticker| {
                let send = {
                    let sticker = sticker.clone();
                    cx.listener(move |view: &mut Telegram, _: &ClickEvent, _, cx| {
                        view.send_sticker(sticker.clone(), cx)
                    })
                };
                div()
                    .id(format!("sticker-{}-{}", tab_key(tab), sticker.id))
                    .flex_1()
                    .min_w_0()
                    .aspect_ratio(1.)
                    .cursor_pointer()
                    .role(Role::Button)
                    .aria_label(format!("{} {}", sticker.alt, words::STICKER))
                    .focusable()
                    .on_click(send)
                    .child(cell(view, sticker, ladder))
                    .into_any_element()
            });
            let empty = (stickers.len()..columns).map(|_| div().flex_1().into_any_element());
            div()
                .id(format!("sticker-row-{}-{at}", tab_key(tab)))
                .flex()
                .gap(design::space::XXS)
                .pb(design::space::XXS)
                .children(cells)
                .children(empty)
                .into_any_element()
        }
    }
}

fn cell(view: &Telegram, sticker: &Sticker, ladder: &design::Ladder) -> Div {
    let frame = div().size_full().flex().items_center().justify_center();
    match sticker
        .small()
        .and_then(|size| view.sticker_image(sticker, size))
    {
        Some(image) => frame.child(img(image).size_full().object_fit(ObjectFit::Contain)),
        None => frame.text_size(ladder.icon).child(sticker.alt.clone()),
    }
}
