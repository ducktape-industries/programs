//! The pane of web access: whether agents here open web pages, what that does not reach, and the
//! vote that turns it on or off.
use view::Div;
use view::design::Kind;
use view::prelude::*;

use super::list::State as Stands;
use super::{Elsewhere, On, group, heading, opens, quiet, vote, waits_for};
use crate::Operations;
use crate::setting::Setting;
use crate::votes::Vote;
use crate::web::{State, Web};

const NONE: Words = crate::sentences::egress_which_opens_web_pages_for;

pub fn state(state: State) -> Stands {
    match state {
        State::On => Stands::plain(say!(on)),
        State::NeedsNode => Stands::marked(say!(needs_node)),
        State::Off | State::NeedsUpdate | State::PageTooOld => Stands::plain(say!(off)),
    }
}

fn means(state: State) -> &'static str {
    match state {
        State::On => say!(agents_here_can_open_public),
        State::NeedsNode => say!(web_access_is_on_but),
        State::Off => say!(agents_here_cannot_open_public),
        State::NeedsUpdate => say!(egress_which_opens_web_pages),
        State::PageTooOld => say!(egress_asks_for_something_this),
    }
}

/// The press that turns it, where no vote for the same is open.
fn turns(on: On, web: &Web, cx: &mut Context<Operations>) -> Option<Div> {
    let turn = web.turn.as_ref();
    let turn = turn.filter(|turn| !on.network.is_open(&turn.motion))?;
    let label = match web.is_on() {
        true => say!(start_vote_to_turn_it),
        false => say!(start_vote_to_turn_it_on),
    };
    let allows = turn.allows.iter().map(|allows| quiet(allows.clone(), on));
    let id = "network-web-turn".to_owned();
    let asked = (turn.motion.clone(), turn.allows.join("\n"));
    let press = vote::press(on, (id, label), Kind::Primary, asked, cx);
    Some(
        group()
            .children(allows)
            .child(vote::starts(on, vec![press])),
    )
}

pub fn sections(on: On, cx: &mut Context<Operations>) -> Vec<Div> {
    let web = match waits_for(&on.view.web, on, Operations::read_web, cx) {
        Ok(Some(web)) => web,
        Ok(None) => return vec![quiet(NONE, on)],
        Err(waits) => return vec![waits],
    };
    let through = web
        .is_on()
        .then(|| quiet(say!(they_go_through_every_computer), on));
    let elsewhere = match web.state {
        State::On | State::Off => None,
        State::NeedsNode => opens(on, Elsewhere::Egress),
        State::NeedsUpdate | State::PageTooOld => opens(on, Elsewhere::Software),
    };
    let top = group()
        .child(quiet(means(web.state), on))
        .children(elsewhere)
        .children(through);
    let turn = web.turn.as_ref().map(|turn| abi::encode(&turn.motion));
    let is_for_it = |vote: &&Vote| {
        let turns = turn.as_ref() == Some(&vote.open.motion);
        turns | vote.is_for(Setting::Web)
    };
    let votes = on.network.votes.iter().filter(is_for_it);
    let votes: Vec<Div> = votes.map(|open| vote::open(on, open)).collect();
    let beside = group()
        .child(heading(
            "network-head-not-reached",
            say!(what_this_does_not_reach),
            on,
        ))
        .child(quiet(say!(services_someone_registered_still_reach), on))
        .child(quiet(say!(commands_agent_runs_on_computer), on))
        .child(quiet(say!(agents_own_web_search_is), on));
    let turns = turns(on, web, cx);
    let first = std::iter::once(top).chain(votes);
    first.chain(turns).chain([beside]).collect()
}
