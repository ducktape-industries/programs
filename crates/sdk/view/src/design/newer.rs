//! What stands at the end of a list's head while the list stands still and rows came above it: how many
//! came, and the press that brings them in.
use super::{Ladder, Said, grouped, hit, tall};
use crate::Div;
use crate::prelude::*;

/// The rows that came above those a list shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Newer {
    pub rows: usize,
    /// False where more came than were counted.
    pub is_all: bool,
    /// They were asked for, and are on their way.
    pub is_reading: bool,
}

impl Newer {
    fn show(&self) -> String {
        let rows = grouped(self.rows as u64);
        match self.is_all {
            true => says!(format!("Show {rows} new"), format!("새로 온 {rows}개 보기")),
            false => says!(
                format!("Show {rows}+ new"),
                format!("새로 온 {rows}개 이상 보기")
            ),
        }
    }
}

/// `id` is the press's and `of` what the rows are. It is one line of [`Ladder::caption`] text, which
/// makes no head taller as it comes; a screen reader is told once that there are new rows, not at each.
pub fn show_new(
    newer: Newer,
    (id, of): (&str, &str),
    ladder: &Ladder,
    theme: &Theme,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let show = newer.show();
    let height = ladder.caption.line.unwrap_or(ladder.caption.size);
    let told = Said::polite(says!(format!("New {of}"), format!("새 {of}")))
        .as_it_opens(format!("{id}-told"));
    let shows = hit(id.to_owned(), ladder.hit, height, px(0.), ladder)
        .role(Role::Button)
        .aria_label(says!(format!("{show} {of}"), format!("{of} {show}")));
    let (tone, shows) = match newer.is_reading {
        true => (theme.muted, shows.aria_disabled(true).aria_busy(true)),
        false => {
            let shows = shows.focusable().cursor_pointer().on_click(press);
            (theme.foreground, shows)
        }
    };
    div()
        .relative()
        .flex_none()
        .map(|line| tall(line, height, ladder))
        .flex()
        .items_center()
        .whitespace_nowrap()
        .text_type(ladder.caption)
        .text_color(tone)
        .child(show)
        .child(told)
        .child(shows)
}
