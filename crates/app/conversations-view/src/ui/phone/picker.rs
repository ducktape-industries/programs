//! The reaction picker on the phone (board B): a sheet with the section rail as a row, the
//! search with its skin tone, and the one list of every section, drawn by the desktop's parts at
//! the sheet's cells. Its cell is what the quick reactions draw too.
use std::rc::Rc;

use view::prelude::*;

use crate::ui::menu::picker::{self as parts, Fit};
use crate::words;
use crate::{Conversation, Mode};
use view::design::Ladder;

pub(super) const CELL: Pixels = px(44.);
pub(super) const CELL_EMOJI: design::Type = design::Type::lined(24., 30.);
const DETENTS: [f32; 2] = [0.6, 1.0];

pub(super) struct Cell {
    pub id: ElementId,
    pub emoji: String,
    pub glyph: AnyElement,
    pub mine: bool,
}

fn fit(chat: &Conversation, cx: &App) -> Fit {
    let inset = chat.layout.pixels(design::space::BLOCK);
    let room = cx.measure(move |size| f32::from(size.width) - 2. * inset);
    let fits = ((room / f32::from(CELL)).floor() as usize).max(2);
    let gap = px((room - fits as f32 * f32::from(CELL)) / (fits - 1) as f32);
    Fit {
        columns: fits - 1,
        cell: CELL,
        gap,
        inset: px(inset),
        glyph: CELL_EMOJI,
        touch: true,
    }
}

pub(super) fn sheet(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let menu = chat
        .menu
        .as_ref()
        .filter(|menu| menu.mode == Mode::Reactions)?;
    let close = cx.listener(|chat, _: &(), _window, cx| {
        chat.close_menu();
        cx.notify();
    });
    let fit = fit(chat, cx);
    let sheet = Rc::new(parts::sheet(chat, fit.columns));
    let seq = menu.seq;
    let picker = div()
        .id("chat-reaction-picker")
        .size_full()
        .flex()
        .flex_col()
        .child(parts::rail(chat, &sheet, fit, cx, theme, ladder))
        .child(parts::top(
            chat,
            seq,
            "chat-reaction-search".into(),
            fit,
            cx,
            theme,
            ladder,
        ))
        .children(parts::tones(chat, fit, cx, theme))
        .child(parts::list(chat, seq, &sheet, fit, cx, theme, ladder));
    Some(
        design::sheet("chat-picker-sheet", words::ADD_REACTION, ladder, theme)
            .detents(DETENTS)
            .on_dismiss(close)
            .child(picker)
            .into_any_element(),
    )
}

pub(super) fn cell(
    cell: Cell,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    theme: &Theme,
) -> AnyElement {
    div()
        .id(cell.id)
        .size(CELL)
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(match cell.mine {
            true => theme.accent,
            false => Hsla::transparent_black(),
        })
        .when(cell.mine, |cell| cell.bg(theme.accent_soft))
        .text_type(CELL_EMOJI)
        .role(Role::Button)
        .aria_label(words::react_with(&cell.emoji))
        .aria_toggled(cell.mine.into())
        .focusable()
        .on_click(press)
        .child(cell.glyph)
        .into_any_element()
}
