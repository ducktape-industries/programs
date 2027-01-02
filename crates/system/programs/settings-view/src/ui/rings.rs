//! Notifications: what rings the account is chosen on the screen of the program that tells it, framed here.
use view::design::{Ladder, space};
use view::prelude::*;

use crate::Settings;

const MOST_H: view::Rems = design::rem(720.);

pub(crate) fn pane(view: &Settings, ladder: &Ladder, theme: &Theme) -> AnyElement {
    let chain = &view.session.chain_id;
    let screen = (view.tells.program()).and_then(|program| ducklink::mint(chain, program, &[]));
    if let Some(screen) = screen {
        return view::embed("settings/notifications", screen)
            .body()
            .fits()
            .shares_layer()
            .w_full()
            .max_h(MOST_H)
            .into_any_element();
    }
    let nobody_tells = view.tells.stands_empty();
    let said = div()
        .id("settings/notifications/none")
        .px(space::BLOCK)
        .py(space::LG)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(say!(nothing_here_tells_you));
    div()
        .children(nobody_tells.then_some(said))
        .into_any_element()
}
