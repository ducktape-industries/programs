//! What a page that makes invites says where one leads nobody here: that it does not and why, what a
//! server that would mend it does, and each that this network could name, with its vote (README).
use halo_contract::Coordinator;
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, FontWeight, Reread, Stateful};
pub use vote_view::ui::Shown;

use crate::{Choice, Meeting, Meets, ask, reads_choices_anew, reads_way_anew};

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
    let earlier = say!(earlier_invites_bring_nobody);
    format!("{anywhere}\n{leads} {does}\n{earlier}")
}

fn group() -> Div {
    div().flex().flex_col().gap(design::space::SM)
}

pub fn warned(
    name: &str,
    title: &str,
    why: impl Into<SharedString>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let title = div()
        .id(format!("{name}-title"))
        .text_type(ladder.body)
        .font_weight(FontWeight::MEDIUM)
        .child(title.to_owned());
    let why = div()
        .id(format!("{name}-why"))
        .text_type(ladder.secondary)
        .child(why.into());
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(design::space::HAIR)
        .child(title)
        .child(why);
    div()
        .id(name.to_owned())
        .flex()
        .items_start()
        .gap(design::space::SM)
        .p(design::space::LG)
        .bg(theme.warning_soft)
        .child(design::icon("triangle-alert", ladder.icon_row).text_color(theme.warning))
        .child(words)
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
    let press = design::button(id, say!(ask_validators), shown.ladder, shown.theme, pressed)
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
                headed.child(vote_view::ui::starts(press, shown))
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

pub fn missing<V: Meets>(
    meeting: &Meeting,
    network: Option<&str>,
    shown: Shown,
    cx: &mut Context<V>,
) -> Option<Div> {
    let Shown { ladder, theme, .. } = shown;
    if !meeting.leads_nobody() {
        return unread(("meeting", &meeting.way), reads_way_anew, shown, cx);
    }
    let warned = warned(
        "meeting/missing",
        say!(no_phone_or_computer_can),
        why(network),
        ladder,
        theme,
    );
    let network = network.unwrap_or(say!(this_network_in_text));
    let does = div()
        .id("meeting/does")
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .child(does(network));
    let refused = meeting.refused.clone().map(|why| {
        design::alerted(div().id("meeting/ask/refused"))
            .text_type(ladder.secondary)
            .text_color(theme.danger)
            .child(why)
    });
    let told = group().gap(design::space::LG).child(warned).child(does);
    let column = div().flex().flex_col().gap(design::space::XL).child(told);
    Some(
        column
            .children(choices(meeting, network, shown, cx))
            .children(refused),
    )
}
