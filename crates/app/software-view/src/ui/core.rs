//! The panes of the network's own core: the node that keeps the network, and the halo that runs the
//! agents and the apps' own work. They are one version and one vote (README).
use view::Div;
use view::Stateful;
use view::design::{Kind, Tone};
use view::prelude::*;

use super::detail::{self, Named};
use super::unread::Part;
use super::words::{CORE_AND_HALO, NOT_YOURS_TO_FETCH, many};
use super::{On, TAKEN_FIRST, danger, group, unread, verb, vote, went};
use crate::core::Core;
use crate::core::goes::ByVote;
use crate::core::releases::{Arrival, Files};
use crate::core::standing::Computer;
use crate::{Bringing, Busy, Place, Software};

mod computers;
mod source;
mod turns;

const NODE: &str =
    "Every computer of this network runs it, so it changes only when the validators agree.";
const HALO: &str = "It runs the agents and the apps' own work on a computer. A computer that keeps the network runs it inside its node, so Core and Halo are one version and change by one vote.";
const KEEPS_THE_NETWORK: &str = "keeps the network";
const RUNS_THE_APPS: &str = "runs the agents and the apps' work";
const COMES_HERE: &str = "Its files are being brought here.";
const COMES_FIRST: &str = "Its files have to come here before anyone can vote for it.";

pub fn about(place: &Place) -> &'static str {
    match place {
        Place::Halo => RUNS_THE_APPS,
        _ => KEEPS_THE_NETWORK,
    }
}

fn computers<'a>(core: &'a Core, place: &Place) -> &'a [Computer] {
    match place {
        Place::Halo => &core.standing.halos,
        _ => &core.standing.nodes,
    }
}

pub fn state(on: On, place: &Place) -> Option<(String, Tone)> {
    let core = on.view.core.ready();
    let is_new = core.is_some_and(Core::has_news);
    if is_new & (*place == Place::Halo) {
        return Some(("Comes with Core".to_owned(), Tone::Warning));
    }
    match (core, on.view.core.unread()) {
        (Some(core), _) => Some(core.state(computers(core, place))),
        (None, Some(_)) => Some(("Not read".to_owned(), Tone::Quiet)),
        (None, None) => None,
    }
}

/// What a row says of it: the version that runs, and what it is for.
pub fn caption(on: On, place: &Place) -> String {
    let core = on.view.core.ready();
    match core.and_then(Core::runs) {
        Some(commit) => format!("{commit} · {}", about(place)),
        None => about(place).to_owned(),
    }
}

fn facts(on: On, core: &Core) -> Vec<Div> {
    let fact = |label: &'static str, words: String| design::fact(label, words, on.ladder, on.theme);
    let runs = core
        .runs()
        .map(|commit| fact("Runs now", commit.to_owned()));
    let arrival = core.arrival.as_ref();
    let offered = core.standing.update.as_ref();
    let new = match (arrival, offered) {
        (Some(arrival), _) => {
            let release = design::grouped(arrival.release);
            Some(format!("{} · release {release}", arrival.from))
        }
        (None, Some(_)) => {
            let untold = || "The one this app's node offers".to_owned();
            Some(core.offers.clone().unwrap_or_else(untold))
        }
        (None, None) => None,
    };
    let new = new.map(|new| fact("New version", new));
    let brings = core.what_it_brings();
    let brings = (!brings.is_empty()).then(|| fact("What it brings", brings));
    [runs, new, brings].into_iter().flatten().collect()
}

fn fetch(on: On, arrival: &Arrival, cx: &mut Context<Software>) -> Option<Div> {
    let quiet = |words: &'static str| design::quiet(words, on.theme);
    let words = match &arrival.files {
        Files::Here => return None,
        Files::OnTheWay => quiet(COMES_HERE),
        Files::Failed(why) => danger(format!("Bringing it here failed: {why}"), on),
        Files::There => quiet(COMES_FIRST),
    };
    let words = group().child(words);
    if !arrival.waits_to_be_fetched() {
        return Some(words);
    }
    if !arrival.yours {
        return Some(words.child(quiet(NOT_YOURS_TO_FETCH)));
    }
    let label = match arrival.files {
        Files::Failed(_) => "Try again",
        _ => "Bring it here",
    };
    let n = arrival.n;
    let pressed = cx.listener(move |view: &mut Software, _: &ClickEvent, _, cx| view.fetch(n, cx));
    let id = ("apps-core-fetch", label.to_owned());
    let verb = verb(on, id, Kind::Primary, Busy::Fetching, pressed);
    Some(words.child(verb).children(went(on, &[Busy::Fetching])))
}

pub fn bringing(on: On) -> Option<Div> {
    let Bringing { done, of } = on.view.bringing?;
    let (done, of) = (design::grouped(done as u64), many(of, "file", "files"));
    let words = format!("Bringing the new version onto the network: {done} of {of}.");
    let words = design::quiet(words, on.theme).id("apps-bringing");
    let words = div().child(design::announced(words));
    let needs = design::quiet(TAKEN_FIRST, on.theme);
    Some(group().child(words).child(needs))
}

/// How the vote for it stands, or the press that starts one.
fn votes(
    on: On,
    core: &Core,
    by_vote: &ByVote,
    (label, kind): (&'static str, Kind),
    cx: &mut Context<Software>,
) -> Div {
    let another = source::another(on, core, by_vote, cx);
    let others = by_vote.others.iter();
    let others = others.map(|vote| vote::other(on, &[CORE_AND_HALO], vote, core.needed));
    let group = group().children(another).children(others);
    if let Some(vote) = by_vote.leading() {
        return group.child(vote::open(on, "In a vote", vote, core.needed));
    }
    let start = vote::start(
        on,
        ("apps-core-ask", label),
        kind,
        Busy::AskingForTheCore,
        Software::ask_for_the_core,
        cx,
    );
    group
        .child(start)
        .children(bringing(on))
        .children(went(on, &[Busy::AskingForTheCore]))
}

fn goes(on: On, core: &Core, cx: &mut Context<Software>) -> Option<Div> {
    if let Some(arrival) = core.arrival.as_ref().filter(|arrival| !arrival.is_here()) {
        return fetch(on, arrival, cx);
    }
    if let Some(update) = &core.standing.update {
        return Some(votes(on, core, update, ("Start a vote", Kind::Primary), cx));
    }
    let turning = core.standing.turning.as_ref();
    let press = turning.and_then(|turning| Some((turning, turning.press.as_ref()?)));
    if let Some((turning, press)) = press {
        let warns = turning.begins_rules();
        let warns = warns.then(|| design::quiet(turns::RULES_BEGIN, on.theme));
        let press = votes(on, core, press, turns::press_label(turning), cx);
        return Some(group().children(warns).child(press));
    }
    turns::by_each(on, core, cx)
}

fn pane(on: On, place: Place, by: Named, cx: &mut Context<Software>) -> Stateful<Div> {
    let title = super::title(Some(on.shelf), &place);
    let what = match place {
        Place::Halo => HALO,
        _ => NODE,
    };
    let head = detail::head(on, by, title, state(on, &place), None);
    let top = design::section(on.theme).child(head);
    let top = top.child(design::quiet(what, on.theme));
    let page = detail::scrolls("apps-core");
    let core = match (on.view.core.ready(), on.view.core.unread()) {
        (Some(core), _) => core,
        (None, Some(refusal)) => {
            let part = Part {
                name: "apps-core",
                words: design::sentence(refusal),
                is_read_again: on.view.core.is_tried(),
                reads_again: Software::reread_core,
            };
            return page.child(top).child(unread::again(on, part, cx));
        }
        (None, None) => return page.child(top.child(unread::reading("apps-core", on))),
    };
    let says = turns::words(on, core).into_iter();
    let says = says.map(|words| design::quiet(words, on.theme));
    let unread = turns::unread(on, core, cx);
    let top = top
        .children(facts(on, core))
        .children(says)
        .children(unread);
    let goes = goes(on, core, cx);
    let goes = goes.map(|goes| design::section(on.theme).child(goes));
    let computers = computers::listed(on, core, &place);
    page.child(top).children(goes).children(computers)
}

pub fn node(on: On, by: Named, cx: &mut Context<Software>) -> Stateful<Div> {
    pane(on, Place::Core, by, cx)
}

pub fn halo(on: On, by: Named, cx: &mut Context<Software>) -> Stateful<Div> {
    pane(on, Place::Halo, by, cx)
}
