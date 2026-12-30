//! One of the reader's own pages over the roster.
use view::design::{self, Ladder, space};
use view::prelude::*;

use super::over_the_roster;
use crate::{Members, Own};

pub(super) fn page(
    view: &Members,
    own: &Own,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let nav = over_the_roster(view, cx);
    let pane = crate::ui::own_pane(view, own.page, cx, ladder, theme);
    design::page("members-own", own.title.said(), nav, ladder, theme)
        .child(
            div()
                .id("members-own-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pb(space::BLOCK)
                .children(pane),
        )
        .into_any_element()
}
