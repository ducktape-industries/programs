//! What a page that makes invites says where one leads nobody here: that it does not and why, what a
//! server that would mend it does, and each that this network could name, with its vote (README).
use halo_contract::Coordinator;
use view::design::{Kind, Ladder};
use view::prelude::*;
use view::{Div, FontWeight, Reread, Stateful};
pub use vote_view::ui::Shown;

use crate::{Choice, Meeting, Meets, ask, reads_choices_anew, reads_way_anew};

pub(crate) const ASKED: &str = "The validators are asked for the server";
const TITLE: &str = "No phone or computer can come in with an invite yet";
const NONE: &str = "Name a server";
const NONE_KNOWN: &str = "No network linked to this one is known to use one. Ask an agent here to put one to the validators, by its address and its key. Anyone can run one on a computer that others can reach from outside.";
const CANNOT_ASK: &str =
    "The validators can't be asked for it from here yet. Update this network in Software first.";
const READING: &str = "Reading which server this network could name";
const PRESS: &str = "Ask the validators";
const HERE: &str = "this network";

fn why(network: Option<&str>) -> String {
    let here = network.unwrap_or(HERE);
    let named = network.unwrap_or("This network");
    format!(
        "An invite leads a device here through a small server that introduces it to one of {here}'s computers. {named} names no such server, so an invite made now brings nobody in, at home or away."
    )
}

fn does(network: &str) -> String {
    format!(
        "Such a server tells a new device and a computer of {network} where the other is, so they can connect. It sees their keys and outside addresses, and nothing they say to each other. While it is down, new devices can't find {network}. The same kind of vote takes it off again."
    )
}

pub(crate) fn title(servers: usize, used_by: &[String]) -> String {
    let networks = design::listed(used_by);
    match (servers, used_by.len()) {
        (1, 0) => "Use this server".to_owned(),
        (_, 0) => "Use these servers".to_owned(),
        (1, 1) => format!("Use the server {networks} uses"),
        (_, 1) => format!("Use the servers {networks} uses"),
        (1, _) => format!("Use the server {networks} use"),
        _ => format!("Use the servers {networks} use"),
    }
}

pub(crate) fn note(choice: &Choice, network: &str) -> String {
    let at: Vec<String> = choice.servers.iter().map(|it| it.at.clone()).collect();
    let at = design::listed(&at);
    let too = match choice.used_by.as_slice() {
        [] => String::new(),
        [one] => format!(", which {one} uses too"),
        several => format!(", which {} use too", design::listed(several)),
    };
    let does = does(network);
    format!(
        "New phones and computers can come in with an invite, at home or away.\nAn invite then leads them through {at}{too}. {does}\nInvites made before this still bring nobody in: make new ones after it."
    )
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
    let press = design::button(id, PRESS, shown.ladder, shown.theme, pressed)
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
        let reading = || div().child(design::reading("meeting/reading", READING, theme));
        return vec![unread.unwrap_or_else(reading)];
    };
    if choices.each.is_empty() {
        let none = headed("meeting/none".to_owned(), NONE, ladder);
        return vec![none.child(design::quiet(NONE_KNOWN, theme))];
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
            None => headed.child(design::quiet(CANNOT_ASK, theme)),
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
    let warned = warned("meeting/missing", TITLE, why(network), ladder, theme);
    let network = network.unwrap_or(HERE);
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
