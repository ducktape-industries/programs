//! The Account screen: a left menu (Account, My agents, Policies, Invites) and the one
//! pane it has open. `render` reads the state and changes nothing; presses
//! land in `actions.rs`.
use view::prelude::*;
use view::{Div, FontWeight, Paged, Stateful};

use crate::Settings;
use crate::queries::Seat;
use crate::state::{DeviceInviting, Form, MadeInvite, Section, TTL};
use crate::words;
use view::design::Ladder;

mod account;
pub(crate) mod keys;
pub(crate) mod phone;
pub(crate) mod photo;
mod policies;
mod shared;
pub(crate) mod trust;

pub(crate) fn render(view: &Settings, cx: &mut Context<Settings>) -> AnyElement {
    let theme = *cx.global::<Theme>();
    let ladder = &design::POINTER;
    let section = view.shown();
    let body = match section {
        Section::Account => account::account(view, cx, &theme, ladder),
        Section::Agents => account::agents_pane(view, cx, &theme, ladder),
        Section::Policies => policies::pane(view, cx, ladder, &theme),
        Section::Invites => invites(view, cx, &theme, ladder),
    };
    let sheet = photo::sheet(view, cx, ladder, &theme)
        .or_else(|| keys::sheet(view, cx, ladder, &theme))
        .or_else(|| policies::sheet(view, cx, ladder, &theme));
    let screen = div()
        .id("settings")
        .flex()
        .size_full()
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(design::text::BODY)
        .child(nav(view, section, cx, &theme))
        .child(
            div()
                .id("settings/scroll")
                .flex_1()
                .min_w(px(0.))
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
        )
        .children(sheet);
    trust::over(view, screen, cx, ladder, &theme)
}

fn nav(
    view: &Settings,
    shown: Section,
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
    let nav = design::composite("settings/nav", Role::TabList, "Settings")
        .active(at, sections.len())
        .wrap()
        .on_move(cx.processor(move |v: &mut Settings, index: usize, _, cx| {
            v.select_section(picked[index], cx)
        }));
    let items = nav.items();
    nav.build()
        .w(design::widths::COLUMN)
        .flex_none()
        .flex()
        .flex_col()
        .gap(design::space::HAIR)
        .px(design::space::SM)
        .py(design::space::LG)
        .border_r_1()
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
    column("settings/network/body")
        .gap_0()
        .child(device_invite(view, cx, theme, ladder))
        .child(node_invite(view, cx, theme, ladder))
        .into_any_element()
}

pub(crate) const NODE_INVITE: &str = "Add a computer as a node";

const NODE_INVITE_ABOUT: &str = "A node is a computer that helps keep this network running. A person or a phone comes in with the invite above.";

fn node_invite(
    view: &Settings,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let network = words::network(&view.session).unwrap_or("this network");
    let choices = design::segmented(
        "settings/ttl",
        "Expires after",
        ladder,
        theme,
        Some(view.ttl),
        TTL.into_iter().map(|days| {
            (
                format!("settings/ttl/{days}").into(),
                design::plural(days, "day", "days").into(),
            )
        }),
        cx.processor(|v: &mut Settings, i: usize, _, cx| {
            v.ttl = i;
            cx.notify();
        }),
    );
    let mint = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.mint_invite(cx));
    let minting = view.invite.is_loading();
    let body = column("settings/invite/node")
        .gap_0()
        .child(group("settings/invite/node-head", NODE_INVITE, None, theme))
        .child(
            said(
                "settings/invite/node-about",
                NODE_INVITE_ABOUT,
                ladder,
                theme,
            )
            .pt(design::space::SM),
        )
        .child(design::setting_row(
            "settings/invite/ttl",
            "Expires after",
            format!("A node invite lets one computer join {network} as a node."),
            choices,
            ladder,
            theme,
        ))
        .child(design::setting_row(
            "settings/invite/help",
            "Make a node invite",
            "Send it to whoever runs that computer.",
            submit(
                "settings/invite/mint",
                "Make node invite",
                "Making",
                minting,
                true,
                theme,
                mint,
            ),
            ladder,
            theme,
        ));
    let minted = match &view.invite {
        Loadable::Ready(invite) | Loadable::Reloading(invite, _) => {
            let copy = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.copy_invite(cx));
            let copied = view.copied.ready().is_some();
            let refused = view.copied.failed().map(design::sentence);
            column("settings/invite/minted")
                .py(design::space::MD)
                .border_b_1()
                .border_color(theme.border)
                .child(design::row_title("Made", ladder, theme).id("settings/invite/minted-label"))
                .children(invite.notes.iter().enumerate().map(|(i, note)| {
                    secondary(format!("settings/invite/note/{i}"), &note.message, theme)
                }))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(design::space::SM)
                        .child(
                            div()
                                .id("settings/invite/blob")
                                .flex_1()
                                .min_w(px(0.))
                                .p(design::space::LG)
                                .bg(theme.surface)
                                .border_1()
                                .border_color(theme.border)
                                .font_family(design::fonts::FAMILY_MONO)
                                .text_size(design::text::SECONDARY)
                                .child(invite.invite.clone()),
                        )
                        .child(
                            design::button(
                                "settings/invite/copy",
                                "Copy node invite",
                                ladder,
                                theme,
                                copy,
                            )
                            .kind(design::Kind::Outline)
                            .result("Copied", copied),
                        ),
                )
                .children(refused.map(|why| {
                    secondary("settings/invite/copied", why, theme)
                        .text_color(theme.danger)
                        .motion(view::design::appears())
                }))
                .into_any_element()
        }
        Loadable::Failed(refusal) => refusal_line("invite", &design::sentence(refusal), theme)
            .mt(design::space::MD)
            .into_any_element(),
        Loadable::Loading(_) => {
            design::waiting("settings/invite/loading", "Making node invite", theme)
                .py(design::space::MD)
                .into_any_element()
        }
        Loadable::Idle => secondary("settings/invite/empty", "No node invite made yet.", theme)
            .py(design::space::MD)
            .into_any_element(),
    };
    body.child(minted)
}

const DEVICE_INVITE: &str = "For someone new, or another phone or computer of yours.";

const DEVICE_INVITE_SCAN: &str =
    "Point the phone's camera at it. Ducktape opens and joins this network at once.";

const DEVICE_INVITE_ONCE: &str = "Works once, for one device. Whoever uses it first comes in, so show it only to the person you invite. Withdraw it if it goes unused.";

const DEVICE_INVITE_SEND: &str =
    "Send the link when the phone is not beside you. A press on it opens Ducktape the same way.";

const DEVICE_INVITE_USED: &str = "A device came in with it, or it was withdrawn on another device. Make another for the next one.";

const DEVICE_INVITE_CODE: f32 = 336.;

/// Invites' device invite: make one, and the one made with its copy and its withdraw.
pub(crate) fn device_invite(
    view: &Settings,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let make = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.make_device_invite(cx));
    let device = &view.device;
    let row = design::setting_row(
        "settings/device-invite/make",
        "Invite a person or a device",
        DEVICE_INVITE,
        design::button(
            "settings/device-invite/button",
            match device.makes() {
                true => "Making",
                false => "Make invite",
            },
            ladder,
            theme,
            make,
        )
        .kind(design::Kind::Primary)
        .turns(["Make invite", "Making"])
        .busy(device.out.is_some()),
        ladder,
        theme,
    );
    let problem = (device.problem.as_ref())
        .map(|said| refusal_line("device-invite", said, theme).my(design::space::SM));
    let made = (device.made.as_ref()).map(|made| {
        let is_going_by_us = device.withdraws(&made.invite.key);
        match made.used && !is_going_by_us {
            true => used_invite(ladder, theme),
            false => made_invite(device, made, cx, ladder, theme),
        }
    });
    let standing = device.standing.as_ref().and_then(|standing| {
        if let Some(refusal) = standing.failed() {
            let said = design::sentence(refusal);
            return Some(refusal_line("device-invites", &said, theme).into_any_element());
        }
        let shown = !standing.is_loading();
        shown.then(|| standing_invites(standing, device, cx, theme, ladder))
    });
    column("settings/device-invite")
        .gap_0()
        .child(row)
        .children(problem)
        .children(made)
        .children(standing)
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
    let copied = device.copied.ready().is_some();
    let refused = device.copied.failed().map(design::sentence);
    let verbs = div()
        .flex()
        .flex_wrap()
        .gap(design::space::SM)
        .child(
            design::button(
                "settings/device-invite/copy",
                match made.code.is_some() {
                    true => "Copy invite link",
                    false => "Copy invite",
                },
                ladder,
                theme,
                copy,
            )
            .kind(design::Kind::Outline)
            .result("Copied", copied),
        )
        .child(
            design::button(
                "settings/device-invite/withdraw",
                match device.withdraws(&made.invite.key) {
                    true => "Withdrawing",
                    false => "Withdraw",
                },
                ladder,
                theme,
                withdraw,
            )
            .kind(design::Kind::Outline)
            .turns(["Withdraw", "Withdrawing"])
            .busy(device.out.is_some()),
        );
    let title = |title: &'static str| {
        design::row_title(title, ladder, theme).id("settings/device-invite/made-label")
    };
    let line = |id: &str, text: &str| said(id, text, ladder, theme);
    let once = line("settings/device-invite/once", DEVICE_INVITE_ONCE);
    let shown = match &made.code {
        Some(code) => div()
            .flex()
            .flex_wrap()
            .justify_center()
            .items_start()
            .gap(design::space::LG)
            .child(code.drawn(
                "settings/device-invite/code",
                "The invite as a QR code",
                px(DEVICE_INVITE_CODE),
            ))
            .child(
                column("settings/device-invite/words")
                    .flex_1()
                    .min_w(design::rem(260.))
                    .child(title("Scan with a phone"))
                    .child(line("settings/device-invite/scan", DEVICE_INVITE_SCAN))
                    .child(once)
                    .child(verbs)
                    .child(line("settings/device-invite/send", DEVICE_INVITE_SEND)),
            ),
        None => div()
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .child(title("Made"))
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
            secondary("settings/device-invite/copied", why, theme)
                .text_color(theme.danger)
                .motion(view::design::appears())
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
            design::row_title("This invite is used up", ladder, theme)
                .id("settings/device-invite/used-label"),
        )
        .child(said(
            "settings/device-invite/used-why",
            DEVICE_INVITE_USED,
            ladder,
            theme,
        ));
    div()
        .id("settings/device-invite/used")
        .role(Role::Status)
        .aria_live(view::accesskit::Live::Polite)
        .flex()
        .items_start()
        .gap(design::space::SM)
        .my(design::space::MD)
        .p(design::space::LG)
        .bg(theme.success_soft)
        .child(design::icon("check", ladder.icon_row).text_color(theme.success))
        .child(words)
}

const STANDING_NONE: &str = "No invite of yours stands unused.";

fn standing_invites(
    standing: &Paged<Vec<u8>, Settings>,
    device: &DeviceInviting,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let rows: Vec<Stateful<Div>> = (standing.rows().iter())
        .map(|key| {
            let shown: String = key.iter().take(6).map(|b| format!("{b:02x}")).collect();
            let withdrawn = key.clone();
            let withdraw = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
                v.withdraw_device_invite(withdrawn.clone(), cx)
            });
            let id = format!("settings/device-invites/{shown}");
            div()
                .id(id.clone())
                .flex()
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
                    design::button(
                        format!("{id}/withdraw"),
                        match device.withdraws(key) {
                            true => "Withdrawing",
                            false => "Withdraw",
                        },
                        ladder,
                        theme,
                        withdraw,
                    )
                    .kind(design::Kind::Outline)
                    .turns(["Withdraw", "Withdrawing"])
                    .busy(device.out.is_some()),
                )
        })
        .collect();
    let none = rows
        .is_empty()
        .then(|| secondary("settings/device-invites/none", STANDING_NONE, theme));
    let more = standing.goes_on().then(|| {
        let more = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.more_device_invites(cx));
        design::button("settings/device-invites/more", "More", ladder, theme, more)
            .kind(design::Kind::Outline)
            .busy(standing.is_reading_more())
    });
    let refused = standing.refused().map(design::sentence);
    let refused = refused.map(|said| refusal_line("device-invites", &said, theme));
    column("settings/device-invites")
        .py(design::space::MD)
        .child(
            design::row_title("Unused invites", ladder, theme).id("settings/device-invites/label"),
        )
        .children(none)
        .children(rows)
        .children(refused)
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
    let problem = form.problem.as_ref()?;
    Some(refusal_line(key, &words::problem_text(problem, empty), theme).my(design::space::SM))
}

fn refusal_line(key: &str, sentence: &str, theme: &Theme) -> Stateful<Div> {
    div()
        .id(format!("settings/{key}/refused"))
        .bg(theme.danger_soft)
        .border_1()
        .border_color(theme.danger)
        .px(design::space::MD)
        .py(design::space::SM)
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
    Input::new(id.to_owned(), &form.text, name.to_owned())
        .h(design::size::CONTROL)
        .w(design::widths::SIDE)
        .px_2()
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .placeholder(hint.to_owned())
        .disabled(form.busy())
}

fn submit(
    id: &str,
    label: &str,
    busy_label: &str,
    busy: bool,
    primary: bool,
    theme: &Theme,
    pressed: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let words = [label, busy_label];
    let at = usize::from(busy);
    let button = plain(id, words[at], design::said_in_turn(&words, at), theme);
    let button = match primary {
        true => inked(button, theme),
        false => button,
    };
    button
        .aria_disabled(busy)
        .when(busy, |b| {
            let b = b.opacity(0.5).tab_stop(false).aria_busy(true);
            design::spinner_after(b, busy_label.to_owned(), theme)
        })
        .when(!busy, |b| b.on_click(pressed))
}

fn button(id: impl Into<String>, label: impl Into<String>, theme: &Theme) -> Stateful<Div> {
    let label = label.into();
    plain(id, &label, label.clone(), theme)
}

fn plain(
    id: impl Into<String>,
    name: &str,
    words: impl IntoElement,
    theme: &Theme,
) -> Stateful<Div> {
    let theme = *theme;
    div()
        .id(id.into())
        .h(design::size::CONTROL)
        .px(design::space::MD)
        .flex()
        .flex_none()
        .items_center()
        .whitespace_nowrap()
        .text_size(design::text::SECONDARY)
        .bg(theme.background)
        .border_1()
        .border_color(theme.border_strong)
        .hover(move |style| style.bg(theme.surface))
        .role(Role::Button)
        .aria_label(name.to_owned())
        .focusable()
        .child(words)
}

fn inked(button: Stateful<Div>, theme: &Theme) -> Stateful<Div> {
    let button = button
        .bg(theme.primary)
        .border_color(theme.primary)
        .text_color(theme.primary_foreground)
        .hover(|style| style.opacity(0.9));
    design::focus_shown_on_ink(button, theme)
}
