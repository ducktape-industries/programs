//! The phone's members: the Expo app's two members screens, one page of
//! the view's [`Pages`](view::design::Pages) at a time. The view's root
//! picks this tree once, for a finger (`window.touch()`); nothing in it
//! asks again. It draws on the SDK's touch look (`design::TOUCH`).
//!
//! - [`members`]: the roster, Expo `app/(tabs)/members/index.tsx`.
//! - [`member`]: one member, Expo `app/(tabs)/members/[number].tsx`.
//! - [`parts`]: what both screens draw the same way.
//!
//! Reads the model the desk reads ([`Members`]); writes only where the
//! reader is: the page stack, the filter, the chip, the cursor, and what they
//! ask about an account (`trust`).
use view::design::TOUCH;
use view::prelude::*;

use crate::{Members, Page};

mod member;
mod members;
mod parts;

pub(crate) fn render(view: &Members, cx: &mut Context<Members>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &TOUCH;
    let (page, back) = match *view.pages.top() {
        Page::Roster => (members::page(view, cx, ladder, &theme), false),
        Page::Member(number) => (member::page(view, number, cx, ladder, &theme), true),
        Page::Group(group) => (
            crate::owned::group_page(view, group, cx, ladder, &theme),
            true,
        ),
        Page::Policy(id) => (
            crate::owned::policy_page_of(view, id, cx, ladder, &theme),
            true,
        ),
    };
    let pops = back && view.visits.pops(view.pages.depth());
    let screen = div()
        .id("members")
        .flex()
        .flex_col()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .child(page);
    let screen = crate::trust::over(view, screen, cx, ladder, &theme);
    div()
        .id("members-root")
        .size_full()
        .when(pops || view.acts(), |root| {
            root.on_back(cx.listener(|view, _: &BackEvent, _, cx| match view.acts() {
                true => view.let_go(cx),
                false => view.back(cx),
            }))
        })
        .child(screen)
        .into_any_element()
}
