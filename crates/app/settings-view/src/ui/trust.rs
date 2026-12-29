//! The Account pane's sections under the keys, as both designs draw them: who can act as the reader
//! (`entrusted.rs`), running the network, whom the reader blocks, and deleting the account, with the dialog that asks for its name.
use trust_view::Dialog;
use view::accounts::Principal;
use view::design::{Kind, Ladder, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Settings;
use crate::queries::Account;
use crate::words;

pub(crate) fn sections(
    view: &Settings,
    account: &Account,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let network = design::network_called(&view.session.chain_id);
    let a_person = view
        .person()
        .is_some_and(|person| person.number == account.number);
    let mut sections = match a_person {
        true => super::entrusted::sections(view, network, cx, ladder, theme),
        false => Vec::new(),
    };
    sections.extend(running(view, network, cx, ladder, theme));
    sections.extend(blocked(view, cx, ladder, theme));
    if a_person {
        sections.extend(deleting(network, cx, ladder, theme));
    }
    sections
}

pub(super) fn head(
    id: &'static str,
    title: String,
    count: Option<String>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    match ladder.touch {
        true => design::section_head(id, title, ladder, theme)
            .children(count)
            .into_any_element(),
        false => div()
            .id(id)
            .pt(space::XL)
            .pb(space::XS)
            .border_b_1()
            .border_color(theme.border)
            .role(Role::Heading)
            .aria_level(2)
            .child(design::section_bar(
                design::row_title(title, ladder, theme),
                div()
                    .text_type(ladder.caption)
                    .text_color(theme.muted)
                    .children(count),
            ))
            .into_any_element(),
    }
}

pub(super) fn row(id: String, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    match ladder.touch {
        true => design::row(id, ladder, theme).min_h(ladder.row_tall),
        false => design::table_row(id, ladder, theme)
            .gap(space::LG)
            .py(space::SM),
    }
}

pub(super) fn said(line: String, ladder: &Ladder, theme: &Theme) -> Div {
    div()
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(line)
}

pub(super) fn refused(
    id: impl Into<ElementId>,
    problem: &str,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    design::alerted(div().id(id))
        .py(space::SM)
        .when(ladder.touch, |line| line.px(space::BLOCK))
        .text_type(ladder.small)
        .text_color(theme.danger)
        .child(problem.to_owned())
        .into_any_element()
}

fn running(
    view: &Settings,
    network: &str,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let Some((others, new)) = view.runs() else {
        return Vec::new();
    };
    let open = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.open_reports(cx));
    let lines = design::row_words(design::row_title(say!(reports), ladder, theme)).child(said(
        words::runs(others, new),
        ladder,
        theme,
    ));
    let reports = row("settings/running/reports".into(), ladder, theme)
        .child(lines)
        .child(
            design::button("settings/running/open", say!(reports), ladder, theme, open)
                .kind(Kind::Outline)
                .leads_to(view.reports_link()),
        );
    vec![
        head(
            "settings/running",
            words::running(network),
            None,
            ladder,
            theme,
        ),
        reports.into_any_element(),
    ]
}

fn blocked(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let blocked = view.blocked().filter(|blocked| !blocked.rows().is_empty());
    let Some((blocked, trust)) = blocked.zip(view.governed.trust.as_ref()) else {
        return Vec::new();
    };
    let trust = trust.get();
    let more = blocked.goes_on();
    let held = blocked.rows().len();
    let count = match more {
        true => format!("{held}+"),
        false => held.to_string(),
    };
    let mut section = vec![head(
        "settings/blocked",
        say!(blocked_accounts).into(),
        Some(count),
        ladder,
        theme,
    )];
    section.extend(blocked.rows().iter().flat_map(|(account, _)| {
        let account = *account;
        let name = view.accounts.names().spoken(&Principal::Account(account));
        let unblock =
            cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| v.unblock(account, cx));
        let id = format!("settings/blocked/{account}/unblock");
        let face = view.accounts.faces().of(account);
        let refused = trust.problem(account).map(|problem| {
            let id = format!("settings/blocked/{account}/refused");
            refused(id, problem, ladder, theme)
        });
        let row = row(format!("settings/blocked/{account}"), ladder, theme)
            .child(design::face(face, ladder.avatar, theme))
            .child(design::row_words(design::row_title(
                name.clone(),
                ladder,
                theme,
            )))
            .child(
                design::button(id, trust_view::words::UNBLOCK, ladder, theme, unblock)
                    .named(words::acts_on(&trust_view::words::UNBLOCK, &name))
                    .kind(Kind::Outline)
                    .enabled(!view.is_unblocking(account)),
            )
            .into_any_element();
        std::iter::once(row).chain(refused)
    }));
    let show = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.more_blocked(cx));
    let names = ("settings/blocked/more", say!(blocked_accounts_in_text));
    let more = design::show_more(blocked.further(), names, ladder, theme, show);
    section.extend(more.map(IntoElement::into_any_element));
    section
}

fn deleting(
    network: &str,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Vec<AnyElement> {
    let begin =
        cx.listener(|v: &mut Settings, _: &ClickEvent, window, cx| v.begin_delete(window, cx));
    let ends = said(words::what_deleting_ends(network), ladder, theme);
    vec![
        head(
            "settings/delete",
            say!(delete_account).into(),
            None,
            ladder,
            theme,
        ),
        row("settings/delete/row".into(), ladder, theme)
            .child(ends.flex_1().min_w_0())
            .child(
                design::button(
                    "settings/delete/begin",
                    say!(delete_account),
                    ladder,
                    theme,
                    begin,
                )
                .kind(Kind::Danger),
            )
            .into_any_element(),
    ]
}

pub(crate) fn over(
    view: &Settings,
    screen: impl IntoElement,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let open = view.governed.deleting.as_ref().zip(view.person());
    let dialog = open.map(|(deleting, account)| {
        let keep = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.keep_account(cx));
        let keep = design::button("settings/delete/keep", say!(cancel), ladder, theme, keep)
            .kind(Kind::Quiet)
            .enabled(!deleting.busy());
        let end = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.delete_account(cx));
        let end = design::button(
            "settings/delete/confirm",
            say!(delete_account),
            ladder,
            theme,
            end,
        )
        .kind(Kind::Danger)
        .enabled(view.may_delete())
        .busy(deleting.busy());
        let label = words::type_to_confirm(&account.name);
        let typed = Input::new("settings/delete/name", &deleting.typed, label.clone())
            .disabled(deleting.busy());
        let ends = words::what_a_delete_takes(account.standing_agents().count());
        let dialog = Dialog::new(
            "settings/delete/dialog",
            words::delete_whom(&account.name),
            ladder,
            theme,
        )
        .says(ends, ladder, theme);
        let dialog = match account.computers.len() {
            0 => dialog,
            computers => dialog.says(say!(delete_takes_computers, computers), ladder, theme),
        };
        dialog
            .says(say!(your_name_and_what_you), ladder, theme)
            .holds(design::field(typed, ladder, theme).label(label))
            .refused(
                deleting.problem.as_ref(),
                "settings/delete/refused",
                ladder,
                theme,
            )
            .verbs(keep, end)
    });
    let dismiss = cx.listener(|v: &mut Settings, _: &(), _, cx| v.keep_account(cx));
    trust_view::dialog_over(
        "settings/delete/over",
        screen,
        dialog,
        false,
        theme,
        dismiss,
    )
}
