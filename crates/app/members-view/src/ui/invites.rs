//! The Invites page, as both designs draw it: making an invite, with until when the one made works,
//! its code to scan and its link to copy, the other invites nobody used, and the way to add a computer.
use identity_contract::UnusedInvite;
use view::design::{Ladder, space};
use view::prelude::*;
use view::{Div, FontWeight, Paged, Stateful};

use super::lines::{day, head, row};
use crate::invites::{COPY, DeviceInviting, InvitePart, Lasts, MadeInvite, Next};
use crate::{Members, words};

pub(crate) fn pane(
    view: &Members,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> AnyElement {
    let is_on_no_account = view.me.is_none() & !view.chain.is_empty();
    if is_on_no_account {
        let why = say!(no_account_to_invite_with);
        let why = said("invites/no-account", why, ladder, theme);
        return inset(ladder).child(why).into_any_element();
    }
    let page = column("invites")
        .gap_0()
        .child(inset(ladder).child(device_invite(view, cx, theme, ladder)));
    if view.me.is_none() {
        return page.into_any_element();
    }
    let Some(unused) = unused_invites(view, cx, theme, ladder) else {
        return page.into_any_element();
    };
    page.child(unused)
        .child(add_computer(cx, theme, ladder))
        .into_any_element()
}

/// The way to Nodes, which makes the line of a computer with no app on it.
fn add_computer(
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let opens = cx.listener(|view: &mut Members, _: &ClickEvent, _, cx| view.add_computer(cx));
    let (title, about) = (say!(add_computer_for_agents), say!(copy_command_in_nodes));
    let words = design::row_words(design::row_title(title, ladder, theme))
        .child(design::row_caption(about, ladder, theme));
    let row = row("invites/computer/add".to_owned(), ladder, theme)
        .mt(space::LG)
        .role(Role::Link)
        .aria_label(title)
        .aria_description(about)
        .focusable()
        .on_click(opens)
        .child(words)
        .child(design::chevron(ladder, theme));
    design::pressed(row, ladder)
}

const DEVICE_INVITE_CODE: f32 = 336.;
const DEVICE_INVITE_WORDS: view::Rems = design::rem(260.);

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

/// Whether the code of the invite just made is on the page.
fn shows_a_code(device: &DeviceInviting, cx: &App) -> bool {
    just_made(device, cx).is_some_and(|(_, stands)| stands == Stands::Open)
}

/// Whom an invite is for, how long the next one works, and the press that makes it. The press leads
/// the page until an invite stands there to be sent. Each stands under the one before: the press's
/// words change as it is pressed, and beside the choices that would move them.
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
        .child(title(
            "invites/device/title",
            say!(invite_person_or_device),
            ladder,
            theme,
        ))
        .child(said("invites/device/about", &about, ladder, theme));
    let lasts = invites_last(view, cx, theme, ladder);
    let make = make_button(view, cx, theme, ladder);
    let (lasts, make) = match ladder.touch {
        true => (lasts.justify_between(), make.into_any_element()),
        false => (lasts, div().flex().child(make).into_any_element()),
    };
    div()
        .id("invites/device/make")
        .flex()
        .flex_col()
        .gap(space::LG)
        .py(space::MD)
        .border_b_1()
        .border_color(theme.border)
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
    let (label, kind) = match shows_a_code(device, cx) {
        true => (say!(make_another_invite), design::Kind::Quiet),
        false => (say!(make_invite), design::Kind::Primary),
    };
    let preparing = matches!(device.next, Next::Preparing { .. });
    let ready = matches!(device.next, Next::Ready { .. });
    let shown = match device.makes() {
        true => say!(making),
        false => label,
    };
    design::button("invites/device/button", shown, ladder, theme, make)
        .kind(kind)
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

/// Invites' device invite: whom one is for, for how long and the press that makes it, the one made with its copy and
/// its withdraw, and what brings in somebody who is elsewhere where no server does yet.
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
    let problem = (device.refused(InvitePart::Made))
        .filter(|_| !unsupported)
        .map(|said| refusal_line("device", said, theme).my(space::SM));
    let made = just_made(device, cx).map(|(made, stands)| {
        let is_said_above = view.meeting.names_no_server();
        let nearby = (made.nearby & !is_said_above).then(|| meeting_view::ui::nearby(network));
        match stands {
            Stands::Used => used_invite(ladder, theme),
            Stands::Late => late_invite(ladder, theme),
            Stands::Open => made_invite(device, (made, nearby), cx, ladder, theme),
        }
    });
    column("invites/device")
        .gap_0()
        .child(row)
        .children(problem)
        .children(failed)
        .children(made)
        .children(elsewhere)
}

/// The other invites nobody used. Nothing stands under them before they are read, or they would push it down.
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
        return Some(inset(ladder).child(refused).into_any_element());
    }
    let is_read = !standing.is_loading();
    is_read.then(|| standing_invites(standing, device, cx, theme, ladder))
}

/// Whether an invite that works until then lets nobody in any more, by the chain's time.
fn ran_out(until: u64, cx: &App) -> bool {
    cx.timed(move |now| until <= now).unwrap_or_default()
}

/// What the invite lets somebody do and where to get the app stand before the code and the copy.
/// Under a finger the copy stands in the middle, as wide as its words: across the page, the Quickchat
/// circle lies over its end.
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
    let is_going = device.withdraws(&made.invite.key);
    let label = match made.code.is_some() {
        true => say!(copy_invite_link),
        false => say!(copy_invite),
    };
    let copy = design::button(COPY, label, ladder, theme, copy)
        .kind(design::Kind::Primary)
        .result(say!(copied), device.answers.of(COPY, cx))
        .enabled(!is_going);
    let copy = div()
        .flex()
        .when(ladder.touch, |line| line.justify_center())
        .child(copy);
    let withdraw = withdraw_button("invites/device/withdraw", is_going, ladder, theme, withdraw)
        .flush()
        .enabled(device.out.is_none() | is_going);
    let withdraw = div().flex().child(withdraw);
    let (day, clock) = day(made.until, cx);
    let until = say!(works_until_once, day, clock);
    let until = title("invites/device/until", until, ladder, theme);
    let first = say!(whoever_uses_it_first_comes_in);
    let first = match nearby {
        Some(nearby) => format!("{first} {nearby}"),
        None => first.to_owned(),
    };
    let first = said("invites/device/first", &first, ladder, theme);
    let reading = (!device.anyone_reads()).then(|| {
        let what = say!(new_members_can_read);
        said("invites/device/reading", what, ladder, theme)
    });
    let download = device.published.publisher().map(|publisher| {
        let address = publisher.download();
        let how = say!(get_the_app, address);
        said("invites/device/download", &how, ladder, theme)
    });
    let refused = device.uncopied.clone().map(|why| {
        design::alerted(secondary("invites/device/copied", why, theme))
            .text_color(theme.danger)
            .motion(view::design::arrives())
    });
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
                    .gap(space::LG)
                    .child(copy)
                    .children(refused)
                    .child(said(
                        "invites/device/how",
                        say!(scan_code_or_send_link),
                        ladder,
                        theme,
                    ))
                    .child(withdraw),
            ),
        None => div()
            .flex()
            .flex_col()
            .gap(space::LG)
            .child(
                div()
                    .id("invites/device/text")
                    .p(space::LG)
                    .bg(theme.surface)
                    .border_1()
                    .border_color(theme.border)
                    .font_family(design::fonts::FAMILY_MONO)
                    .text_type(design::text::SECONDARY)
                    .child(made.invite.text.clone()),
            )
            .child(copy)
            .children(refused)
            .child(withdraw),
    };
    column("invites/device/made")
        .py(space::LG)
        .child(until)
        .child(first)
        .children(reading)
        .children(download)
        .child(shown.pt(space::XS))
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

/// Wide enough for a day of another year, so that the clocks after it stand under each other.
const DAY: view::Rems = design::rem(132.);

fn standing_invites(
    standing: &Paged<UnusedInvite, Members>,
    device: &DeviceInviting,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let shown: Vec<&UnusedInvite> = (standing.rows().iter())
        .filter(|invite| device.lists(&invite.key) && !ran_out(invite.until, cx))
        .collect();
    let rows: Vec<Stateful<Div>> = (shown.into_iter())
        .map(|invite| standing_invite(invite, device, cx, theme, ladder))
        .collect();
    let is_beside_a_code = shows_a_code(device, cx);
    let (title, none) = match is_beside_a_code {
        true => (say!(other_unused_invites), say!(no_other_unused_invites)),
        false => (say!(unused_invites), say!(no_unused_invites)),
    };
    let none = (rows.is_empty()).then(|| secondary("invites/unused/none", none, theme));
    let problem =
        (device.refused(InvitePart::Unused)).map(|said| refusal_line("unused", said, theme));
    let stale = standing.stale().map(|why| {
        let again = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| {
            v.device_invites_again(cx);
        });
        let id = "invites/unused/kept";
        design::refused(id, design::sentence(why), ladder, theme, again).px_0()
    });
    let more = cx.listener(|v: &mut Members, _: &ClickEvent, _, cx| v.more_device_invites(cx));
    let names = ("invites/unused/more", say!(unused_invites_in_text));
    let more = design::show_more(standing.further(), names, ladder, theme, more);
    let beside = none.into_iter().chain(problem).chain(stale);
    let beside = beside.map(|line| inset(ladder).py(space::SM).child(line));
    column("invites/unused")
        .gap_0()
        .child(head(
            "invites/unused/label",
            title.to_owned(),
            None,
            ladder,
            theme,
        ))
        .children(rows)
        .children(beside)
        .children(more)
        .into_any_element()
}

fn standing_invite(
    UnusedInvite { key, until }: &UnusedInvite,
    device: &DeviceInviting,
    cx: &mut Context<Members>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let shown: String = key.iter().take(6).map(|b| format!("{b:02x}")).collect();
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
        .child(div().flex_none().w(DAY).child(day))
        .child(div().child(clock));
    row(id, ladder, theme).child(ends).child(withdraw)
}

/// What stands at the page's edge under a finger, as its rows do by themselves.
fn inset(ladder: &Ladder) -> Div {
    div().when(ladder.touch, |part| part.px(space::BLOCK))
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
