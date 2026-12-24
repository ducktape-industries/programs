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
use view::design::{Nav, TOUCH};
use view::prelude::*;

use crate::owned::{Owned, group_page, policy_page_of};
use crate::{Members, words};

mod member;
mod members;
mod parts;

pub(crate) fn over_the_roster(view: &Members, cx: &Context<Members>) -> Nav {
    let depth = view.pages.depth();
    let back = cx.listener(|view: &mut Members, _: &ClickEvent, _, cx| view.step_back(cx));
    if !view.visits.landed_on(depth) {
        return Nav::back(depth, back);
    }
    let show = cx.listener(|view: &mut Members, _: &ClickEvent, _, cx| view.show_roster(cx));
    Nav::landed(depth, back, words::MEMBERS, show)
}

pub(crate) fn render(view: &Members, cx: &mut Context<Members>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &TOUCH;
    let page = match (&view.owned, view.member()) {
        (Owned::Group(group), _) => group_page(view, group, cx, ladder, &theme),
        (Owned::Policy(id, policy), _) => policy_page_of(view, *id, policy, cx, ladder, &theme),
        (Owned::Nothing, Some(member)) => member::page(view, member, cx, ladder, &theme),
        (Owned::Nothing, None) => members::page(view, cx, ladder, &theme),
    };
    let pops = view.visits.pops(view.pages.depth());
    let screen = div()
        .id("members")
        .flex()
        .flex_col()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .child(page);
    let screen = crate::trust::over(view, screen, ladder, &theme);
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
