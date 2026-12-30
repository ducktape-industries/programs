//! The pane of the short link: whether it opens this network from anywhere, what the servers keep for
//! that, and the vote that turns it on or off.
use ducklink::NetworkLink;
use view::Div;
use view::design::Kind;
use view::prelude::*;

use super::list::State as Stands;
use super::{Elsewhere, On, group, heading, opens, quiet, vote, waits_for};
use crate::Operations;
use crate::link::{Link, State};
use crate::setting::Setting;

const NONE: Words = crate::sentences::halo_which_keeps_this_choice;

pub fn state(state: State) -> Stands {
    match state {
        State::On => Stands::plain(say!(on)),
        State::NotTaken => Stands::marked(say!(not_working_yet)),
        State::Off => Stands::plain(say!(off)),
        State::NoServer => Stands::plain(say!(needs_server)),
    }
}

/// This network's own link, as somebody types it.
fn own(on: On) -> String {
    let network = on.view.chain.parse().ok();
    let link = network.map(|network| {
        let brings = None;
        NetworkLink { network, brings }.to_string()
    });
    link.unwrap_or_default()
}

fn means(on: On, state: State) -> String {
    let takes_invites = on.network.answers_its_own_alone();
    match state {
        State::On if takes_invites => say!(link_opens_this_network_from, link = own(on)),
        State::On => say!(link_opens_it_to_anyone, link = own(on)),
        State::NotTaken => say!(it_is_on_but_no).to_owned(),
        State::Off => say!(link_opens_it_only_for, link = own(on)),
        State::NoServer => say!(this_network_names_no_server).to_owned(),
    }
}

fn told(on: On, servers: &[String]) -> Div {
    let lines = design::agreed_to_with_a_short_link(servers);
    let head = heading("network-head-told", say!(what_others_can_learn), on);
    let lines = lines.into_iter().map(|line| quiet(line, on));
    group().child(head).children(lines)
}

/// The press that turns it, where no vote for the same is open.
fn turns(on: On, link: &Link, cx: &mut Context<Operations>) -> Option<Div> {
    let turn = link.turn.as_ref();
    let turn = turn.filter(|motion| !on.network.is_open(motion))?;
    let label = match link.state {
        State::On | State::NotTaken => say!(start_vote_to_turn_it),
        State::Off | State::NoServer => say!(start_vote_to_turn_it_on),
    };
    let id = "network-link-turn".to_owned();
    let asked = (turn.clone(), String::new());
    let press = vote::press(on, (id, label), Kind::Primary, asked, cx);
    Some(vote::starts(on, vec![press]))
}

pub fn sections(on: On, cx: &mut Context<Operations>) -> Vec<Div> {
    let link = match waits_for(&on.view.link, on, Operations::read_link, cx) {
        Ok(Some(link)) => link,
        Ok(None) => return vec![quiet(NONE, on)],
        Err(waits) => return vec![waits],
    };
    let elsewhere = match link.state {
        State::On | State::Off => None,
        State::NotTaken => opens(on, Elsewhere::Software),
        State::NoServer => opens(on, Elsewhere::Invites),
    };
    let means = quiet(means(on, link.state), on);
    let top = group().child(means).children(elsewhere);
    let is_kept_somewhere = !link.servers.is_empty();
    let told = is_kept_somewhere.then(|| told(on, &link.servers));
    let votes = vote::open_for(on, Setting::Link);
    let votes: Vec<Div> = votes.map(|open| vote::open(on, open)).collect();
    let turns = turns(on, link, cx);
    let first = std::iter::once(top).chain(told);
    first.chain(votes).chain(turns).collect()
}
