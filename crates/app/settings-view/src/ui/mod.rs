//! The Account screen: a left menu (Account, My agents, Policies, Invites) and the one
//! pane it has open. `render` reads the state and changes nothing; presses
//! land in `actions.rs`.
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use crate::Settings;
use crate::queries::Seat;
use crate::state::{Form, Section, TTL};
use crate::words;
use view::design::Ladder;

mod account;
pub(crate) mod keys;
pub(crate) mod phone;
pub(crate) mod photo;
mod policies;
mod shared;

pub(crate) fn render(view: &Settings, cx: &mut Context<Settings>) -> impl IntoElement {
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
    div()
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
        .children(sheet)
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
    let body = column("settings/network/body")
        .gap_0()
        .child(design::setting_row(
            "settings/invite/ttl",
            "Expires after",
            format!("An invite lets one node join {network} as a resident."),
            choices,
            ladder,
            theme,
        ))
        .child(design::setting_row(
            "settings/invite/help",
            "Mint an invite",
            "Send it to them any way you like.",
            submit(
                "settings/invite/mint",
                "Mint invite",
                "Minting",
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
            let (copied, tone) = match &view.copied {
                Loadable::Ready(()) | Loadable::Reloading((), _) => {
                    ("Copied".to_owned(), theme.success)
                }
                Loadable::Failed(refusal) => (design::sentence(refusal), theme.danger),
                Loadable::Idle | Loadable::Loading(_) => (String::new(), theme.muted),
            };
            column("settings/invite/minted")
                .py(design::space::MD)
                .border_b_1()
                .border_color(theme.border)
                .child(
                    design::row_title("Minted", ladder, theme).id("settings/invite/minted-label"),
                )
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
                        .child(button("settings/invite/copy", "Copy invite", theme).on_click(copy)),
                )
                .children((!copied.is_empty()).then(|| {
                    secondary("settings/invite/copied", copied, theme)
                        .text_color(tone)
                        .motion(view::design::appears())
                }))
                .into_any_element()
        }
        Loadable::Failed(refusal) => refusal_line("invite", &design::sentence(refusal), theme)
            .mt(design::space::MD)
            .into_any_element(),
        Loadable::Loading(_) => design::waiting("settings/invite/loading", "Minting invite", theme)
            .py(design::space::MD)
            .into_any_element(),
        Loadable::Idle => secondary("settings/invite/empty", "No invite minted yet.", theme)
            .py(design::space::MD)
            .into_any_element(),
    };
    body.child(minted)
        .child(device_invite(view, cx, theme, ladder))
        .into_any_element()
}

const DEVICE_INVITE: &str =
    "Someone new, or one more device of yours, reaches this node from outside the home it sits in.";

const DEVICE_INVITE_ONCE: &str = "Works once, for one device. Withdraw it if it goes unused.";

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
        "Invite a device",
        DEVICE_INVITE,
        design::button(
            "settings/device-invite/button",
            if device.busy { "Making" } else { "Make invite" },
            ladder,
            theme,
            make,
        )
        .kind(design::Kind::Primary)
        .busy(device.busy),
        ladder,
        theme,
    );
    let problem = (device.problem.as_ref())
        .map(|said| refusal_line("device-invite", said, theme).my(design::space::SM));
    let made = device.made.as_ref().map(|made| {
        let copy = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.copy_device_invite(cx));
        let key = made.key.clone();
        let withdraw = cx.listener(move |v: &mut Settings, _: &ClickEvent, _, cx| {
            v.withdraw_device_invite(key.clone(), cx)
        });
        let (copied, tone) = match &device.copied {
            Loadable::Ready(()) | Loadable::Reloading((), _) => {
                ("Copied".to_owned(), theme.success)
            }
            Loadable::Failed(refusal) => (design::sentence(refusal), theme.danger),
            Loadable::Idle | Loadable::Loading(_) => (String::new(), theme.muted),
        };
        column("settings/device-invite/made")
            .py(design::space::MD)
            .child(design::row_title("Made", ladder, theme).id("settings/device-invite/made-label"))
            .child(secondary(
                "settings/device-invite/once",
                DEVICE_INVITE_ONCE,
                theme,
            ))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(design::space::SM)
                    .child(
                        div()
                            .id("settings/device-invite/text")
                            .flex_1()
                            .min_w(px(0.))
                            .p(design::space::LG)
                            .bg(theme.surface)
                            .border_1()
                            .border_color(theme.border)
                            .font_family(design::fonts::FAMILY_MONO)
                            .text_size(design::text::SECONDARY)
                            .child(made.text.clone()),
                    )
                    .child(
                        column("settings/device-invite/verbs")
                            .w_auto()
                            .child(
                                design::button(
                                    "settings/device-invite/copy",
                                    "Copy invite",
                                    ladder,
                                    theme,
                                    copy,
                                )
                                .kind(design::Kind::Outline),
                            )
                            .child(
                                design::button(
                                    "settings/device-invite/withdraw",
                                    if device.busy {
                                        "Withdrawing"
                                    } else {
                                        "Withdraw"
                                    },
                                    ladder,
                                    theme,
                                    withdraw,
                                )
                                .kind(design::Kind::Outline)
                                .busy(device.busy),
                            ),
                    ),
            )
            .children((!copied.is_empty()).then(|| {
                secondary("settings/device-invite/copied", copied, theme)
                    .text_color(tone)
                    .motion(view::design::appears())
            }))
    });
    let standing = match &device.standing {
        Loadable::Ready(page) | Loadable::Reloading(page, _) => {
            Some(standing_invites(page, device.busy, cx, theme, ladder))
        }
        Loadable::Failed(refusal) => Some(
            refusal_line("device-invites", &design::sentence(refusal), theme).into_any_element(),
        ),
        Loadable::Loading(_) | Loadable::Idle => None,
    };
    column("settings/device-invite")
        .gap_0()
        .pt(design::space::XL)
        .child(row)
        .children(problem)
        .children(made)
        .children(standing)
}

const STANDING_NONE: &str = "No invite of yours stands unused.";

fn standing_invites(
    page: &identity::PageResponse<Vec<u8>>,
    busy: bool,
    cx: &mut Context<Settings>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let rows: Vec<Stateful<Div>> = (page.items.iter())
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
                        if busy { "Withdrawing" } else { "Withdraw" },
                        ladder,
                        theme,
                        withdraw,
                    )
                    .kind(design::Kind::Outline)
                    .busy(busy),
                )
        })
        .collect();
    let none = rows
        .is_empty()
        .then(|| secondary("settings/device-invites/none", STANDING_NONE, theme));
    let more = page.next.as_ref().map(|_| {
        let more = cx.listener(|v: &mut Settings, _: &ClickEvent, _, cx| v.more_device_invites(cx));
        design::button("settings/device-invites/more", "More", ladder, theme, more)
            .kind(design::Kind::Outline)
    });
    column("settings/device-invites")
        .py(design::space::MD)
        .child(
            design::row_title("Unused invites", ladder, theme).id("settings/device-invites/label"),
        )
        .children(none)
        .children(rows)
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

fn field(id: &str, name: &str, hint: &str, form: &Form, theme: &Theme) -> Input {
    Input::new(id.to_owned(), &form.text, name.to_owned())
        .h(design::size::CONTROL)
        .w(design::widths::SIDE)
        .px_2()
        .border_1()
        .border_color(theme.border_strong)
        .bg(theme.background)
        .placeholder(hint.to_owned())
        .disabled(form.busy)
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
    let button = match primary {
        true => self::primary(id.to_owned(), if busy { busy_label } else { label }, theme),
        false => self::button(id.to_owned(), if busy { busy_label } else { label }, theme),
    };
    button
        .aria_disabled(busy)
        .when(busy, |b| {
            let b = b.opacity(0.5).tab_stop(false).aria_busy(true);
            design::in_progress_after(b, busy_label.to_owned(), theme)
        })
        .when(!busy, |b| b.on_click(pressed))
}

fn button(id: impl Into<String>, label: impl Into<String>, theme: &Theme) -> Stateful<Div> {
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
        .focusable()
        .child(label.into())
}

fn primary(id: impl Into<String>, label: impl Into<String>, theme: &Theme) -> Stateful<Div> {
    let button = button(id, label, theme)
        .bg(theme.primary)
        .border_color(theme.primary)
        .text_color(theme.primary_foreground)
        .hover(|style| style.opacity(0.9));
    design::focus_shown_on_ink(button, theme)
}
