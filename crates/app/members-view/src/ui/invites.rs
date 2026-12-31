//! The invitation card, and the reader’s outstanding invitations at the head of the roster.
use identity_contract::UnusedInvite;
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, FontWeight, Stateful};

use super::lines::{day, head, row};
use crate::invites::{
    COPY, DeviceInviting, GiveBy, InvitePart, Lasts, MadeInvite, Next, Presentation, WaitingInvite,
};
use crate::roster::Invitation;
use crate::{Members, Page, words};

pub(crate) fn card(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<AnyElement> {
    if *view.pages.top() != Page::Invites {
        return None;
    }
    let dismiss = cx.listener(|v: &mut Members, _: &(), _, cx| v.close(cx));
    Some(
        design::sheet("invites/card", label(view), ladder, theme)
            .on_dismiss(dismiss)
            .child(body(view, cx, ladder, theme))
            .into_any_element(),
    )
}

fn label(view: &Members) -> String {
    match words::network(&view.chain) {
        Some(network) => say!(invite_someone_to, network),
        None => say!(invite_person_or_device).to_owned(),
    }
}

pub(crate) fn body(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> impl IntoElement {
    let title = design::heading("invites/title", label(view), 2, theme).text_type(ladder.title);
    let heading = if cx.in_card() {
        title.into_any_element()
    } else {
        let close = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.close(cx));
        let x = design::icon("x", ladder.icon_row);
        let close = design::icon_button("invites/close", x, say!(close), ladder, theme, close);
        design::section_bar(design::beside(title), close).into_any_element()
    };
    let body = match view.me.is_none() & !view.chain.is_empty() {
        true => said(
            "invites/no-account",
            say!(no_account_to_invite_with),
            ladder,
            theme,
        ),
        false => device_invite(view, cx, theme, ladder),
    };
    column("invites")
        .px(space::BLOCK)
        .pb(space::BLOCK)
        .text_color(theme.foreground)
        .text_type(ladder.body)
        .child(heading)
        .child(body)
}

const DEVICE_INVITE_CODE: f32 = 232.;

fn side(most: f32, cx: &App) -> f32 {
    let margins = f32::from(space::BLOCK.to_pixels(cx.rem_size())) * 2.;
    cx.measure(move |pane| (f32::from(pane.width) - margins).min(most).max(0.))
}

/// How the invite just made stands: it brings a device in, one came in with it, or its time is over.
#[derive(Clone, Copy, PartialEq)]
enum Stands {
    Open,
    Used,
    Late,
}

fn just_made<'a>(device: &'a DeviceInviting, cx: &App) -> Option<(&'a MadeInvite, Stands)> {
    let made = device.made.as_ref()?;
    let is_used = made.used && !device.withdraws(&made.invite.key);
    let stands = match (is_used, ran_out(made.until, cx)) {
        (true, _) => Stands::Used,
        (false, true) => Stands::Late,
        (false, false) => Stands::Open,
    };
    Some((made, stands))
}

fn reading(device: &DeviceInviting, ladder: &Ladder, theme: &Theme) -> Option<Stateful<Div>> {
    (!device.anyone_reads()).then(|| {
        said(
            "invites/device/reading",
            say!(new_members_can_read),
            ladder,
            theme,
        )
    })
}

fn invite_maker(
    view: &Members,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let whom = say!(for_someone_new_or_another);
    let about = match view.meeting.names_no_server() {
        true => {
            let nearby = meeting_view::ui::nearby(words::network(&view.chain));
            format!("{whom} {nearby}")
        }
        false => whom.to_owned(),
    };
    let words = div()
        .flex()
        .flex_col()
        .gap(space::HAIR)
        .child(
            said("invites/device/about", &about, ladder, theme)
                .text_type(ladder.body)
                .text_color(theme.foreground),
        )
        .children(reading(&view.device, ladder, theme));
    let lasts = invites_last(view, cx, theme, ladder).justify_between();
    let make = make_button(view, cx, theme, ladder);
    div()
        .id("invites/device/make")
        .flex()
        .flex_col()
        .gap(space::LG)
        .py(space::MD)
        .child(words)
        .child(lasts)
        .child(make)
}

fn make_button(
    view: &Members,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let device = &view.device;
    let make = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.make_device_invite(cx));
    let label = say!(make_invite);
    let preparing = matches!(device.next, Next::Preparing { .. });
    let ready = matches!(device.next, Next::Ready { .. });
    let shown = match device.makes() {
        true => say!(making),
        false => label,
    };
    design::button("invites/device/button", shown, ladder, theme, make)
        .kind(design::Kind::Primary)
        .turns([label, say!(making)])
        .busy(device.makes() || preparing)
        .enabled((ready && device.out.is_none() && !view.meeting.is_reading()) || device.makes())
}

/// How long the next invite works. One made before keeps the end it was made with.
fn invites_last(view: &Members, cx: &mut Context<Members>, theme: &Theme, ladder: &Ladder) -> Div {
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
    let words = say!(new_invite_expires_in);
    let choice = design::segmented(
        "invites/device/lasts/choice",
        words,
        ladder,
        theme,
        picked,
        choices,
        pick,
    );
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(space::SM)
        .child(div().text_type(ladder.secondary).child(words))
        .child(choice)
}

fn device_invite(
    view: &Members,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let device = &view.device;
    let network = words::network(&view.chain);
    let problem = device
        .refused(InvitePart::Made)
        .map(|said| refusal_line("device", said, theme).my(space::SM));
    if let Some((made, stands)) = just_made(device, cx) {
        let nearby = made.nearby.then(|| meeting_view::ui::nearby(network));
        let content = match stands {
            Stands::Used => used_invite(ladder, theme),
            Stands::Late => late_invite(ladder, theme),
            Stands::Open => made_invite(view, (made, nearby), cx, ladder, theme),
        };
        let again = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.another_invite(cx));
        let again = design::button(
            "invites/device/another",
            say!(invite_someone_else),
            ladder,
            theme,
            again,
        )
        .kind(design::Kind::Quiet)
        .enabled(device.out.is_none());
        let other = match stands {
            Stands::Open => {
                let key = made.invite.key.clone();
                let going = device.withdraws(&key);
                let withdraw = cx.listener(move |v: &mut Members, _: &ClickEvent, _, cx| {
                    v.withdraw_device_invite(key.clone(), cx)
                });
                withdraw_button("invites/device/withdraw", going, ladder, theme, withdraw)
                    .flush()
                    .enabled(device.out.is_none() | going)
                    .into_any_element()
            }
            Stands::Late | Stands::Used => {
                let done = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.close(cx));
                design::button("invites/device/done", say!(done), ladder, theme, done)
                    .kind(design::Kind::Primary)
                    .into_any_element()
            }
        };
        let actions = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(space::XS)
            .child(other)
            .child(again);
        return column("invites/device")
            .child(content)
            .children(problem)
            .child(actions);
    }
    if let Some(waiting) = &device.waiting {
        return waiting_invite(waiting, cx, ladder, theme);
    }
    let names = view.computers.mint(&view.chain, &[halo_role::link::MEET]);
    let elsewhere = meeting_view::ui::elsewhere(&view.meeting, (network, names), ladder, theme, cx)
        .map(|elsewhere| elsewhere.py(space::XL));
    let unsupported = matches!(device.next, Next::Unsupported);
    let row = match unsupported {
        true => design::setting_row(
            "invites/device/makes-none",
            say!(invite_person_or_device),
            say!(invites_are_made_in_the_app),
            div(),
            ladder,
            theme,
        ),
        false => invite_maker(view, cx, theme, ladder),
    };
    let failed = match &device.next {
        Next::Refused(why) => {
            let retry = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.prepare_invite(cx));
            Some(
                design::refused("invites/device/prepare", why.clone(), ladder, theme, retry).px_0(),
            )
        }
        _ => None,
    };
    column("invites/device")
        .child(row)
        .children(problem)
        .children(failed)
        .children(elsewhere)
}

/// What stands in the card while another device of the person's is asked for the invite, and the press that
/// asks for a new one, for whoever declined it there.
fn waiting_invite(
    waiting: &WaitingInvite,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let words = format!("{} {}", waiting.said, say!(invite_shows_here_once_approved));
    let words = said("invites/device/waiting", &words, ladder, theme);
    let again = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.another_invite(cx));
    let again = design::button(
        "invites/device/new",
        say!(make_new_invite),
        ladder,
        theme,
        again,
    )
    .kind(design::Kind::Quiet)
    .flush();
    column("invites/device")
        .child(design::announced(words.text_color(theme.foreground)))
        .child(div().flex().child(again))
}

/// Whether an invite that works until then lets nobody in any more, by the chain's time.
fn ran_out(until: u64, cx: &App) -> bool {
    cx.timed(move |now| until <= now).unwrap_or_default()
}

fn made_invite(
    view: &Members,
    (made, nearby): (&MadeInvite, Option<String>),
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let device = &view.device;
    let copy =
        cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.give_invite(GiveBy::Clipboard, cx));
    let is_going = device.withdraws(&made.invite.key);
    let (label, preview) = match &made.presentation {
        Presentation::Link { preview, .. } => (say!(copy_invite_link), *preview),
        Presentation::Text => (say!(copy_invite), None),
    };
    let copy = design::button(COPY, label, ladder, theme, copy)
        .kind(design::Kind::Primary)
        .result(say!(copied), device.answers.of(COPY, cx))
        .enabled(!is_going);
    let actions = div()
        .flex()
        .flex_wrap()
        .justify_center()
        .gap(space::SM)
        .child(copy)
        .when(ladder.touch && view.offers_share, |actions| {
            let press = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| {
                v.give_invite(GiveBy::Share, cx)
            });
            let share = design::button("invites/device/share", say!(share), ladder, theme, press)
                .named(say!(share_invite))
                .enabled(!is_going);
            actions.child(share)
        });
    let preview = preview.map(|address| {
        div()
            .id("invites/device/link")
            .font_family(design::fonts::FAMILY_MONO)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(address)
    });
    let give = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(space::XS)
        .children(preview)
        .child(actions);
    let (day, clock) = day(made.until, cx);
    let until = say!(works_until_once, day, clock);
    let until = title("invites/device/until", until, ladder, theme);
    let first = say!(whoever_uses_it_first_comes_in);
    let first = match nearby {
        Some(nearby) => format!("{first} {nearby}"),
        None => first.to_owned(),
    };
    let first = said("invites/device/first", &first, ladder, theme);
    let reading = reading(device, ladder, theme);
    let download = device.published.publisher().map(|publisher| {
        let address = publisher.download();
        let how = say!(get_the_app, address);
        said("invites/device/download", &how, ladder, theme)
    });
    let refused = device.hand_refused.clone().map(|why| {
        design::alerted(secondary("invites/device/hand-refused", why, theme))
            .text_color(theme.danger)
            .motion(view::design::arrives())
    });
    let shown = match &made.presentation {
        Presentation::Link {
            code: Some(code), ..
        } => div().flex().justify_center().child(code.drawn(
            "invites/device/code",
            say!(invite_as_qr_code),
            px(side(DEVICE_INVITE_CODE, cx)),
        )),
        Presentation::Link { code: None, .. } => div(),
        Presentation::Text => div().child(
            div()
                .id("invites/device/text")
                .p(space::LG)
                .bg(theme.surface)
                .border_1()
                .border_color(theme.border)
                .font_family(design::fonts::FAMILY_MONO)
                .text_type(design::text::SECONDARY)
                .child(made.invite.text.clone()),
        ),
    };
    column("invites/device/made")
        .child(until)
        .child(first)
        .children(reading)
        .children(download)
        .child(shown.pt(space::XS))
        .child(give)
        .children(refused)
}

/// The quiet press that ends an invite, by one that nobody can use it any more.
fn withdraw_button<F>(
    id: impl Into<ElementId>,
    is_going: bool,
    ladder: &Ladder,
    theme: &Theme,
    withdraw: F,
) -> design::Button<F>
where
    F: Fn(&ClickEvent, &mut Window, &mut App) + 'static,
{
    let verb = match is_going {
        true => say!(withdrawing),
        false => say!(withdraw_invite),
    };
    design::button(id, verb, ladder, theme, withdraw)
        .kind(design::Kind::Quiet)
        .turns([say!(withdraw_invite), say!(withdrawing)])
        .busy(is_going)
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

pub(super) fn line(
    line: &Invitation,
    view: &Members,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let device = &view.device;
    let mut part = div().when(!ladder.touch, |part| part.px(space::BLOCK));
    match line {
        Invitation::Heading(until) => {
            if !until.is_some_and(|until| ran_out(until, cx)) {
                let title = say!(invited_by_you).to_owned();
                part = part.child(head("invites/unused/label", title, None, ladder, theme));
            }
        }
        Invitation::Row(invite) => {
            if !ran_out(invite.until, cx) {
                part = part.child(standing_invite(invite, device, cx, theme, ladder));
            }
        }
        Invitation::End => {
            let Some(standing) = device.standing.as_ref() else {
                return part.into_any_element();
            };
            let problem = device
                .refused(InvitePart::Unused)
                .map(|said| refusal_line("unused", said, theme));
            let failed = standing.failed().or_else(|| standing.stale()).map(|why| {
                let retry = cx
                    .listener(|v: &mut Members, _: &ClickEvent, _, cx| v.device_invites_again(cx));
                let id = if standing.failed().is_some() {
                    "invites/unused"
                } else {
                    "invites/unused/kept"
                };
                design::refused(id, design::sentence(why), ladder, theme, retry).px_0()
            });
            let more =
                cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.more_device_invites(cx));
            let names = ("invites/unused/more", say!(unused_invites_in_text));
            let more = design::show_more(standing.further(), names, ladder, theme, more);
            part = part
                .when(ladder.touch, |part| part.px(space::BLOCK))
                .children(problem)
                .children(failed)
                .children(more);
        }
    }
    part.into_any_element()
}

fn standing_invite(
    UnusedInvite { key, until }: &UnusedInvite,
    device: &DeviceInviting,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let shown = abi::hex(key);
    let id = format!("invites/unused/{shown}");
    let (day, clock) = day(*until, cx);
    let (day, clock) = (say!(until_day, day), say!(until_clock, clock));
    let (withdrawn, is_going) = (key.clone(), device.withdraws(key));
    let withdraw = cx.listener(move |v: &mut Members, _: &ClickEvent, _, cx| {
        v.withdraw_device_invite(withdrawn.clone(), cx)
    });
    let verb = match is_going {
        true => say!(withdrawing),
        false => say!(withdraw_invite),
    };
    let withdraw = withdraw_button(format!("{id}/withdraw"), is_going, ladder, theme, withdraw)
        .small()
        .named(format!("{verb}, {day} {clock}"))
        .enabled(device.out.is_none() | is_going);
    let ends = design::beside(div())
        .flex()
        .flex_wrap()
        .gap_x(space::SM)
        .text_type(ladder.body)
        .child(div().child(day))
        .child(div().child(clock));
    row(id, ladder, theme).child(ends).child(withdraw)
}

fn title(
    id: &'static str,
    words: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme.foreground)
        .child(words.into())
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
        .text_type(design::text::SECONDARY)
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
        .text_type(design::text::SECONDARY)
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
