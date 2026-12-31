//! The Accounts tab and one account.
use super::*;
use crate::accounts::AccountList;
use crate::decode::scheme;
use identity_role::{Account, Known};
use view::Rems;
use view::design::{Further, Ladder};

const DAY_SIDE: f32 = 21.;
const DAYS_PADDING: Rems = design::space::BLOCK;

pub(super) fn accounts(
    view: &Explorer,
    list: &AccountList,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let listed = match landed(&list.accounts) {
        Ok(listed) => listed,
        Err(Some(refusal)) => return failed(&design::sentence(&refusal), cx, theme, ladder),
        Err(None) => {
            let reads = say!(reading_accounts);
            return rows_to_come("explorer-accounts-loading", reads, theme, ladder);
        }
    };
    let refused = match listed.further() {
        Further::Refused(why) => Some(failed(&design::sentence(why), cx, theme, ladder)),
        Further::Ended | Further::Offered | Further::Reading => None,
    };
    let reads_on = listed.goes_on() & refused.is_none();
    let count = listed.rows().len() + usize::from(reads_on);
    let list = rows("explorer-accounts-list", say!(accounts), view).goes_on(reads_on);
    let list = list.ranged(
        count,
        |view, index| {
            let list = view.account_list.as_ref()?.get();
            let account = list.accounts.rows().get(index)?;
            Some(Route::Account(account.number))
        },
        |view, range| {
            if let Some(list) = &view.account_list {
                list.get().show(range);
            }
        },
        |view, range, _, theme| {
            let Some(list) = &view.account_list else {
                return Vec::new();
            };
            let list = list.get();
            let row = |index| match list.accounts.rows().get(index) {
                Some(account) => account_row(view, &list, account, theme),
                None => row(
                    "explorer-accounts-more".into(),
                    say!(reading_accounts).into(),
                    String::new(),
                    theme,
                )
                .child(design::reading("reading", say!(reading_accounts), theme)),
            };
            range.map(row).collect()
        },
    );
    let counted = view.counts.all();
    let counted = counted.map(|count| caption(words::accounts_in_all(count), theme));
    div()
        .id("explorer-accounts")
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .child(
            heading("explorer-accounts-heading", say!(accounts), counted, theme)
                .mr(design::bar_room(ladder.touch)),
        )
        .children(refused)
        .child(list.build(cx))
        .into_any_element()
}

fn account_row(
    view: &Explorer,
    list: &AccountList,
    account: &Known,
    theme: &Theme,
) -> Stateful<Div> {
    let name = view.called(account);
    let sent = list.sent_by(account.number);
    let face = design::face(view.wearer(account.number), design::size::AVATAR, theme);
    let kind = view.kind_of(account);
    let devices = say!(devices, account = account.keys as usize);
    let says = [
        Some(say!(
            number_number_kind_devices,
            number = account.number,
            kind,
            devices
        )),
        sent.map(words::tx_count),
    ];
    let says: Vec<String> = says.into_iter().flatten().collect();
    row(
        SharedString::from(format!("explorer-account-{}", account.number)).into(),
        name.clone(),
        says.join(", "),
        theme,
    )
    .child(face)
    .child(div().flex_1().truncate().child(name))
    .child(div().text_color(theme.muted).child(kind))
    .child(mono(format!("#{}", account.number)).text_color(theme.muted))
    .child(div().w(DEVICES_W).text_color(theme.muted).child(devices))
    .child(
        mono(sent.map_or_else(|| words::NO_COUNT.to_owned(), words::tx_count))
            .w(COUNT_W)
            .flex()
            .justify_end()
            .text_color(theme.muted),
    )
}

fn acted(
    view: &Explorer,
    page: &OpenAccount,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let acted = match landed(&page.acted) {
        Ok(acted) if !page.days.is_to_come() => acted,
        Err(Some(refusal)) => return failed(&design::sentence(&refusal), cx, theme, ladder),
        Ok(_) | Err(None) => {
            let reads = say!(reading_activity);
            return rows_to_come("explorer-activity-loading", reads, theme, ladder);
        }
    };
    let (none, more) = (acted.rows().is_empty(), acted.goes_on());
    if none {
        return quiet("explorer-no-activity", say!(no_activity_recorded), theme);
    }
    let list = rows(ACTIVITY, say!(activity), view).goes_on(more);
    let older = more.then(|| {
        let read =
            |view: &mut Explorer, _: &mut Window, cx: &mut Context<Explorer>| read_older(view, cx);
        div()
            .px(design::space::BLOCK)
            .py(design::space::SM)
            .child(press(
                "explorer-activity-older",
                say!(show_older),
                cx,
                theme,
                read,
            ))
    });
    div()
        .child(frame_rows(list, page).whole(view, cx, theme).build(cx))
        .children(older)
        .into_any_element()
}

fn days(page: &OpenAccount, cx: Cx, theme: &Theme, ladder: &Ladder) -> Option<AnyElement> {
    let sides = design::widths::SIDE + DAYS_PADDING * 2.;
    let room = days::Room {
        side: DAY_SIDE,
        beside: sides.to_pixels(cx.rem_size()) + design::bar_room(ladder.touch),
    };
    let days = days::days(page.days.drawn()?, room, ladder, theme, cx)?;
    Some(
        days.px(DAYS_PADDING)
            .py(design::space::LG)
            .into_any_element(),
    )
}

pub(super) fn account(
    view: &Explorer,
    page: &OpenAccount,
    cx: Cx,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let Some(account) = page.account() else {
        if let Some(refusal) = page.whole.failed() {
            return failed(&design::sentence(refusal), cx, theme, ladder);
        }
        if !page.is_no_one() {
            return page_to_come(
                "explorer-account-loading",
                say!(reading_account),
                theme,
                ladder,
            );
        }
        return empty_state(
            "explorer-no-account",
            "user-x",
            words::no_account(page.number),
            say!(no_account_has_this_number),
            ladder,
            theme,
        )
        .into_any_element();
    };
    let recorded = page
        .sent()
        .map(|total| caption(words::recorded(total), theme));
    let beside_the_name = div()
        .flex()
        .items_center()
        .gap(design::space::MD)
        .children(recorded)
        .children(newer(page.acted.newer(), cx, theme, ladder));
    let activity = div()
        .id("explorer-activity")
        .flex_1()
        .border_r_1()
        .border_color(theme.border)
        .child(heading(
            "explorer-activity-heading",
            say!(activity),
            Some(beside_the_name.into_any_element()),
            theme,
        ))
        .children(days(page, cx, theme, ladder))
        .child(acted(view, page, cx, theme, ladder));
    div()
        .id("explorer-account")
        .flex()
        .flex_col()
        .flex_1()
        .child(title(view, page, account, cx, theme))
        .child(
            div()
                .flex()
                .flex_1()
                .border_t_1()
                .border_color(theme.border)
                .child(activity)
                .child(side(view, page, account, cx, theme)),
        )
        .into_any_element()
}

fn title(
    view: &Explorer,
    page: &OpenAccount,
    account: &Account,
    cx: Cx,
    theme: &Theme,
) -> impl IntoElement {
    let known = Known::of(account);
    let name = view.called(&known);
    let about = say!(
        account_number_account_devices,
        number = account.number,
        account = view.kind_of(&known),
        keys = account.keys().len()
    );
    let face = design::face(view.wearer(account.number), PAGE_AVATAR, theme);
    div()
        .flex()
        .items_center()
        .gap(design::space::LG)
        .px(design::space::BLOCK)
        .py(design::space::LG)
        .child(face)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(design::space::XXS)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(design::space::SM)
                        .child(design::heading("explorer-title", name, 1, theme))
                        .children(blocked(page, &design::POINTER, theme)),
                )
                .child(
                    div()
                        .child(about)
                        .text_type(design::text::SECONDARY)
                        .text_color(theme.muted),
                ),
        )
        .child(div().flex_1())
        .children(view.dm_link(page).map(|link| open_dm(link, theme)))
        .children(copy_button(
            view,
            &Route::Account(account.number),
            cx,
            theme,
        ))
}

pub(super) fn blocked(page: &OpenAccount, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    let (id, ink, under) = ("explorer-blocked", theme.muted, theme.surface_raised);
    let badge = || design::badge(id, say!(blocked), ladder, ink, under);
    page.is_blocked().then(badge)
}

fn open_dm(link: String, theme: &Theme) -> AnyElement {
    let open = move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.host().open_link(&link);
    design::button(
        "explorer-open-dm",
        say!(open_dm),
        &design::POINTER,
        theme,
        open,
    )
    .kind(design::Kind::Outline)
    .into_any_element()
}

pub(super) fn key_id(
    view: &Explorer,
    index: usize,
    key: &identity_role::Key,
    cx: &Context<Explorer>,
    look: (&Ladder, &Theme),
) -> Div {
    let named = (format!("explorer-device-key-{index}"), say!(key_in_text));
    div()
        .flex()
        .items_center()
        .gap(design::space::XS)
        .child(mono(scheme(key.scheme)).flex_none())
        .child(super::short_hash(view, named, &key.key, cx, look))
}

pub(super) fn last_used(page: &OpenAccount, key: &identity_role::Key) -> Div {
    match page.last_signed(&key.key) {
        Some(last) => aged(last, words::last_used),
        None if page.knows_activity() => mono(say!(not_used_lately)),
        None => div(),
    }
}

fn side(
    view: &Explorer,
    page: &OpenAccount,
    account: &Account,
    cx: Cx,
    theme: &Theme,
) -> impl IntoElement {
    let look = (&design::POINTER, theme);
    let devices = account.keys().iter().enumerate().map(|(index, key)| {
        let label = key.label.clone().unwrap_or_else(|| words::device(index));
        div()
            .id(format!("explorer-device-{}", abi::hex(&key.key)))
            .flex()
            .flex_col()
            .justify_center()
            .h(ROW_H)
            .px(design::space::BLOCK)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(design::space::SM)
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(
                        last_used(page, key)
                            .flex_none()
                            .text_type(design::text::SECONDARY)
                            .text_color(theme.muted),
                    ),
            )
            .child(
                key_id(view, index, key, cx, look)
                    .text_type(design::text::SECONDARY)
                    .text_color(theme.muted),
            )
    });
    let devices: Vec<Stateful<Div>> = devices.collect();
    let used = page.programs_used();
    let used_heading = (!used.is_empty())
        .then(|| heading("explorer-used-heading", say!(programs_used), None, theme));
    let programs = used.into_iter().map(|(program, count)| {
        let sent = link(
            view,
            format!("explorer-used-{program}"),
            div().truncate().child(abi::shown_name(program).to_owned()),
            Route::Sent {
                account: page.number,
                program: program.to_owned(),
            },
            cx,
            theme,
        );
        div()
            .flex()
            .items_center()
            .gap(design::space::SM)
            .h(ROW_H)
            .px(design::space::BLOCK)
            .border_b_1()
            .border_color(theme.border)
            .child(div().flex_1().min_w_0().flex().child(sent))
            .child(
                mono(words::tx_count(count))
                    .flex_none()
                    .text_color(theme.muted),
            )
    });
    div()
        .id("explorer-account-side")
        .w(design::widths::SIDE)
        .flex_shrink_0()
        .child(heading(
            "explorer-devices-heading",
            say!(devices_heading),
            Some(caption(grouped(account.keys().len() as u64), theme)),
            theme,
        ))
        .children(devices)
        .children(used_heading)
        .children(programs)
}
