//! The page of where a device meets this network from elsewhere (`meet.rs`): the servers that introduce one, or each this
//! network could name, and its own link; the validators change either by a vote.
use setting_view::Keeps;
use setting_view::ui::{self as setting, On, group, heading, quiet};
use view::design::Ladder;
use view::methods::Lead;
use view::prelude::*;
use view::{Div, Stateful};

use super::computers;
use super::parts::{self, Elsewhere};
use crate::Nodes;
use crate::meet::{Choice, Link, Meet, State, choices, own_link, turns_the_link};

pub(super) fn title() -> &'static str {
    say!(getting_here_from_anywhere)
}

fn addresses(servers: &[String], on: On) -> Div {
    let each = servers.iter().map(|at| {
        div()
            .font_family(design::fonts::FAMILY_MONO)
            .text_type(on.ladder.secondary)
            .text_color(on.theme.foreground)
            .child(at.clone())
    });
    div().flex().flex_col().children(each)
}

fn could_name(
    on: On,
    network: &str,
    (at, choice): (usize, Choice),
    cx: &mut Context<Nodes>,
) -> Div {
    let Choice { offer, vote } = choice;
    let head = heading(format!("nodes-server-{at}"), offer.names(), on);
    let named = group().child(head).child(addresses(&offer.addresses(), on));
    if let Some(vote) = vote {
        return named.child(setting::stands(on, vote));
    }
    let id = format!("nodes-server-{at}-ask");
    let asked = (offer.motion(), offer.note(network));
    let label = vote_view::ui::ASK.said();
    let press = setting::press(on, (id, label), asked, say!(naming_server), cx);
    named.child(setting::starts(on, press))
}

fn servers(on: On, network: &str, read: &Meet, cx: &mut Context<Nodes>) -> Vec<Div> {
    if !read.servers.is_empty() {
        let at: Vec<String> = read.servers.iter().map(|it| it.at.clone()).collect();
        let head = heading("nodes-servers", say!(servers_its_computers_meet_at), on);
        let does = quiet(meeting_view::ui::does(Some(network)), on);
        return vec![group().child(head).child(addresses(&at, on)).child(does)];
    }
    let told = meeting_view::ui::told(Some(network), on.ladder, on.theme);
    let choices = choices(&read.offers, &on.open.votes);
    if choices.is_empty() {
        let head = heading("nodes-no-server", say!(name_server), on);
        let none = quiet(say!(no_network_linked_to_this), on);
        return vec![told, group().child(head).child(none)];
    }
    let choices = choices.into_iter().enumerate();
    let choices = choices.map(|choice| could_name(on, network, choice, cx));
    std::iter::once(told).chain(choices).collect()
}

/// Whether the reader's app finds the network by its link, true where the app doesn't say.
fn leads_here(view: &Nodes) -> bool {
    matches!(view.lead, None | Some(Lead::Link(_)))
}

fn means(view: &Nodes, on: On, link: &Link) -> String {
    let own = own_link(&on.setting.chain);
    match link.state {
        State::On if !leads_here(view) => {
            say!(
                link_is_kept_elsewhere,
                link = own,
                servers = design::listed(&link.servers)
            )
        }
        State::On if link.takes_invites => say!(link_opens_this_network_from, link = own),
        State::On => say!(link_opens_it_to_anyone, link = own),
        State::NotTaken => say!(it_is_on_but_no).to_owned(),
        State::Off => say!(link_opens_it_only_for, link = own),
        State::NoServer => say!(this_network_names_no_server).to_owned(),
    }
}

fn told(on: On, link: &Link) -> Div {
    let lines = design::agreed_to_with_a_short_link(&link.servers, link.shows_its_address);
    let head = heading("nodes-link-told", say!(what_others_can_learn), on);
    let lines = lines.into_iter().map(|line| quiet(line, on));
    group().child(head).children(lines)
}

/// The press that turns it, where no vote for the same is open.
fn turns(on: On, link: &Link, cx: &mut Context<Nodes>) -> Option<Div> {
    let turn = link.turn.as_ref();
    let turn = turn.filter(|motion| !on.is_open(motion))?;
    let (label, does) = match link.state {
        State::On | State::NotTaken => (say!(start_vote_to_turn_it), say!(network_link_turned_off)),
        State::Off | State::NoServer => {
            (say!(start_vote_to_turn_it_on), say!(network_link_turned_on))
        }
    };
    let asked = (turn.clone(), String::new());
    let press = setting::press(on, ("nodes-link-turn", label), asked, does, cx);
    Some(setting::starts(on, press))
}

fn network_link(view: &Nodes, on: On, link: &Link, cx: &mut Context<Nodes>) -> Vec<Div> {
    let software = (link.state == State::NotTaken)
        .then(|| parts::opens(view, Elsewhere::Software, on.ladder, on.theme));
    let software = software.flatten();
    let top = group()
        .child(heading("nodes-link", say!(network_link), on))
        .child(quiet(means(view, on, link), on))
        .children(software.map(|open| div().flex().child(open.small())));
    let is_kept_somewhere = !link.servers.is_empty();
    let told = is_kept_somewhere.then(|| told(on, link));
    let open = on.open.votes.iter().filter_map(|vote| {
        let title = match turns_the_link(vote)? {
            true => say!(network_link_on),
            false => say!(network_link_off),
        };
        Some(setting::vote(on, title, vote))
    });
    let turns = turns(on, link, cx);
    let top = std::iter::once(top).chain(told);
    top.chain(open).chain(turns).collect()
}

fn sections(
    view: &Nodes,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Result<Vec<Div>, Div> {
    let on = setting::on(view, ladder, theme, cx)?;
    let read = setting::read(&view.met, <Nodes as Keeps>::read, ladder, theme, cx)?;
    let servers = servers(on, &computers::network(view), read, cx);
    let link = network_link(view, on, &read.link, cx);
    Ok(servers.into_iter().chain(link).collect())
}

pub(super) fn render(
    view: &Nodes,
    one_page: bool,
    ladder: &Ladder,
    theme: &Theme,
    cx: &mut Context<Nodes>,
) -> Stateful<Div> {
    let head = (!one_page).then(|| computers::head("nodes-meet-title", title(), ladder));
    let problems = setting::problems(&view.setting, ladder, theme);
    let problems = (!problems.is_empty()).then(|| group().children(problems));
    let sections = sections(view, ladder, theme, cx).unwrap_or_else(|waits| vec![waits]);
    let head = head.map(|head| div().child(head));
    let each = head.into_iter().chain(problems).chain(sections);
    let each = each.map(|section| design::section(theme).child(section));
    div().id("nodes-meet").flex().flex_col().children(each)
}
