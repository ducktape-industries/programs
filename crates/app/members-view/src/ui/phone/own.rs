//! The reader’s approvals over the roster.
use view::design::{self, Ladder, space};
use view::prelude::*;

use super::over_the_roster;
use crate::Members;

pub(super) fn page(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let nav = over_the_roster(view, cx);
    let pane = crate::ui::approvals::pane(view, cx, ladder, theme);
    design::page("members-own", say!(approvals), nav, ladder, theme)
        .child(
            div()
                .id("members-own-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pb(space::BLOCK)
                .child(pane),
        )
        .into_any_element()
}
