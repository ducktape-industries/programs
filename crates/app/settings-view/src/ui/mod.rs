//! The Account screen: a menu (Account, Notifications, My agents, Policies, Invites) at the left, or on
//! top where the body is narrow, and the one pane it has open. `render` reads the state and changes
//! nothing; presses land in `actions.rs`.
use view::prelude::*;
use view::{Div, FontWeight, Paged, Stateful};

use crate::Settings;
use crate::queries::Seat;
use crate::state::{COPY_DEVICE_INVITE, DeviceInviting, Form, InvitePart, MadeInvite, Section};
use crate::words;
use view::design::{Ladder, Orientation};

mod account;
mod entrusted;
pub(crate) mod keys;
pub(crate) mod name;
pub(crate) mod phone;
pub(crate) mod photo;
mod policies;
pub(crate) mod rings;
mod shared;
pub(crate) mod trust;

pub(crate) fn render(view: &Settings, ladder: &Ladder, cx: &mut Context<Settings>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let section = view.shown();
    let body = match section {
        Section::Account => account::account(view, cx, &theme, ladder),
        Section::Notifications => div()
            .mx(-design::space::BLOCK)
            .child(rings::pane(view, cx, ladder, &theme))
            .into_any_element(),
        Section::Agents => account::agents_pane(view, cx, &theme, ladder),
        Section::Policies => div()
            .mx(-design::space::BLOCK)
            .child(policies::pane(view, cx, ladder, &theme))
            .into_any_element(),
        Section::Invites => invites(view, cx, &theme, ladder),
    };
    let sheet = photo::sheet(view, cx, ladder, &theme)
        .or_else(|| name::sheet(view, cx, ladder, &theme))
        .or_else(|| keys::sheet(view, cx, ladder, &theme))
        .or_else(|| policies::sheet(view, cx, ladder, &theme));
    let is_on_top = design::one_page(design::widths::COLUMN, cx);
    let screen = div()
        .id("settings")
        .relative()
        .flex()
        .when(is_on_top, |screen| screen.flex_col())
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(design::text::BODY)
        .child(nav(view, section, is_on_top, cx, &theme))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .flex_col()
                .children(led_nowhere(view, ladder, &theme, cx))
                .child(
                    div()
                        .id("settings/scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .px(design::space::BLOCK)
                        .py(design::space::BLOCK)
                        .child(
                            column("settings/pane")
                                .gap_0()
                                .child(
                                    design::heading("settings/title", section.label(), 1, &theme)
                                        .pb(design::space::LG),
                                )
                                .child(body),
                        ),
                ),
        )
        .children(sheet)
        .child(view.results.told(cx))
        .children(told_of_the_blocked(view, cx));
    trust::over(view, screen, cx, ladder, &theme)
}

pub(crate) fn led_nowhere(
    view: &Settings,
    ladder: &Ladder,
    theme: &Theme,
    cx: &Context<Settings>,
) -> Option<Div> {
    let route = view.nowhere.as_deref()?;
    let dismiss =
        cx.listener(|view: &mut Settings, _: &ClickEvent, _, cx| view.puts_nowhere_away(cx));
    Some(design::opens_nothing(route, ladder, theme, dismiss))
}

pub(crate) fn told_of_the_blocked(view: &Settings, cx: &App) -> Option<Stateful<Div>> {
    trust_view::told(view.governed.trust.as_ref()?, cx)
}

fn nav(
    view: &Settings,
    shown: Section,
    is_on_top: bool,
    cx: &mut Context<Settings>,
    theme: &Theme,
) -> Stateful<Div> {
    let theme = *theme;
    let sections = view.sections();
    let at = sections
        .iter()
        .position(|section| *section == shown)
        .unwrap_or_default();
    let picked = sections.clone();
    let nav = design::composite("settings/nav", Role::TabList, say!(settings))
        .orientation(match is_on_top {
            true => Orientation::Horizontal,
            false => Orientation::Vertical,
        })
        .active(at, sections.len())
        .wrap()
        .on_move(cx.processor(move |v: &mut Settings, index: usize, _, cx| {
            v.select_section(picked[index], cx)
        }));
    let items = nav.items();
    nav.build()
        .flex_none()
        .flex()
        .map(|nav| match is_on_top {
            true => nav.flex_wrap().py(design::space::SM).border_b_1(),
            false => nav
                .w(design::widths::COLUMN)
                .flex_col()
                .py(design::space::LG)
                .border_r_1(),
        })
        .gap(design::space::HAIR)
        .px(design::space::SM)
        .border_color(theme.border)
        .children(
            sections
                .into_iter()
                .enumerate()
                .map(move |(index, section)| {
                    let on = section == shown;
                    let tab = div()
                        .id(format!("settings/nav/{}", section.slug()))
                        .h(design::size::CONTROL)
                        .px(design::space::LG)
                        .flex()
                        .items_center()
                        .text_color(if on { theme.foreground } else { theme.muted })
                        .when(on, |item| item.bg(theme.surface_raised))
                        .when(!on, |item| {
                            item.hover(move |style| style.text_color(theme.foreground))
                        })
                        .aria_selected(on)
                        .child(section.label());
                    items.item(index, tab, Role::Tab)
                }),
        )
}

fn invites(
    view: &Settings,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let page = column("settings/network/body")
        .gap_0()
        .child(device_invite(view, cx, theme, ladder));
    if view.session.account.is_none() {
        return page.into_any_element();
    }
    page.child(group(
        "settings/computer/head",
        say!(add_computer),
        None,
        theme,
    ))
    .child(add_computer(cx, theme, ladder))
    .children(unused_invites(view, cx, theme, ladder))
    .into_any_element()
}

pub(crate) fn add_computer(
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let opens = cx.listener(|view: &mut Settings, _: &ClickEvent, _, cx| view.add_computer(cx));
    let button = design::button(
        "settings/computer/add",
        say!(add_it_in_nodes),
        ladder,
        theme,
        opens,
    );
    design::setting_row(
        "settings/computer",
        say!(with_one_line),
        say!(server_or_another_computer_agents),
        button.kind(design::Kind::Outline),
        ladder,
        theme,
    )
}

const DEVICE_INVITE_CODE: f32 = 336.;
const DEVICE_INVITE_WORDS: view::Rems = design::rem(260.);

fn invite_maker(
    view: &Settings,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let make = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.make_device_invite(cx));
    let device = &view.device;
    let network = words::network(&view.session);
    let (title, about, kind) = match view.meeting.leads_nobody() {
        true => (
            say!(make_invite_anyway),
            words::only_by_address(network),
            design::Kind::Outline,
        ),
        false => (
            say!(invite_person_or_device),
            say!(for_someone_new_or_another).to_owned(),
            design::Kind::Primary,
        ),
    };
    design::setting_row(
        "settings/device-invite/make",
        title,
        about,
        design::button(
            "settings/device-invite/button",
            match device.makes() {
                true => say!(making),
                false => say!(make_invite),
            },
            ladder,
            theme,
            make,
        )
        .kind(kind)
        .turns([say!(make_invite), say!(making)])
        .busy(device.makes())
        .enabled((device.out.is_none() & !view.meeting.is_reading()) | device.makes()),
        ladder,
        theme,
    )
}

/// Invites' device invite: make one, and the one made with its copy and its withdraw.
pub(crate) fn device_invite(
    view: &Settings,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let device = &view.device;
    let network = words::network(&view.session);
    let shown = meeting_view::ui::Shown {
        chain: &view.session.chain_id,
        reader: view.session.account,
        ladder,
        theme,
    };
    let missing = meeting_view::ui::missing(&view.meeting, network, shown, cx)
        .map(|missing| missing.pb(design::space::XL));
    let row = match device.makes_none {
        true => design::setting_row(
            "settings/device-invite/makes-none",
            say!(invite_person_or_device),
            say!(this_device_makes_no_invites),
            div(),
            ladder,
            theme,
        ),
        false => invite_maker(view, cx, theme, ladder),
    };
    let problem = (device.refused(InvitePart::Made))
        .filter(|_| !device.makes_none)
        .map(|said| refusal_line("device-invite", said, theme).my(design::space::SM));
    let made = (device.made.as_ref()).map(|made| {
        let is_going_by_us = device.withdraws(&made.invite.key);
        let is_used = made.used && !is_going_by_us;
        let is_stale = made.leads_nobody && view.meeting.stands();
        match (is_used, is_stale) {
            (true, _) => used_invite(ladder, theme),
            (false, true) => stale_invite(network, ladder, theme),
            (false, false) => made_invite(device, made, cx, ladder, theme),
        }
    });
    column("settings/device-invite")
        .gap_0()
        .children(missing)
        .child(row)
        .children(problem)
        .children(made)
}

/// The invites made before that nobody used, last on the page since they are read after it stands.
pub(crate) fn unused_invites(
    view: &Settings,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let device = &view.device;
    let standing = device.standing.as_ref()?;
    if let Some(refusal) = standing.failed() {
        let said = design::sentence(refusal);
        let retry =
            cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.device_invites_again(cx));
        let id = "settings/device-invites";
        let refused = design::refused(id, said, ladder, theme, retry).px_0();
        return Some(refused.into_any_element());
    }
    let is_read = !standing.is_loading();
    let leads_nobody = view.meeting.leads_nobody();
    is_read.then(|| standing_invites((standing, leads_nobody), device, cx, theme, ladder))
}

fn made_invite(
    device: &DeviceInviting,
    made: &MadeInvite,
    cx: &mut Context<Settings>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let copy = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.copy_device_invite(cx));
    let key = made.invite.key.clone();
    let withdraw = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
        v.withdraw_device_invite(key.clone(), cx)
    });
    let answer = device.answers.of(COPY_DEVICE_INVITE, cx);
    let refused = device.uncopied.clone();
    let verbs = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .child(
            design::button(
                COPY_DEVICE_INVITE,
                match made.code.is_some() {
                    true => say!(copy_invite_link),
                    false => say!(copy_invite),
                },
                ladder,
                theme,
                copy,
            )
            .kind(design::Kind::Outline)
            .result(say!(copied), answer),
        )
        .child(
            design::button(
                "settings/device-invite/withdraw",
                match device.withdraws(&made.invite.key) {
                    true => say!(withdrawing),
                    false => say!(withdraw),
                },
                ladder,
                theme,
                withdraw,
            )
            .kind(design::Kind::Outline)
            .turns([say!(withdraw), say!(withdrawing)])
            .busy(device.withdraws(&made.invite.key))
            .enabled(device.out.is_none() | device.withdraws(&made.invite.key)),
        );
    let title = |title: &'static str| {
        design::section_head("settings/device-invite/made-label", title, ladder, theme).px_0()
    };
    let line = |id: &str, text: &str| said(id, text, ladder, theme);
    let once = line(
        "settings/device-invite/once",
        say!(works_once_for_one_device),
    );
    let shown = match &made.code {
        Some(code) => div()
            .flex()
            .flex_wrap()
            .justify_center()
            .items_start()
            .gap(design::space::LG)
            .child(code.drawn(
                "settings/device-invite/code",
                say!(invite_as_qr_code),
                px(shared::side(DEVICE_INVITE_CODE, cx)),
            ))
            .child(
                design::room(column("settings/device-invite/words"), DEVICE_INVITE_WORDS)
                    .child(title(say!(scan_with_phone)))
                    .child(line(
                        "settings/device-invite/scan",
                        say!(once_ducktape_is_on_phone),
                    ))
                    .child(once)
                    .child(verbs)
                    .child(line(
                        "settings/device-invite/send",
                        say!(send_link_when_phone_is),
                    )),
            ),
        None => div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .child(title(say!(made)))
            .child(once)
            .child(
                div()
                    .id("settings/device-invite/text")
                    .p(design::space::LG)
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .font_family(design::fonts::FAMILY_MONO)
                    .text_size(design::text::SECONDARY)
                    .child(made.invite.text.clone()),
            )
            .child(verbs),
    };
    column("settings/device-invite/made")
        .py(design::space::MD)
        .child(shown)
        .children(refused.map(|why| {
            design::alerted(secondary("settings/device-invite/copied", why, theme))
                .text_color(theme.danger)
                .motion(view::design::arrives())
        }))
}

fn used_invite(ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(design::space::HAIR)
        .child(
            design::row_title(say!(this_invite_is_used_up), ladder, theme)
                .id("settings/device-invite/used-label"),
        )
        .child(said(
            "settings/device-invite/used-why",
            say!(device_came_in_with_it),
            ladder,
            theme,
        ));
    design::announced(div().id("settings/device-invite/used"))
        .flex()
        .items_start()
        .gap(design::space::SM)
        .my(design::space::MD)
        .p(design::space::LG)
        .bg(theme.success_soft)
        .child(design::icon("check", ladder.icon_row).text_color(theme.success))
        .child(words)
}

fn stale_invite(network: Option<&str>, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let why = words::made_before_a_server(network);
    let name = "settings/device-invite/stale";
    let stale =
        meeting_view::ui::warned(name, say!(this_invite_brings_nobody_in), why, ladder, theme);
    design::announced(stale).my(design::space::MD)
}

fn standing_invites(
    (standing, leads_nobody): (&Paged<Vec<u8>, Settings>, bool),
    device: &DeviceInviting,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let rows: Vec<Stateful<Div>> = (standing.rows().iter())
        .filter(|key| device.lists(key))
        .map(|key| {
            let shown: String = key.iter().take(6).map(|b| format!("{b:02x}")).collect();
            let invite = say!(invite_shown, shown = design::spelled(&shown));
            let withdrawn = key.clone();
            let withdraw = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
                v.withdraw_device_invite(withdrawn.clone(), cx)
            });
            let id = format!("settings/device-invites/{shown}");
            let verb = match device.withdraws(key) {
                true => say!(withdrawing),
                false => say!(withdraw),
            };
            div()
                .id(id.clone())
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(design::space::SM)
                .child(
                    div()
                        .font_family(design::fonts::FAMILY_MONO)
                        .text_size(design::text::SECONDARY)
                        .child(format!("{shown}…")),
                )
                .child(
                    design::button(format!("{id}/withdraw"), verb, ladder, theme, withdraw)
                        .named(words::acts_on(verb, &invite))
                        .kind(design::Kind::Outline)
                        .turns([say!(withdraw), say!(withdrawing)])
                        .busy(device.withdraws(key))
                        .enabled(device.out.is_none() | device.withdraws(key)),
                )
        })
        .collect();
    let none = match device.made.is_some() {
        true => say!(no_other_invite_of_yours),
        false => say!(no_invite_of_yours_stands),
    };
    let none = (rows.is_empty()).then(|| secondary("settings/device-invites/none", none, theme));
    let dead = (leads_nobody & !rows.is_empty()).then(|| {
        let words = say!(these_bring_nobody_in_either);
        said("settings/device-invites/lead-nobody", words, ladder, theme)
    });
    let problem = (device.refused(InvitePart::Unused))
        .map(|said| refusal_line("device-invites", said, theme));
    let more = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.more_device_invites(cx));
    let names = ("settings/device-invites/more", say!(unused_invites_in_text));
    let more = design::show_more(standing.further(), names, ladder, theme, more);
    let more = more.map(|more| more.px_0());
    let stale = standing.stale().map(|why| {
        let again = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| {
            v.device_invites_again(cx);
        });
        let id = "settings/device-invites/kept";
        design::refused(id, design::sentence(why), ladder, theme, again).px_0()
    });
    let (label, title) = ("settings/device-invites/label", say!(unused_invites));
    column("settings/device-invites")
        .py(design::space::MD)
        .child(match ladder.touch {
            true => design::section_head(label, title, ladder, theme).px_0(),
            false => group(label, title, None, theme),
        })
        .children(none)
        .children(dead)
        .children(rows)
        .children(problem)
        .children(stale)
        .children(more)
        .into_any_element()
}

fn group(id: impl Into<String>, title: &str, count: Option<usize>, theme: &Theme) -> Stateful<Div> {
    let ladder = &design::POINTER;
    div()
        .id(id.into())
        .pt(design::space::XL)
        .pb(design::space::XS)
        .border_b_1()
        .border_color(theme.border)
        .role(Role::Heading)
        .aria_level(2)
        .child(design::section_bar(
            design::row_title(title.to_owned(), ladder, theme),
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .children(count.map(|count| count.to_string())),
        ))
}

fn column(id: impl Into<String>) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .flex_col()
        .gap(design::space::SM)
        .w_full()
}

fn problem(key: &str, form: &Form, empty: &str, theme: &Theme) -> Option<Stateful<Div>> {
    let problem = form.problem()?;
    Some(refusal_line(key, &words::problem_text(problem, empty), theme).my(design::space::SM))
}

fn refusal_line(key: &str, sentence: &str, theme: &Theme) -> Stateful<Div> {
    design::alerted(div().id(format!("settings/{key}/refused")))
        .w_full()
        .text_size(design::text::SECONDARY)
        .text_color(theme.danger)
        .child(
            div()
                .id(format!("settings/{key}/why"))
                .w_full()
                .child(sentence.to_owned()),
        )
}

fn secondary(id: impl Into<String>, text: impl Into<String>, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id.into())
        .text_size(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(text.into())
}

fn said(id: &str, text: &str, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id.to_owned())
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(text.to_owned())
}

fn field(id: &str, name: &str, hint: &str, form: &Form, theme: &Theme) -> Input {
    design::field_box(
        Input::new(id.to_owned(), &form.text, name.to_owned()),
        &design::POINTER,
        theme,
    )
    .w(design::widths::SIDE)
    .max_w_full()
    .required(true)
    .placeholder(hint.to_owned())
    .disabled(form.busy())
}

fn submit(
    id: &str,
    label: &'static str,
    busy_label: &'static str,
    busy: bool,
    kind: design::Kind,
    theme: &Theme,
    pressed: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    submits(id, [label, busy_label], busy, kind, theme, pressed).into_any_element()
}

fn submits<F>(
    id: &str,
    turns: [&'static str; 2],
    busy: bool,
    kind: design::Kind,
    theme: &Theme,
    pressed: F,
) -> design::Button<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let label = turns[usize::from(busy)];
    design::button(id.to_owned(), label, &design::POINTER, theme, pressed)
        .turns(turns)
        .kind(kind)
        .busy(busy)
}
