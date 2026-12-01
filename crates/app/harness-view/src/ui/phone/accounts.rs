//! Model accounts under a finger: the accounts section the desktop draws, on a page of its own.
use view::design::Ladder;
use view::prelude::*;

use super::parts::scroller;
use crate::Agents;

pub(super) fn page(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    super::page("accounts-page", "Model accounts", view, cx, theme, ladder)
        .caption("the subscriptions and keys agents answer from")
        .child(
            scroller("accounts-scroll")
                .child(crate::ui::accounts::section(view, cx, theme, ladder)),
        )
        .into_any_element()
}
