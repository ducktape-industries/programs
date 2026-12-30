//! Expo `app/account/index.tsx`: the Account screen. Its title row with the
//! network under it, the strip of panes (Account; Approvals, for a person; Notifications, Agents
//! and Policies, for an account; Invites), and the Account pane: who the seated key is and
//! its keys, what it runs, blocks and ends (`ui/trust.rs`), or what stands in for them.
//!
//! Reads the seat (`view.account`), the session (the network's name, this
//! device's key), the panes there are and the one shown, and the
//! create-account form. Writes the open pane (`select_section`), a new
//! account (`submit_create_account`) and a read again after a refusal
//! (`read_account`). "Add a device" is the phone shell's row, not this
//! view's (SPEC §7.4).
use view::design::{Kind as ButtonKind, Ladder, Nav, Orientation};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::agents;
use super::parts::{column, name_input, name_line, named, note, problem_of, quiet};
use crate::Settings;
use crate::queries::Seat;
use crate::state::Section;
use crate::ui::photo::Presses;
use crate::words;

const PAGE: &str = "settings/page";
const THIS_DEVICE: Words = crate::sentences::phone;

fn invites(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let inset = || div().px(design::space::BLOCK);
    let device = crate::ui::device_invite(view, cx, theme, ladder);
    let page = column("settings/invites").child(inset().child(device));
    if view.session.account.is_none() {
        return page.into_any_element();
    }
    let title = say!(add_computer);
    let head = design::section_head("settings/computer/head", title, ladder, theme);
    let computer = crate::ui::add_computer(cx, theme, ladder);
    let unused = crate::ui::unused_invites(view, cx, theme, ladder);
    page.child(head)
        .child(inset().child(computer))
        .children(unused.map(|unused| inset().child(unused)))
        .into_any_element()
}

pub(super) fn screen(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let section = view.shown();
    let pane = match section {
        Section::Account => account_pane(view, cx, ladder, theme),
        Section::Approvals => crate::ui::approvals::pane(view, cx, ladder, theme),
        Section::Notifications => crate::ui::rings::pane(view, cx, ladder, theme),
        Section::Agents => agents::pane(view, cx, ladder, theme),
        Section::Policies => crate::ui::policies::pane(view, cx, ladder, theme),
        Section::Invites => invites(view, cx, ladder, theme),
    };
    let page = design::page(PAGE, say!(account), Nav::Child, ladder, theme);
    let page = match words::network(&view.session) {
        Some(network) => page.caption(network.to_owned()),
        None => page,
    };
    page.child(strip(view, section, cx, ladder, theme))
        .children(crate::ui::led_nowhere(view, ladder, theme, cx))
        .child(
            div()
                .id("settings/scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .pb(design::space::BLOCK)
                .child(pane),
        )
}

fn strip(
    view: &Settings,
    shown: Section,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let sections = view.sections();
    let at = sections
        .iter()
        .position(|section| *section == shown)
        .unwrap_or_default();
    let picked = sections.clone();
    let strip = design::composite("settings/strip", Role::TabList, say!(account))
        .orientation(Orientation::Horizontal)
        .active(at, picked.len())
        .wrap()
        .on_move(cx.processor(move |v: &mut Settings, index: usize, _, cx| {
            v.select_section(picked[index], cx)
        }));
    let items = strip.items();
    let tabs = sections.into_iter().enumerate().map(|(index, section)| {
        let on = section == shown;
        let pick = items.click(index);
        let id = format!("settings/strip/{}", section.slug());
        items.placed(
            index,
            design::tab(id, section.label(), on, ladder, theme, pick).flex_none(),
            Role::Tab,
        )
    });
    design::wraps(strip.build(), ladder)
        .flex_none()
        .flex()
        .min_h(ladder.strip)
        .px(design::space::SM)
        .border_b_1()
        .border_color(theme.border)
        .when(!ladder.narrow, |strip| strip.overflow_x_scroll())
        .children(tabs)
}

pub(super) fn account_pane(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    match &*view.account {
        Loadable::Ready(Some(seat)) | Loadable::Reloading(Some(seat), _) => {
            seat_pane(view, seat, cx, ladder, theme).into_any_element()
        }
        Loadable::Ready(None) | Loadable::Reloading(None, _) => {
            no_account(view, ladder, theme).into_any_element()
        }
        Loadable::Failed(refusal) => {
            let retry = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.read_account(cx));
            design::refused(
                "settings/account",
                design::sentence(refusal),
                ladder,
                theme,
                retry,
            )
            .into_any_element()
        }
        Loadable::Idle | Loadable::Loading(_) => {
            let id = "settings/account/loading";
            let account = design::coming(id, words::READING, ladder, theme);
            let account = account.head(design::Lead::Face);
            let account = account.rows(design::Lead::Icon, design::placeholder::ROWS);
            account.build().into_any_element()
        }
    }
}

fn seat_pane(
    view: &Settings,
    seat: &Seat,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let pane = column("settings/account/data");
    match seat {
        Seat::Account(account) => pane
            .child(who(
                &account.name,
                words::about(account.number, &account.kind),
                view.accounts.faces().of(account.number),
                Some(crate::ui::photo::presses(
                    view,
                    account.number,
                    account.avatar.is_some(),
                    cx,
                    ladder,
                    theme,
                )),
                ladder,
                theme,
            ))
            .child(keys_head(account.keys.len(), ladder, theme))
            .children(crate::ui::keys::rows(
                view,
                &account.keys,
                cx,
                ladder,
                theme,
            ))
            .children(crate::ui::trust::sections(view, account, cx, ladder, theme)),
        Seat::Bare(key) => pane
            .child(who(
                say!(unregistered_key),
                say!(no_account_yet).into(),
                Wearer::unknown(),
                None,
                ladder,
                theme,
            ))
            .child(keys_head(1, ladder, theme))
            .child(crate::ui::keys::row(
                view,
                THIS_DEVICE.into(),
                key,
                crate::ui::keys::Stands::Alone,
                cx,
                ladder,
                theme,
            ))
            .child(create_account(view, cx, ladder, theme)),
        Seat::Stopped(stopped) => pane
            .child(who(
                &stopped.name,
                say!(key_of_agent).into(),
                view.accounts.faces().of(stopped.number),
                None,
                ladder,
                theme,
            ))
            .child(keys_head(1, ladder, theme))
            .child(crate::ui::keys::row(
                view,
                THIS_DEVICE.into(),
                &stopped.key,
                crate::ui::keys::Stands::Alone,
                cx,
                ladder,
                theme,
            ))
            .child(quiet(
                "settings/account/note",
                stopped.note.clone(),
                ladder,
                theme,
            )),
    }
}

fn no_account(view: &Settings, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    match view.session.account {
        Some(number) if !view.session.signer.is_empty() => quiet(
            "settings/account/none",
            say!(there_is_no_account_number, number),
            ladder,
            theme,
        ),
        _ => design::empty_state(
            "settings/account/empty",
            "user-round",
            say!(no_account),
            say!(reading_takes_no_account),
            ladder,
            theme,
        ),
    }
}

fn who(
    name: &str,
    about: String,
    wearer: Wearer,
    presses: Option<Presses>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id("settings/who")
        .flex()
        .flex_col()
        .gap(design::space::LG)
        .p(design::space::BLOCK)
        .child(named(
            design::face(wearer, ladder.avatar_detail, theme),
            name_line(name, ladder.big_title, ladder).id("settings/who/name"),
            about,
            ladder,
            theme,
        ))
        .children(presses.map(|presses| {
            div()
                .flex()
                .flex_col()
                .gap(design::space::SM)
                .child(presses.buttons)
                .children(presses.refused)
        }))
}

fn keys_head(count: usize, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    design::section_head("settings/keys", say!(keys), ladder, theme).child(count.to_string())
}

fn create_account(
    view: &Settings,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let form = &view.create_account;
    let problem = problem_of(form, words::CREATE_ACCOUNT.empty.said());
    let name = name_input(
        "settings/account/create/name",
        form,
        say!(account_name),
        words::CREATE_ACCOUNT.prompt.said(),
    )
    .on_submit(cx.listener(|v: &mut Settings, _: &(), _, cx| v.submit_create_account(cx)));
    let pressed =
        cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.submit_create_account(cx));
    let create = design::button(
        "settings/account/create/submit",
        if form.busy() {
            words::CREATE_ACCOUNT.busy.said()
        } else {
            words::CREATE_ACCOUNT.verb.said()
        },
        ladder,
        theme,
        pressed,
    )
    .kind(ButtonKind::Primary)
    .turns([
        words::CREATE_ACCOUNT.verb.said(),
        words::CREATE_ACCOUNT.busy.said(),
    ])
    .busy(form.busy());
    column("settings/account/create")
        .gap(design::space::SM)
        .p(design::space::BLOCK)
        .child(
            div()
                .id("settings/account/create/title")
                .role(Role::Heading)
                .aria_level(2)
                .text_type(ladder.body)
                .font_weight(FontWeight::MEDIUM)
                .child(say!(create_an_account)),
        )
        .child(note(say!(your_key_isnt_linked_to), theme.muted, ladder))
        .child(
            design::field(name, ladder, theme)
                .label(say!(account_name))
                .when_some(problem, design::Field::problem),
        )
        .child(div().flex().child(create))
}
