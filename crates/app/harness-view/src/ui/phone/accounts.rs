//! Model accounts under a finger: a full-width introduction and form, then each account's words
//! above its actions. A missing move leaves its place empty.
use view::design::{Ladder, fonts, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::parts::scroller;
use crate::Agents;
use crate::ui::accounts::{ABOUT, ORDER, Row, contents};

pub(super) fn page(
    view: &Agents,
    cx: &mut Context<Agents>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let content = contents(view, cx, theme, ladder, |account| {
        row(account, theme, ladder)
    });
    let paragraph = |words: &'static str| {
        div()
            .min_w_0()
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(words)
    };
    let intro = div()
        .id("accounts-intro")
        .flex()
        .flex_col()
        .gap(space::SM)
        .p(space::BLOCK)
        .child(paragraph(ABOUT))
        .child(paragraph(ORDER))
        .children(content.add)
        .children(content.problem)
        .children(content.form);
    let body = div()
        .w_full()
        .min_w_0()
        .flex_none()
        .flex()
        .flex_col()
        .child(intro)
        .child(content.list);
    super::page("accounts-page", "Model accounts", view, cx, theme, ladder)
        .child(scroller("accounts-scroll").child(body))
        .into_any_element()
}

fn row(account: Row, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let name = div()
        .font_family(fonts::FAMILY_MONO)
        .font_weight(FontWeight::MEDIUM)
        .text_type(ladder.secondary)
        .child(account.name);
    let added = div()
        .text_type(ladder.caption)
        .text_color(theme.muted)
        .child(account.added);
    let words = div()
        .flex()
        .flex_col()
        .child(name)
        .child(added)
        .child(account.state.text_type(ladder.secondary));
    let slots = [account.up, account.down, Some(account.remove)];
    let actions = div()
        .id(SharedString::from(format!(
            "account-actions-{}",
            account.key
        )))
        .flex()
        .children(slots.map(|button| div().flex_1().min_w_0().flex().flex_col().children(button)));
    design::row(
        SharedString::from(format!("account-{}", account.key)),
        ladder,
        theme,
    )
    .child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(space::SM)
            .child(words)
            .children(account.again)
            .child(actions),
    )
}
