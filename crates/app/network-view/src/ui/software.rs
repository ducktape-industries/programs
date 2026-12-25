//! The pane of the network's own software: what is newest and where it comes from, how far the
//! computers are with it, and the vote that takes the network there.
use view::Div;
use view::design::Kind;
use view::prelude::*;

use super::{On, computers, danger, fact, group, heading, quiet, source, vote, waits_for};
use crate::by_vote::{ByVote, Goes};
use crate::releases::{Arrival, Files};
use crate::software::Software;
use crate::{Busy, NetworkSettings};

const RESTARTS: &str = "each computer restarts into the new version by itself. The network may pause for a moment meanwhile.";
const OLDER_STOP: &str =
    "A computer still on an older version stops following the network until it is updated.";
const NOT_YOURS: &str =
    "Whoever this network tells of its updates has it brought here, or the validators’ vote does.";
const BROUGHT_FIRST: &str = "Its files are brought here first. The vote comes after that.";

fn does(software: &Software, update: &ByVote) -> String {
    match (&update.goes, software.passes_alone()) {
        (Goes::Core { .. }, true) => format!("When you update, {RESTARTS}"),
        (Goes::Core { .. }, false) => {
            format!("Once enough validators have voted, {RESTARTS}")
        }
        (Goes::Version { .. }, true) => format!(
            "When you update, the network moves to the newest version by itself a little later. {OLDER_STOP}"
        ),
        (Goes::Version { .. }, false) => format!(
            "Once enough validators have voted, the network moves to the newest version. {OLDER_STOP}"
        ),
    }
}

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
    let label = match update.leading() {
        Some(_) => "Agree",
        None => "Update",
    };
    let is_voted = !software.passes_alone() || update.leading().is_some();
    let votes = is_voted.then(|| computers::votes(on, software, update));
    group()
        .child(quiet(does(software, update), on))
        .children(source::another(on, software, update, cx))
        .children(votes)
        .children(bringing(on))
        .children(computers::cast(
            on,
            software,
            update,
            (label, Kind::Primary),
            cx,
        ))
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
        others.push(vote::titled(on, other, cx));
    }
    let another = (!others.is_empty()).then(|| {
        let head = heading("Also waiting for votes", on);
        group().child(head).children(others)
    });
    let sections = [Some(top), another, Some(vote::who_decides(on))];
    sections.into_iter().flatten().collect()
}
