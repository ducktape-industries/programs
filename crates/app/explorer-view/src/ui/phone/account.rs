//! One account over the root, named by the page's head alone: its face and what it is, its figures,
//! its devices and when each last signed, the programs it used and what it signed. Reads the accounts
//! and the account's own page (`OpenAccount`); writes the route (a chip, a row).
use view::design::{mono, space};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, Rems, Stateful};

use crate::account::{OpenAccount, place_of};
use crate::decode::{grouped, plural};
use crate::state::landed;
use crate::ui::accounts::{blocked, key_id, last_used};
use crate::ui::{ACTIVITY, days, newer};
use crate::words;
use crate::{Cx, Explorer, Route};

use super::Look;
use super::parts::{
    Fact, Who, aside, column, copy_link, empty, ends_with, facts, frame_line, in_the_tail,
    list_row, over, quiet, refused, scroller, section, title_and_caption, tx_line,
};

const DAY_SIDE: f32 = 17.;
const CHIP_H: Rems = design::rem(32.);
const CHIP_COUNT_TEXT: Pixels = px(11.);

pub(super) fn account(view: &Explorer, number: u64, cx: Cx, k: &Look) -> AnyElement {
    let opened = view.account_page(number).map(Entity::get);
    let opened = opened.as_deref();
    let Some((opened, account)) = opened.and_then(|page| Some((page, page.account()?))) else {
        return over("explorer-account", format!("Account {number}"), view, cx, k)
            .child(missing(opened, number, cx, k))
            .into_any_element();
    };
    let kind = view.kind_of(account);
    let copy = copy_link(view, &Route::Account(number), cx, k);
    let page = over("explorer-account", account.card.name.clone(), view, cx, k)
        .caption(format!("account {number}"));
    let page = match view.dm_link(opened) {
        Some(link) => page.trailing(open_dm(link, k)),
        None => page,
    };
    let page = match copy {
        Some(copy) => page.trailing(copy),
        None => page,
    };
    page.child(
        scroller("explorer-page")
            .child(head(opened, account, view.wearer(account), &kind, k))
            .child(figures(opened, account, k))
            .children(devices(view, opened, account, cx, k))
            .children(programs_used(opened, cx, k))
            .children(activity(view, opened, cx, k)),
    )
    .into_any_element()
}

fn open_dm(link: String, k: &Look) -> AnyElement {
    design::icon_button(
        "explorer-open-dm",
        design::icon("message-square", k.ladder.icon),
        words::OPEN_DM,
        &k.ladder,
        &k.theme,
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.host().open_link(&link),
    )
    .into_any_element()
}

fn missing(page: Option<&OpenAccount>, number: u64, cx: Cx, k: &Look) -> AnyElement {
    if let Some(refusal) = page.and_then(|page| page.whole.failed()) {
        return refused(&design::sentence(refusal), cx, k);
    }
    if !page.is_some_and(OpenAccount::is_no_one) {
        return crate::ui::page_to_come(
            "explorer-account-loading",
            words::READING_ACCOUNT,
            &k.theme,
            &k.ladder,
        );
    }
    empty(
        "explorer-no-account",
        "user-x",
        words::no_account(number),
        words::NO_ACCOUNT_HERE,
        k,
    )
}

fn head(
    page: &OpenAccount,
    account: &identity_contract::Account,
    wearer: Wearer,
    kind: &str,
    k: &Look,
) -> Div {
    let devices = plural(account.keys().len() as u64, "device", "devices");
    div()
        .flex()
        .items_center()
        .gap(space::LG)
        .p(space::BLOCK)
        .child(design::face(wearer, k.ladder.avatar_detail, &k.theme))
        .child(
            mono(format!("{kind} · {devices}"))
                .flex_1()
                .min_w_0()
                .whitespace_normal()
                .text_type(k.ladder.caption)
                .text_color(k.theme.muted),
        )
        .children(blocked(page, &k.ladder, &k.theme))
}

fn figures(page: &OpenAccount, account: &identity_contract::Account, k: &Look) -> Stateful<Div> {
    let total = page.sent();
    facts(
        "explorer-account-facts",
        vec![
            Fact {
                key: "transactions",
                label: "Transactions",
                value: total.map_or_else(|| words::NO_VALUE.to_owned(), grouped),
                caption: Some("recorded".into()),
            },
            Fact {
                key: "devices",
                label: "Devices",
                value: grouped(account.keys().len() as u64),
                caption: None,
            },
        ],
        k,
    )
}

fn devices(
    view: &Explorer,
    page: &OpenAccount,
    account: &identity_contract::Account,
    cx: Cx,
    k: &Look,
) -> Vec<AnyElement> {
    let keys = account.keys();
    let head = section(
        "explorer-devices-heading",
        "Devices",
        Some(aside(grouped(keys.len() as u64), k)),
        k,
    );
    let rows = keys.iter().enumerate().map(|(index, key)| {
        let label = key.label.clone().unwrap_or_else(|| words::device(index));
        let used = in_the_tail(last_used(page, key), k);
        let row = list_row(
            SharedString::from(format!("explorer-device-{}", abi::hex(&key.key))),
            k,
        )
        .child(design::lead(
            design::icon("key-round", k.ladder.icon_row).text_color(k.theme.muted),
        ));
        let words = title_and_caption(
            design::one_line(div(), &k.ladder).child(label),
            key_id(view, index, key, cx, (&k.ladder, &k.theme))
                .text_type(k.ladder.caption)
                .text_color(k.theme.muted),
        );
        ends_with(row, words, used, k).into_any_element()
    });
    std::iter::once(head.into_any_element())
        .chain(rows)
        .collect()
}

fn programs_used(page: &OpenAccount, cx: Cx, k: &Look) -> Option<Div> {
    let used = page.programs_used();
    let used_none = used.is_empty() & !page.reads_used();
    if used_none {
        return None;
    }
    let chips = used
        .into_iter()
        .map(|(program, count)| chip(program.to_owned(), count, cx, k));
    Some(
        div()
            .child(section("explorer-used-heading", "Programs used", None, k))
            .child(
                div()
                    .id("explorer-used")
                    .min_h(CHIP_H + space::SM * 2.)
                    .flex()
                    .gap(space::SM)
                    .py(space::SM)
                    .px(space::BLOCK)
                    .overflow_x_scroll()
                    .children(chips),
            ),
    )
}

fn chip(program: String, count: u64, cx: Cx, k: &Look) -> Div {
    let route = Route::Transactions(Some(program.clone()));
    let go = cx.listener(move |view: &mut Explorer, _: &ClickEvent, window, cx| {
        view.go_in(route.clone(), window, cx)
    });
    let count = words::tx_count(count);
    div()
        .relative()
        .flex_none()
        .h(CHIP_H)
        .flex()
        .items_center()
        .px(space::MD)
        .border_1()
        .border_color(k.theme.border_strong)
        .text_type(k.ladder.secondary)
        .whitespace_nowrap()
        .child(abi::shown_name(&program).to_owned())
        .child(
            mono(format!("  {count}"))
                .text_size(CHIP_COUNT_TEXT)
                .text_color(k.theme.muted),
        )
        .child(
            design::hit(
                SharedString::from(format!("explorer-used-{program}")),
                k.ladder.hit,
                CHIP_H,
                px(1.),
                &k.ladder,
            )
            .role(Role::Button)
            .aria_label(format!("{program}, {count}"))
            .focusable()
            .on_click(go),
        )
}

fn activity(view: &Explorer, page: &OpenAccount, cx: Cx, k: &Look) -> Vec<AnyElement> {
    let recorded = page.sent().map(words::recorded);
    let head = section(
        "explorer-activity-heading",
        "Activity",
        recorded.map(|recorded| aside(recorded, k)),
        k,
    )
    .children(newer(page, cx, &k.theme, &k.ladder));
    let landed = landed(&page.acted).and_then(|acted| match &page.rows {
        _ if acted.rows().is_empty() => Ok(false),
        Loadable::Ready(_) | Loadable::Reloading(_, _) => Ok(true),
        Loadable::Failed(refusal) => Err(Some(refusal.clone())),
        Loadable::Idle | Loadable::Loading(_) => Err(None),
    });
    let landed = match page.days.is_to_come() {
        true => landed.and(Err(None)),
        false => landed,
    };
    let room = days::Room {
        side: DAY_SIDE,
        beside: (space::BLOCK * 2.).to_pixels(k.rem),
    };
    let days = page.days.drawn().and_then(|of| {
        let days = days::days(of, room, &k.ladder, &k.theme, cx)?;
        Some(days.flex_none().px(space::BLOCK).py(space::MD))
    });
    let list = match landed {
        Ok(false) => quiet("explorer-no-activity", words::NO_ACTIVITY, k),
        Ok(true) => column(
            ACTIVITY,
            page.newest()
                .map(|frame| match page.tx_at(place_of(frame)) {
                    Some(tx) => tx_line(view, tx, Who::Block, cx, k),
                    None => frame_line(view, frame, cx, k),
                })
                .collect(),
        )
        .into_any_element(),
        Err(Some(refusal)) => refused(&design::sentence(&refusal), cx, k),
        Err(None) => crate::ui::rows_to_come(
            "explorer-activity-loading",
            words::READING_ACTIVITY,
            &k.theme,
            &k.ladder,
        ),
    };
    let days = days.map(IntoElement::into_any_element);
    [Some(head.into_any_element()), days, Some(list)]
        .into_iter()
        .flatten()
        .collect()
}
