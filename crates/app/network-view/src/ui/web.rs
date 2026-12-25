//! The pane of web access: whether agents here open web pages, what that does not reach, and the
//! votes that turn it on or off.
use valset_contract::Motion;
use view::Div;
use view::design::Tone;
use view::prelude::*;

use super::vote::{self, Begins};
use super::{Elsewhere, On, fact, group, heading, opens, quiet, waits_for};
use crate::NetworkSettings;
use crate::votes::Vote;
use crate::web::{State, Web};

const WEB_ACCESS: &str = "web access";
const NONE: &str = "Egress, which opens web pages for agents, does not run here.";
const IS_ON: &str = "Agents here can open public web pages.";
const IS_OFF: &str = "Agents here cannot open public web pages.";
const NEEDS_NODE: &str = "Web access is on, but no computer here answers for it yet. One that runs egress with the web permission, and not for its owner alone, does.";
const NEEDS_UPDATE: &str =
    "Egress, which opens web pages for agents here, is too old for this. Update it in Apps first.";
const PAGE_TOO_OLD: &str = "Egress asks for something this page is too old to name, so web access cannot be turned on from here. Update Validators in Apps first.";
const THROUGH: &str = "They go through every computer that runs egress with the web permission, and not for its owner alone, other people’s among them.";
const SERVICES: &str = "Services someone registered still reach the web. Taking a computer’s web permission away on the Nodes page stops them there.";
const COMMANDS: &str =
    "Commands an agent runs on a computer still reach the web through that computer.";
const SEARCH: &str =
    "An agent’s own web search is separate: open the agent in Agents, then Setup, Server tools.";

pub fn state(state: State) -> (String, Option<Tone>) {
    let (word, tone) = match state {
        State::On => ("On", None),
        State::NeedsNode => ("Needs a node", Some(Tone::Warning)),
        State::Off | State::NeedsUpdate | State::PageTooOld => ("Off", None),
    };
    (word.to_owned(), tone)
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

fn vote_for<'a>(on: On<'a>, motion: &Motion) -> Option<&'a Vote> {
    let mut votes = on.network.votes.iter();
    votes.find(|vote| vote.motion.as_ref() == Some(motion))
}

fn turn(on: On, web: &Web, cx: &mut Context<NetworkSettings>) -> Option<Div> {
    let votes: Vec<Option<&Vote>> = web.turn.iter().map(|motion| vote_for(on, motion)).collect();
    let least = votes
        .iter()
        .map(|vote| vote.map_or(&[][..], |vote| &vote.voters));
    let voters = least.min_by_key(|voters| voters.len())?;
    let is_open = votes.iter().any(Option::is_some);
    let voices = &on.network.voices;
    let has_all = votes
        .iter()
        .all(|vote| vote.is_some_and(|vote| vote.has_every_vote_of(voices)));
    let mine: Vec<Motion> = web
        .turn
        .iter()
        .filter(|motion| vote_for(on, motion).is_some_and(|vote| vote.has_a_vote_of(voices)))
        .cloned()
        .collect();
    let has_any = !mine.is_empty();
    let becomes = match web.is_on() {
        true => "Off",
        false => "On",
    };
    let change = is_open.then(|| fact("Proposed", becomes, on));
    let agreed = (is_open && !voters.is_empty()).then(|| vote::agreed(on, voters));
    let agreed = agreed.map(|agreed| fact("Agreed", agreed, on));
    let passes_alone = voices.len() as u64 >= on.network.needed;
    let label = match (is_open, web.is_on(), passes_alone) {
        (true, ..) => "Agree",
        (false, true, true) => "Turn off",
        (false, false, true) => "Turn on",
        (false, true, false) => "Propose turning it off",
        (false, false, false) => "Propose turning it on",
    };
    let motions = match has_all {
        true => mine,
        false => web.turn.clone(),
    };
    let allows = web.allows.iter().map(|allows| quiet(allows.clone(), on));
    let votes = [has_all, has_all && has_any];
    Some(
        group()
            .children(change)
            .children(agreed)
            .children(allows)
            .child(quiet(vote::proposed(on, Begins::AtOnce), on))
            .children(vote::verbs(
                on,
                "web",
                motions,
                (label, WEB_ACCESS),
                votes,
                cx,
            )),
    )
}

pub fn sections(on: On, cx: &mut Context<NetworkSettings>) -> Vec<Div> {
    let web = match waits_for(&on.view.web, on, NetworkSettings::read_web, cx) {
        Ok(Some(web)) => web,
        Ok(None) => return vec![quiet(NONE, on)],
        Err(waits) => return vec![waits],
    };
    let through = web.is_on().then(|| quiet(THROUGH, on));
    let elsewhere = match web.state {
        State::On | State::Off => None,
        State::NeedsNode => opens(on, Elsewhere::Nodes),
        State::NeedsUpdate | State::PageTooOld => opens(on, Elsewhere::Apps),
    };
    let top = group()
        .child(quiet(means(web.state), on))
        .children(elsewhere)
        .children(through);
    let turn = match on.network.votes_here() {
        true => turn(on, web, cx),
        false => Some(vote::who_decides(on)),
    };
    let beside = group()
        .child(heading("What this does not reach", on))
        .child(quiet(SERVICES, on))
        .child(quiet(COMMANDS, on))
        .child(quiet(SEARCH, on));
    [Some(top), turn, Some(beside)]
        .into_iter()
        .flatten()
        .collect()
}
