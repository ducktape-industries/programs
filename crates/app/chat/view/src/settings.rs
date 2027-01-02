//! Chat's settings under the gear beside the rooms, a popover on the desktop and a sheet on the
//! phone: Fold long messages, on the desktop Open threads below their message, and Full-width messages.
use view::design::Ladder;
use view::prelude::*;
use view::{Anchor, AnchoredPositionMode, Div, Edges, Point, Rems, Stateful};

use crate::{Chat, words};

const POPOVER: Rems = design::rem(320.);

#[derive(Default)]
pub(crate) struct Settings {
    pub(crate) open: bool,
    gear_at: Option<(f32, f32)>,
}

pub(crate) fn gear(
    id: &'static str,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Chat>,
) -> impl IntoElement {
    let press = cx.listener(|chat, _: &ClickEvent, _, cx| {
        chat.settings.open = !chat.settings.open;
        cx.notify();
    });
    let placed = cx.listener(|chat, bounds: &Bounds<Pixels>, _, _| {
        let under = bounds.origin.y + bounds.size.height;
        chat.settings.gear_at = Some((f32::from(bounds.origin.x), f32::from(under)));
    });
    let button = design::icon_button(
        id,
        design::icon("settings", ladder.icon),
        words::CHAT_SETTINGS,
        ladder,
        theme,
        press,
    );
    sensor(format!("{id}-place"), div().flex().child(button)).on_bounds(placed)
}

fn close(cx: &mut Context<Chat>) -> impl Fn(&(), &mut Window, &mut App) + 'static {
    cx.listener(|chat, _: &(), _, cx| {
        chat.settings.open = false;
        cx.notify();
    })
}

fn rows(
    chat: &Chat,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Chat>,
) -> impl Iterator<Item = Stateful<Div>> + use<> {
    let folds = crate::folds::setting(chat, ladder, theme, cx);
    let threads = (!cx.touch()).then(|| crate::threads_open::setting(chat, ladder, theme, cx));
    let full_width = crate::full_width::setting(chat, ladder, theme, cx);
    [Some(folds), threads, Some(full_width)]
        .into_iter()
        .flatten()
}

pub(crate) fn over(
    chat: &Chat,
    screen: AnyElement,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let popover = chat.settings.open.then(|| {
        let (x, y) = chat.settings.gear_at.unwrap_or_default();
        let card = div()
            .id("chat-settings")
            .w(POPOVER)
            .flex()
            .flex_col()
            .px(design::space::MD)
            .pt(design::space::SM)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .shadow_lg()
            .overflow_y_scroll()
            .occlude()
            .child(design::eyebrow(words::CHAT_SETTINGS, ladder, theme))
            .children(rows(chat, ladder, theme, cx));
        let card = fitted(card, |screen, style| {
            let margins = design::space::SM * 2.;
            let margins = margins.to_pixels(px(design::ROOT as f32));
            let (widest, tallest) = (screen.width - margins, screen.height - margins);
            style.max_w(widest).max_h(tallest)
        });
        anchored()
            .position(Point { x: px(x), y: px(y) })
            .position_mode(AnchoredPositionMode::Window)
            .snap_to_window_with_margin(Edges::all(design::space::SM))
            .anchor(Anchor::TopLeft)
            .child(card)
    });
    let close = close(cx);
    modal_overlay(
        "chat-settings-overlay",
        words::CHAT_SETTINGS,
        screen,
        popover,
    )
    .on_dismiss(close)
    .into_any_element()
}

pub(crate) fn sheet(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if !chat.settings.open {
        return None;
    }
    let rows = rows(chat, ladder, theme, cx).map(|row| row.px(design::space::BLOCK));
    let close = close(cx);
    let sheet = design::sheet("chat-settings-sheet", words::CHAT_SETTINGS, ladder, theme)
        .on_dismiss(close)
        .child(div().pb(design::space::XL).children(rows));
    Some(sheet.into_any_element())
}
