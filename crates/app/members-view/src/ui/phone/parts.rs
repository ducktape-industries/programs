//! What the roster and the member page draw the same way, in the Expo
//! kit's shapes (mobile `src/kit/`) where the SDK's kit has no piece yet:
//! an account's name line and the quiet status line. Reads one
//! account's face.
use identity_contract::Face;
use view::design::{self, Ladder, Type, space};
use view::prelude::*;
use view::{Div, FontWeight};

use crate::words;

pub(super) fn name_key(account: u64) -> String {
    format!("member-{account}-name")
}

pub(super) fn face_key(account: u64) -> String {
    format!("member-{account}-face")
}

/// An account's name on one line in `role`, faint when it no longer acts,
/// with `you` after the reader's own: secondary, faint, regular, two
/// spaces on (`index.tsx:57-60`, `[number].tsx:84-88`).
pub(super) fn name_line(row: &Face, me: bool, role: Type, ladder: &Ladder, theme: &Theme) -> Div {
    design::wraps(div(), ladder)
        .flex()
        .items_baseline()
        .min_w_0()
        .text_type(role)
        .when(design::note(&row.kind).is_some(), |line| {
            line.text_color(theme.muted)
        })
        .child(
            design::one_line(div(), ladder)
                .min_w_0()
                .child(row.name.clone()),
        )
        .when(me, |line| {
            line.child(
                div()
                    .flex_none()
                    .text_type(ladder.secondary)
                    .font_weight(FontWeight::NORMAL)
                    .text_color(theme.muted)
                    .child(format!("  {}", words::YOU)),
            )
        })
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
