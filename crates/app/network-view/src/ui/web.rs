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

const NONE: &str = "Egress, which opens web pages for agents, does not run here.";
const IS_ON: &str = "Agents here can open public web pages.";
const IS_OFF: &str = "Agents here cannot open public web pages.";
const NEEDS_NODE: &str = "Web access is on, but no computer here answers for it yet. One that runs egress with the web permission, and not for its owner alone, does.";
const NEEDS_UPDATE: &str = "Egress, which opens web pages for agents here, is too old for this. Update it in Software first.";
const PAGE_TOO_OLD: &str = "Egress asks for something this page is too old to name, so web access cannot be turned on from here. Update Operations in Software first.";
const THROUGH: &str = "They go through every computer that runs egress with the web permission, and not for its owner alone, other people’s among them.";
const SERVICES: &str = "Services someone registered still reach the web. Taking a computer’s web permission away on the Nodes page stops them there.";
const COMMANDS: &str =
    "Commands an agent runs on a computer still reach the web through that computer.";
const SEARCH: &str =
    "An agent’s own web search is separate: open the agent in Agents, then Setup, Server tools.";

pub fn state(state: State) -> Stands {
    match state {
        State::On => Stands::plain("On"),
        State::NeedsNode => Stands::marked("Needs a node"),
        State::Off | State::NeedsUpdate | State::PageTooOld => Stands::plain("Off"),
    }
}

fn means(state: State) -> &'static str {
    match state {
        State::On => IS_ON,
        State::NeedsNode => NEEDS_NODE,
        State::Off => IS_OFF,
        State::NeedsUpdate => NEEDS_UPDATE,
        State::PageTooOld => PAGE_TOO_OLD,
    }
}

/// The press that turns it, where no vote for the same is open.
fn turns(on: On, web: &Web, cx: &mut Context<Operations>) -> Option<Div> {
    let turn = web.turn.as_ref();
    let turn = turn.filter(|turn| !on.network.is_open(&turn.motion))?;
    let label = match web.is_on() {
        true => "Start a vote to turn it off",
        false => "Start a vote to turn it on",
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
    let through = web.is_on().then(|| quiet(THROUGH, on));
    let elsewhere = match web.state {
        State::On | State::Off => None,
        State::NeedsNode => opens(on, Elsewhere::Nodes),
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
        .child(heading("What this does not reach", on))
        .child(quiet(SERVICES, on))
        .child(quiet(COMMANDS, on))
        .child(quiet(SEARCH, on));
    let turns = turns(on, web, cx);
    let first = std::iter::once(top).chain(votes);
    first.chain(turns).chain([beside]).collect()
}
