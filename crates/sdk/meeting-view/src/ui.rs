//! What a page that makes invites says where this network names no server: where a device has to be for
//! an invite to lead it here, what a server that leads one from elsewhere does, and each that this
//! network could name, with its vote (README).
use halo_contract::Coordinator;
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, FontWeight, Reread};
pub use vote_view::ui::Shown;

use crate::{Choice, Meeting, Meets, ask, reads_choices_anew, reads_way_anew};

/// Where a device has to be, as whoever invites it reads it.
pub fn nearby(network: Option<&str>) -> String {
    match network {
        Some(network) => say!(it_has_to_be_nearby, network),
        None => say!(it_has_to_be_nearby_here).to_owned(),
    }
}

/// Why an invite that does not say where a computer is ([`crate::says_where`]) brings nobody in.
pub fn says_no_where(network: Option<&str>) -> String {
    match network {
        Some(network) => say!(invite_doesnt_say_where, network),
        None => say!(invite_doesnt_say_where_here).to_owned(),
    }
}

fn why(network: Option<&str>) -> String {
    match network {
        Some(network) => say!(invite_needs_a_server, network),
        None => say!(invite_needs_a_server_here).to_owned(),
    }
}

fn does(network: &str) -> String {
    say!(such_server_tells_new_device, network)
}

pub(crate) fn title(servers: usize, used_by: &[String]) -> String {
    let networks = design::listed(used_by);
    match (servers, used_by.len()) {
        (1, 0) => say!(use_this_server).to_owned(),
        (_, 0) => say!(use_these_servers).to_owned(),
        (1, count) => say!(use_the_server_of, networks, count),
        (_, count) => say!(use_the_servers_of, networks, count),
    }
}

pub(crate) fn note(choice: &Choice, network: &str) -> String {
    let at: Vec<String> = choice.servers.iter().map(|it| it.at.clone()).collect();
    let at = design::listed(&at);
    let leads = match choice.used_by.as_slice() {
        [] => say!(invite_then_leads_through, at),
        used_by => {
            let (networks, count) = (design::listed(used_by), used_by.len());
            say!(invite_then_leads_through_shared, at, networks, count)
        }
    };
    let does = does(network);
    let anywhere = say!(invites_can_bring_anyone_in);
    let earlier = say!(earlier_invites_stay_nearby);
    format!("{anywhere}\n{leads} {does}\n{earlier}")
}

fn group() -> Div {
    div().flex().flex_col().gap(design::space::SM)
}

fn headed(id: String, words: impl Into<SharedString>, ladder: &Ladder) -> Div {
    let heading = div()
        .id(id)
        .role(Role::Heading)
        .aria_level(3)
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(words.into());
    group().child(heading)
}

fn addresses(servers: &[Coordinator], theme: &Theme) -> Div {
    let each = servers.iter().map(|server| {
        div()
            .font_family(design::fonts::FAMILY_MONO)
            .text_size(design::text::SECONDARY)
            .text_color(theme.foreground)
            .child(server.at.clone())
    });
    div().flex().flex_col().children(each)
}

fn press<V: Meets>(
    meeting: &Meeting,
    (at, choice): (usize, &Choice),
    network: &str,
    shown: Shown,
    cx: &mut Context<V>,
) -> Div {
    let (motion, says) = (choice.motion.clone(), note(choice, network));
    let pressed = cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| {
        ask(view, (motion.clone(), says.clone()), cx);
    });
    let asking = meeting.asking.as_ref();
    let id = format!("meeting/ask/{at}");
    let label = vote_view::ui::ASK;
    let press = design::button(id, label, shown.ladder, shown.theme, pressed)
        .kind(Kind::Primary)
        .enabled(asking.is_none())
        .busy(asking.is_some_and(|asking| asking.motion == choice.motion));
    div().flex().child(press)
}

fn choices<V: Meets>(
    meeting: &Meeting,
    network: &str,
    shown: Shown,
    cx: &mut Context<V>,
) -> Vec<Div> {
    let Shown { ladder, theme, .. } = shown;
    let Some(choices) = meeting.choices.ready() else {
        let slot = ("meeting/choices", &meeting.choices);
        let unread = unread(slot, reads_choices_anew, shown, cx);
        let reading = || {
            div().child(design::reading(
                "meeting/reading",
                say!(reading_which_server_this_network),
                theme,
            ))
        };
        return vec![unread.unwrap_or_else(reading)];
    };
    if choices.each.is_empty() {
        let none = headed("meeting/none".to_owned(), say!(name_server), ladder);
        return vec![none.child(design::quiet(say!(no_network_linked_to_this), theme))];
    }
    let each = choices.each.iter().enumerate();
    each.map(|(at, choice)| {
        let title = title(choice.servers.len(), &choice.used_by);
        let headed = headed(format!("meeting/choice/{at}"), title, ladder)
            .child(addresses(&choice.servers, theme));
        match &choice.vote {
            Some(vote) => {
                let path = ["vote", vote.id.as_str()];
                let page = ducklink::mint(shown.chain, valset_contract::PROGRAM, &path);
                headed.child(vote_view::ui::stands(vote, choices.needed, page, shown))
            }
            None if choices.asks => {
                let press = press(meeting, (at, choice), network, shown, cx);
                headed.child(vote_view::ui::starts(
                    press,
                    &choices.voters,
                    choices.needed,
                    shown,
                ))
            }
            None => headed.child(design::quiet(say!(validators_cant_be_asked_for), theme)),
        }
    })
    .collect()
}

fn unread<V: Meets, T>(
    (name, slot): (&str, &Reread<T>),
    reads_anew: fn(&mut V, &mut Context<V>),
    shown: Shown,
    cx: &mut Context<V>,
) -> Option<Div> {
    let Shown { ladder, theme, .. } = shown;
    let why = design::sentence(slot.unread()?);
    let said = match slot.is_tried() {
        true => design::refused_again(name, why, ladder, theme),
        false => {
            let again = cx.listener(move |view: &mut V, _: &ClickEvent, _, cx| {
                reads_anew(view, cx);
            });
            design::refused(name, why, ladder, theme, again)
        }
    };
    Some(div().child(said.px_0()))
}

/// How a device comes in from elsewhere, where no server leads one here yet; else why that can't be read.
pub fn elsewhere<V: Meets>(
    meeting: &Meeting,
    network: Option<&str>,
    shown: Shown,
    cx: &mut Context<V>,
) -> Option<Div> {
    let Shown { ladder, theme, .. } = shown;
    if !meeting.names_no_server() {
        return unread(("meeting", &meeting.way), reads_way_anew, shown, cx);
    }
    let title = say!(from_anywhere_else);
    let headed = headed("meeting/elsewhere".to_owned(), title, ladder);
    let quiet = |id: &'static str, words: String| {
        div()
            .id(id)
            .text_type(ladder.secondary)
            .text_color(theme.muted)
            .child(words)
    };
    let why = quiet("meeting/why", why(network));
    let network = network.unwrap_or(say!(this_network_in_text));
    let does = quiet("meeting/does", does(network));
    let refused = meeting.refused.clone().map(|why| {
        design::alerted(div().id("meeting/ask/refused"))
            .text_type(ladder.secondary)
            .text_color(theme.danger)
            .child(why)
    });
    let told = headed.child(why).child(does);
    let column = div().flex().flex_col().gap(design::space::XL).child(told);
    Some(
        column
            .children(choices(meeting, network, shown, cx))
            .children(refused),
    )
}
