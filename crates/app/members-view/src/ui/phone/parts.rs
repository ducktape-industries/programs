//! What the roster and the member page draw the same way: the names a row and its page share, the
//! mark after the reader's own name, and the quiet and waiting lines.
use view::Div;
use view::design::{Ladder, space};
use view::prelude::*;

use crate::words;

pub(super) fn name_key(account: u64) -> String {
    format!("member-{account}-name")
}

pub(super) fn face_key(account: u64) -> String {
    format!("member-{account}-face")
}

pub(super) fn you(ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .flex_none()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(words::YOU)
}

/// One muted status line (the kit's `Quiet`): secondary, 16 all round.
// SDK gap: `quiet` at the ladder's sizes; the SDK builds it later
pub(super) fn quiet(
    id: &'static str,
    text: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    div()
        .id(id)
        .p(space::BLOCK)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text.into())
        .into_any_element()
}

pub(super) fn waiting(
    id: &'static str,
    text: &'static str,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    view::design::waiting(id, text, theme)
        .p(space::BLOCK)
        .text_type(ladder.secondary)
        .into_any_element()
}
