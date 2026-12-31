//! The Invites page, as both designs draw it: making an invite, with the one made as a code to scan
//! or a text to copy, adding a computer, and the invites nobody used.
use identity_contract::UnusedInvite;
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, Paged, Stateful};

use super::lines::{head, moment};
use crate::invites::{COPY, DeviceInviting, InvitePart, Lasts, MadeInvite};
use crate::{Members, words};

pub(crate) fn pane(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let inset = || div().when(ladder.touch, |part| part.px(space::BLOCK));
    let is_on_no_account = view.me.is_none() & !view.chain.is_empty();
    if is_on_no_account {
        let why = say!(no_account_to_invite_with);
        let why = said("invites/no-account", why, ladder, theme);
        return inset().child(why).into_any_element();
    }
    let page = column("invites")
        .gap_0()
        .child(inset().child(device_invite(view, cx, theme, ladder)));
    if view.me.is_none() {
        return page.into_any_element();
    }
    let title = say!(add_computer).to_owned();
    let unused = unused_invites(view, cx, theme, ladder);
    page.child(head("invites/computer/head", title, None, ladder, theme))
        .child(inset().child(add_computer(cx, theme, ladder)))
        .children(unused.map(|unused| inset().child(unused)))
        .into_any_element()
}

fn add_computer(
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let opens = cx.listener(|view: &mut Members, _: &ClickEvent, _, cx| view.add_computer(cx));
    let button = design::button(
        "invites/computer/add",
        say!(add_it_in_nodes),
        ladder,
        theme,
        opens,
    );
    design::setting_row(
        "invites/computer",
        say!(with_one_line),
        say!(server_or_another_computer_agents),
        button.kind(design::Kind::Outline),
        ladder,
        theme,
    )
}

const DEVICE_INVITE_CODE: f32 = 336.;
const DEVICE_INVITE_WORDS: view::Rems = design::rem(260.);

fn side(most: f32, cx: &App) -> f32 {
    let margins = f32::from(space::BLOCK.to_pixels(cx.rem_size())) * 2.;
    cx.measure(move |pane| (f32::from(pane.width) - margins).min(most).max(0.))
}

fn invite_maker(
    view: &Members,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let make = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.make_device_invite(cx));
    let device = &view.device;
    let whom = say!(for_someone_new_or_another);
    let about = match view.meeting.names_no_server() {
        true => {
            let nearby = meeting_view::ui::nearby(words::network(&view.chain));
            format!("{whom} {nearby}")
        }
        false => whom.to_owned(),
    };
    design::setting_row(
        "invites/device/make",
        say!(invite_person_or_device),
        about,
        design::button(
            "invites/device/button",
            match device.makes() {
                true => say!(making),
                false => say!(make_invite),
            },
            ladder,
            theme,
            make,
        )
        .kind(design::Kind::Primary)
        .turns([say!(make_invite), say!(making)])
        .busy(device.makes())
        .enabled((device.out.is_none() & !view.meeting.is_reading()) | device.makes()),
        ladder,
        theme,
    )
}

/// How long the next invite works. One made before keeps the end it was made with.
fn invites_last(
    view: &Members,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let choices = Lasts::ALL.iter().enumerate().map(|(at, lasts)| {
        let id = ElementId::from(format!("invites/device/lasts-{at}"));
        (id, SharedString::from(lasts.said()))
    });
    let pick = cx.processor(|view: &mut Members, picked: usize, _, cx| {
        let lasts = Lasts::ALL.get(picked).copied();
        view.invites_last(lasts.unwrap_or_default(), cx);
    });
    let picked = Lasts::ALL
        .iter()
        .position(|lasts| *lasts == view.device.lasts);
    let title = say!(new_invite_works_for);
    design::setting_row(
        "invites/device/lasts",
        title,
        say!(after_that_nobody_comes_in),
        design::segmented(
            "invites/device/lasts/choice",
            title,
            ladder,
            theme,
            picked,
            choices,
            pick,
        ),
        ladder,
        theme,
    )
}

/// Invites' device invite: make one, for how long, the one made with its copy and its withdraw, and what brings in
/// somebody who is elsewhere where no server does yet.
fn device_invite(
    view: &Members,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let device = &view.device;
    let network = words::network(&view.chain);
    let names = view.computers.mint(&view.chain, &[halo_role::link::MEET]);
    let elsewhere = meeting_view::ui::elsewhere(&view.meeting, (network, names), ladder, theme, cx)
        .map(|elsewhere| elsewhere.py(space::XL));
    let row = match device.makes_none {
        true => design::setting_row(
            "invites/device/makes-none",
            say!(invite_person_or_device),
            say!(this_device_makes_no_invites),
            div(),
            ladder,
            theme,
        ),
        false => invite_maker(view, cx, theme, ladder),
    };
    let lasts = (!device.makes_none).then(|| invites_last(view, cx, theme, ladder));
    let problem = (device.refused(InvitePart::Made))
        .filter(|_| !device.makes_none)
        .map(|said| refusal_line("device", said, theme).my(space::SM));
    let made = (device.made.as_ref()).map(|made| {
        let is_going_by_us = device.withdraws(&made.invite.key);
        let is_used = made.used && !is_going_by_us;
        let is_said_above = view.meeting.names_no_server();
        let nearby = (made.nearby & !is_said_above).then(|| meeting_view::ui::nearby(network));
        match (is_used, ran_out(made.until, cx)) {
            (true, _) => used_invite(ladder, theme),
            (false, true) => late_invite(ladder, theme),
            (false, false) => made_invite(device, (made, nearby), cx, ladder, theme),
        }
    });
    column("invites/device")
        .gap_0()
        .child(row)
        .children(lasts)
        .children(problem)
        .children(made)
        .children(elsewhere)
}

/// The invites made before that nobody used, last on the page since they are read after it stands.
fn unused_invites(
    view: &Members,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let device = &view.device;
    let standing = device.standing.as_ref()?;
    if let Some(refusal) = standing.failed() {
        let said = design::sentence(refusal);
        let retry =
            cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.device_invites_again(cx));
        let id = "invites/unused";
        let refused = design::refused(id, said, ladder, theme, retry).px_0();
        return Some(refused.into_any_element());
    }
    let is_read = !standing.is_loading();
    is_read.then(|| standing_invites(standing, device, cx, theme, ladder))
}

/// Whether an invite that works until then lets nobody in any more, by the chain's time.
fn ran_out(until: u64, cx: &App) -> bool {
    cx.timed(move |now| until <= now).unwrap_or_default()
}

fn made_invite(
    device: &DeviceInviting,
    (made, nearby): (&MadeInvite, Option<String>),
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let copy = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.copy_device_invite(cx));
    let key = made.invite.key.clone();
    let withdraw = cx.listener(move |v: &mut Members, _: &ClickEvent, _, cx| {
        v.withdraw_device_invite(key.clone(), cx)
    });
    let answer = device.answers.of(COPY, cx);
    let refused = device.uncopied.clone();
    let verbs = div()
        .flex()
        .flex_wrap()
        .gap(space::SM)
        .child(
            design::button(
                COPY,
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
                "invites/device/withdraw",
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
        design::section_head("invites/device/made-label", title, ladder, theme).px_0()
    };
    let line = |id: &str, text: &str| said(id, text, ladder, theme);
    let until = say!(works_until_once, moment = moment(made.until, cx));
    let first = say!(whoever_uses_it_first_comes_in);
    let once = match nearby {
        Some(nearby) => format!("{until} {first} {nearby}"),
        None => format!("{until} {first}"),
    };
    let once = line("invites/device/once", &once);
    let shown = match &made.code {
        Some(code) => div()
            .flex()
            .flex_wrap()
            .justify_center()
            .items_start()
            .gap(space::LG)
            .child(code.drawn(
                "invites/device/code",
                say!(invite_as_qr_code),
                px(side(DEVICE_INVITE_CODE, cx)),
            ))
            .child(
                design::room(column("invites/device/words"), DEVICE_INVITE_WORDS)
                    .child(title(say!(scan_with_phone)))
                    .child(line("invites/device/scan", say!(once_ducktape_is_on_phone)))
                    .child(once)
                    .child(verbs)
                    .child(line("invites/device/send", say!(send_link_when_phone_is))),
            ),
        None => div()
            .flex()
            .flex_col()
            .gap(space::SM)
            .child(title(say!(made)))
            .child(once)
            .child(
                div()
                    .id("invites/device/text")
                    .p(space::LG)
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .font_family(design::fonts::FAMILY_MONO)
                    .text_size(design::text::SECONDARY)
                    .child(made.invite.text.clone()),
            )
            .child(verbs),
    };
    column("invites/device/made")
        .py(space::MD)
        .child(shown)
        .children(refused.map(|why| {
            design::alerted(secondary("invites/device/copied", why, theme))
                .text_color(theme.danger)
                .motion(view::design::arrives())
        }))
}

fn used_invite(ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let words = (say!(this_invite_is_used_up), say!(device_came_in_with_it));
    let look = ("check", theme.success, theme.success_soft);
    over("used", words, look, ladder, theme)
}

fn late_invite(ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let words = (say!(this_invite_ran_out), say!(nobody_used_it_in_time));
    let look = ("clock", theme.muted, theme.surface_raised);
    over("ran-out", words, look, ladder, theme)
}

/// What stands where the invite just made stood once it lets nobody in any more.
fn over(
    how: &str,
    (title, why): (&'static str, &str),
    (icon, ink, ground): (&'static str, Hsla, Hsla),
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let id = format!("invites/device/{how}");
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .child(design::row_title(title, ladder, theme).id(format!("{id}-label")))
        .child(said(&format!("{id}-why"), why, ladder, theme));
    design::announced(div().id(id))
        .flex()
        .items_start()
        .gap(space::SM)
        .my(space::MD)
        .p(space::LG)
        .bg(ground)
        .child(design::icon(icon, ladder.icon_row).text_color(ink))
        .child(words)
}

fn standing_invites(
    standing: &Paged<UnusedInvite, Members>,
    device: &DeviceInviting,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let rows: Vec<Stateful<Div>> = (standing.rows().iter())
        .filter(|invite| device.lists(&invite.key) && !ran_out(invite.until, cx))
        .map(|UnusedInvite { key, until }| {
            let shown: String = key.iter().take(6).map(|b| format!("{b:02x}")).collect();
            let until = moment(*until, cx);
            let invite = say!(invite_until_in_text, moment = &until);
            let withdrawn = key.clone();
            let withdraw = cx.listener(move |v: &mut Members, _: &ClickEvent, _, cx| {
                v.withdraw_device_invite(withdrawn.clone(), cx)
            });
            let id = format!("invites/unused/{shown}");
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
                .gap(space::SM)
                .child(
                    div()
                        .text_type(ladder.body)
                        .child(say!(until_moment, moment = until)),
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
    let none = (rows.is_empty()).then(|| secondary("invites/unused/none", none, theme));
    let problem =
        (device.refused(InvitePart::Unused)).map(|said| refusal_line("unused", said, theme));
    let more = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.more_device_invites(cx));
    let names = ("invites/unused/more", say!(unused_invites_in_text));
    let more = design::show_more(standing.further(), names, ladder, theme, more);
    let more = more.map(|more| more.px_0());
    let stale = standing.stale().map(|why| {
        let again = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| {
            v.device_invites_again(cx);
        });
        let id = "invites/unused/kept";
        design::refused(id, design::sentence(why), ladder, theme, again).px_0()
    });
    let (label, title) = ("invites/unused/label", say!(unused_invites));
    column("invites/unused")
        .py(space::MD)
        .child(match ladder.touch {
            true => design::section_head(label, title, ladder, theme)
                .px_0()
                .into_any_element(),
            false => head(label, title.to_owned(), None, ladder, theme),
        })
        .children(none)
        .children(rows)
        .children(problem)
        .children(stale)
        .children(more)
        .into_any_element()
}

fn column(id: impl Into<String>) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .flex_col()
        .gap(space::SM)
        .w_full()
}

fn refusal_line(key: &str, sentence: &str, theme: &Theme) -> Stateful<Div> {
    design::alerted(div().id(format!("invites/{key}/refused")))
        .w_full()
        .text_size(design::text::SECONDARY)
        .text_color(theme.danger)
        .child(
            div()
                .id(format!("invites/{key}/why"))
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
