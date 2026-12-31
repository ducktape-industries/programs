//! Account and Notifications under a finger, with the same sheets as on a desktop.
use view::design::Ladder;
use view::prelude::*;

use crate::Settings;

mod account;
mod parts;

pub(crate) fn render(view: &Settings, ladder: &Ladder, cx: &mut Context<Settings>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let sheet = crate::ui::photo::sheet(view, cx, ladder, &theme)
        .or_else(|| crate::ui::name::sheet(view, cx, ladder, &theme))
        .or_else(|| crate::ui::keys::sheet(view, cx, ladder, &theme));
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
