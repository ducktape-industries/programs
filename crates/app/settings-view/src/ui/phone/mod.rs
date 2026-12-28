//! Expo `app/account/index.tsx` and `src/account/Agents.tsx`: the Account
//! screen as the phone app draws it, the view's second design (owner
//! 2026-10-16: the phone gets its own screens; the model is shared).
//! `lib.rs` picks it once, when the window's pointer is a finger; nothing
//! under here asks again. It draws by the ladder of a finger the root hands it.
//!
//! It reads the state the desktop reads (`state.rs`), plus the sheet open
//! over it, and the words both designs show (`words.rs`); it writes only
//! through `actions.rs` and `trust.rs`. It never reaches into the desktop's `ui/` files.
//! One file per Expo source:
//! - `account.rs`: `app/account/index.tsx`, the screen and its Account pane;
//! - `agents.rs`: `src/account/Agents.tsx`, the Agents pane and its sheets;
//! - `parts.rs`: the Expo kit's pieces both draw.
use view::design::Ladder;
use view::prelude::*;

use crate::Settings;

mod account;
mod agents;
mod parts;

pub(crate) fn render(view: &Settings, ladder: &Ladder, cx: &mut Context<Settings>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let sheet = crate::ui::photo::sheet(view, cx, ladder, &theme)
        .or_else(|| crate::ui::name::sheet(view, cx, ladder, &theme))
        .or_else(|| crate::ui::keys::sheet(view, cx, ladder, &theme))
        .or_else(|| agents::sheet(view, cx, ladder, &theme))
        .or_else(|| crate::ui::policies::sheet(view, cx, ladder, &theme));
    let back = sheet.is_some() || view.governed.deleting.is_some();
    let screen = div()
        .id("settings")
        .relative()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .child(account::screen(view, cx, ladder, &theme))
        .children(sheet)
        .child(view.results.told(cx))
        .children(crate::ui::told_of_the_blocked(view, cx));
    let screen = crate::ui::trust::over(view, screen, cx, ladder, &theme);
    div()
        .id("settings/root")
        .size_full()
        .when(back, |root| {
            root.on_back(cx.listener(|v: &mut Settings, _: &BackEvent, _, cx| {
                match v.governed.deleting.is_some() {
                    true => v.keep_account(cx),
                    false => v.back(cx),
                }
            }))
        })
        .child(screen)
        .into_any_element()
}
