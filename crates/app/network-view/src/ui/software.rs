//! The pane of the network's own software: what is newest and where it comes from, how far the
//! computers are with it, and the vote that takes the network there.
use valset_contract::Motion;
use valset_contract::protocol::Upgrade;
use view::design::Kind;
use view::prelude::*;
use view::{Div, Stateful};

use super::request::Approval;
use super::{On, computers, danger, fact, group, heading, quiet, request, source, vote, waits_for};
use crate::by_vote::ByVote;
use crate::releases::{Arrival, Files};
use crate::software::Software;
use crate::votes::{Vote, vouches};
use crate::{Busy, NetworkSettings, words};

const RESTARTS: &str = "each computer restarts into the new version by itself. The network may pause for a moment meanwhile.";
const NOT_YOURS: &str =
    "Whoever this network tells of its updates has it brought here, or the validators’ vote does.";
const BROUGHT_FIRST: &str =
    "Its files are brought here first. The validators are asked to approve it after that.";
const FOR_ITS_OWN_NODE: &str = "This network cannot tell yet what its computers run, so each validator votes for itself. Run this command on each of your validators that already runs the version this begins.";

fn from(on: On, arrival: &Arrival) -> Div {
    let release = design::grouped(arrival.release);
    let changes = (!arrival.note.is_empty()).then(|| arrival.note.clone());
    let from = format!("{} · release {release}", arrival.from);
    group()
        .children(changes.map(|changes| fact("What changes", changes, on)))
        .child(fact("From", from, on))
}

fn fetch(on: On, arrival: &Arrival, cx: &mut Context<NetworkSettings>) -> Option<Div> {
    let words = match &arrival.files {
        Files::Here => return None,
        Files::OnTheWay => quiet("Its files are being brought here.", on),
        Files::Failed(why) => danger(format!("Bringing it here failed: {why}"), on),
        Files::There => quiet(BROUGHT_FIRST, on),
    };
    let words = group().child(words);
    if !arrival.waits_to_be_fetched() {
        return Some(words);
    }
    if !arrival.yours {
        return Some(words.child(quiet(NOT_YOURS, on)));
    }
    let label = match arrival.files {
        Files::Failed(_) => "Try again",
        _ => "Update",
    };
    let arrival = arrival.clone();
    let pressed = cx.listener(move |view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
        view.fetch(arrival.clone(), cx);
    });
    let verb = design::button(
        "network-software-fetch",
        label,
        on.ladder,
        on.theme,
        pressed,
    )
    .kind(Kind::Primary)
    .enabled(on.view.busy.is_none())
    .busy(on.view.busy == Some(Busy::Fetching));
    Some(words.child(div().flex().child(verb)))
}

fn bringing(on: On) -> Option<Div> {
    let Some(Busy::Bringing { done, of }) = on.view.busy else {
        return None;
    };
    let (done, of) = (
        design::grouped(done as u64),
        design::plural(of as u64, "file", "files"),
    );
    let words = format!("Bringing the new version onto the network: {done} of {of}.");
    Some(quiet(words, on))
}

fn update(on: On, software: &Software, update: &ByVote, cx: &mut Context<NetworkSettings>) -> Div {
    let once = request::once_approved(on.network);
    let is_voted = software.needed > 1 || update.leading().is_some();
    let votes = is_voted.then(|| computers::votes(on, software, update));
    let press = ("Ask for approval", Kind::Primary);
    group()
        .child(quiet(format!("{once}, {RESTARTS}"), on))
        .children(source::another(on, software, update, cx))
        .children(votes)
        .children(bringing(on))
        .child(computers::approval(on, software, update, press, cx))
}

/// What passes with a vote this page does not itself offer, as the end of a sentence.
fn then(motion: &Motion) -> &'static str {
    match motion {
        Motion::Core(_) | Motion::CoreUpdate(_) => RESTARTS,
        Motion::Upgrade(_) | Motion::UpgradeVouched(_) | Motion::Begin(_) => {
            "the new rules begin for every computer."
        }
        _ => "it takes effect.",
    }
}

fn by_a_request(
    on: On,
    software: &Software,
    (vote, motion): (&Vote, &Motion),
    cx: &mut Context<NetworkSettings>,
) -> Div {
    let once = request::once_approved(on.network);
    let begins_rules = matches!(motion, Motion::Upgrade(_) | Motion::Begin(_));
    let warns = begins_rules.then(|| quiet(computers::RULES_BEGIN, on));
    let words = group()
        .child(quiet(format!("{once}, {}", then(motion)), on))
        .children(warns);
    if !software.can_ask() {
        let is_said_already = software.core.after_valset;
        return words.children((!is_said_already).then(|| computers::valset_first(on)));
    }
    let has_voted = vote.has_a_vote_of(&software.voices);
    let approval = Approval {
        ask_id: format!("network-ask-{}", vote.id),
        take_back_id: format!("network-take-back-{}", vote.id),
        request: software.request_for(motion),
        voted: has_voted.then(|| motion.clone()),
    };
    let asked = motion.clone();
    let ask = move |view: &mut NetworkSettings, cx: &mut Context<NetworkSettings>| {
        view.ask(asked.clone(), cx);
    };
    words.child(approval.shown(on, ("Ask for approval", Kind::Outline), ask, cx))
}

/// A vote for the validators' own nodes, cast on each by its command.
fn by_command(on: On, (vote, change): (&Vote, &Upgrade), cx: &mut Context<NetworkSettings>) -> Div {
    let voices = &on.network.voices;
    let is_still_to_run = on.network.votes_here() && !vote.has_every_vote_of(voices);
    let to_run = is_still_to_run.then(|| {
        let command = computers::command(on, change, cx);
        group().child(quiet(FOR_ITS_OWN_NODE, on)).child(command)
    });
    let motions = vote.motion.iter().cloned().collect();
    let votes = [true, vote.has_a_vote_of(voices)];
    let about = words::title(on.network, vote);
    let take_back = vote::verbs(on, &vote.id, motions, ("", &about), votes, cx);
    group().children(to_run).children(take_back)
}

fn also_waits(
    on: On,
    software: &Software,
    vote: &Vote,
    cx: &mut Context<NetworkSettings>,
) -> Stateful<Div> {
    let goes_on = vote.motion.as_ref().map(|motion| match vouches(motion) {
        Some(change) => by_command(on, (vote, &change), cx),
        None => by_a_request(on, software, (vote, motion), cx),
    });
    group()
        .id(ElementId::Name(format!("network-vote-{}", vote.id).into()))
        .child(heading(words::title(on.network, vote), on))
        .child(fact("Agreed", vote::agreed(on, &vote.voters), on))
        .children(goes_on)
}

pub fn sections(on: On, cx: &mut Context<NetworkSettings>) -> Vec<Div> {
    let software = match waits_for(&on.view.software, on, NetworkSettings::read_software, cx) {
        Ok(software) => software,
        Err(waits) => return vec![waits],
    };
    let arrival = software.arrival.as_ref();
    let fetches = arrival.and_then(|arrival| fetch(on, arrival, cx));
    let is_here = arrival.is_none_or(Arrival::is_here);
    let goes = software.core.update.as_ref().filter(|_| is_here);
    let goes = goes.map(|goes| update(on, software, goes, cx));
    let top = group()
        .children(arrival.map(|arrival| from(on, arrival)))
        .children(computers::section(on, software, cx))
        .children(fetches)
        .children(goes);
    let votes = on.network.votes.iter().filter(|vote| {
        let motion = vote.motion.as_ref().map(abi::encode);
        let is_the_panes_own = motion.is_some_and(|motion| software.takes(&motion));
        vote.setting() == Some(crate::setting::Setting::Software) && !is_the_panes_own
    });
    let mut others = Vec::new();
    for other in votes {
        others.push(also_waits(on, software, other, cx));
    }
    let another = (!others.is_empty()).then(|| {
        let head = heading("Also waiting for votes", on);
        group().child(head).children(others)
    });
    let sections = [Some(top), another, Some(vote::who_decides(on))];
    sections.into_iter().flatten().collect()
}
