//! An open vote: what it changes, who agreed, what happens once enough do, and the reader's own part
//! in it, agreeing or taking their vote back.
use valset_contract::Motion;
use view::Div;
use view::design::Kind;
use view::prelude::*;

use super::{Elsewhere, On, computers, fact, group, heading, opens, quiet};
use crate::values::{self, Change};
use crate::votes::{self, Vote};
use crate::words::{self, joined};
use crate::{Busy, NetworkSettings};

const OVER: &str = "It passed, or it was taken back. The list shows how the network stands now.";
const TOO_OLD: &str = "This page is from before this vote, so it cannot say what it does. Update Validators in Apps before you vote on it.";
const FOR_ITS_OWN_NODE: &str = "This network cannot tell yet what its computers run, so each validator votes for itself. Run this command on each of your validators that already runs the version this begins.";
const TOLD: &str = "The other validators were told, and agree on this page.";

/// When a change the validators agree on begins.
#[derive(Clone, Copy)]
pub enum Begins {
    AtOnce,
    WithAnEpoch,
}

impl Begins {
    pub fn of(setting: crate::setting::Setting) -> Self {
        match values::begins_with_an_epoch(setting) {
            true => Self::WithAnEpoch,
            false => Self::AtOnce,
        }
    }

    fn words(self, on: On) -> String {
        let epoch = match self {
            Self::AtOnce => None,
            Self::WithAnEpoch => on.network.next_epoch(),
        };
        epoch.map_or_else(
            || ", for everyone at once".to_owned(),
            |at| {
                format!(
                    ", for everyone at once, {} at the earliest",
                    super::around(on, at)
                )
            },
        )
    }
}

fn of_the_validators(on: On) -> String {
    let needed = design::grouped(on.network.needed);
    let validators = design::plural(
        on.network.validators.len() as u64,
        "validator",
        "validators",
    );
    format!("{needed} of the {validators}")
}

pub fn proposed(on: On, begins: Begins) -> String {
    let when = begins.words(on);
    let network = on.network;
    let is_enough = network.voices.len() as u64 >= network.needed;
    match (network.validators.len(), is_enough) {
        (1, true) => {
            format!("You are the only validator here, so your press is enough. It changes{when}.")
        }
        (_, true) => format!("Your own votes are enough. It changes{when}."),
        (_, false) => format!("It changes once {} agree{when}.", of_the_validators(on)),
    }
}

pub fn verb(on: On) -> &'static str {
    match on.network.voices.len() as u64 >= on.network.needed {
        true => "Change",
        false => "Propose",
    }
}

fn who_agreed(on: On, voters: &[Vec<u8>]) -> Vec<String> {
    let is_mine = |voter: &&Vec<u8>| on.network.voices.contains(voter);
    let you = voters.iter().any(|voter| is_mine(&voter));
    let mut names: Vec<(String, usize)> = Vec::new();
    for voter in voters.iter().filter(|voter| !is_mine(voter)) {
        let who = on.network.who(voter);
        let name = who.map_or_else(
            || design::short_hex(&abi::hex(voter)),
            |who| who.person().to_owned(),
        );
        match names.iter_mut().find(|(known, _)| *known == name) {
            Some((_, votes)) => *votes += 1,
            None => names.push((name, 1)),
        }
    }
    let you = you.then(|| "You".to_owned());
    let others = names.into_iter().map(|(name, votes)| match votes {
        1 => name,
        votes => format!("{name} ({votes} votes)"),
    });
    you.into_iter().chain(others).collect()
}

pub fn agreed(on: On, voters: &[Vec<u8>]) -> String {
    let more = on.network.needed.saturating_sub(voters.len() as u64);
    let who = joined(&who_agreed(on, voters));
    format!("{who}. {} more needed", design::grouped(more))
}

fn happens(on: On, vote: &Vote, begins: Begins) -> String {
    let network = on.network;
    let mine = network.voices.iter();
    let left = mine.filter(|voice| !vote.voters.contains(voice)).count();
    let is_the_last = (vote.voters.len() + left) as u64 >= network.needed;
    let when = begins.words(on);
    if !network.votes_here() {
        return format!("It changes once {} agree{when}.", of_the_validators(on));
    }
    if left == 0 {
        return TOLD.to_owned();
    }
    let needed = design::plural(network.needed, "validator agrees", "validators agree");
    match is_the_last {
        true => format!("Yours is the last vote it needs. It changes{when}."),
        false => format!(
            "It changes{when}. If you do not want it, leave it: it stays as it is until {needed}."
        ),
    }
}

pub fn verbs(
    on: On,
    id: &str,
    motions: Vec<Motion>,
    (label, about): (&'static str, &str),
    votes: [bool; 2],
    cx: &mut Context<NetworkSettings>,
) -> Option<Div> {
    let [has_all, has_any] = votes;
    if !on.network.votes_here() {
        return None;
    }
    let busy = on.view.busy;
    let name = |act: &str| ElementId::Name(format!("network-{act}-{id}").into());
    let agree = (!has_all).then(|| {
        let motions = motions.clone();
        let pressed = cx.listener(move |view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
            view.vote(motions.clone(), cx);
        });
        design::button(name("agree"), label, on.ladder, on.theme, pressed)
            .named(format!("{label}: {about}"))
            .kind(Kind::Primary)
            .enabled(busy.is_none())
            .busy(busy == Some(Busy::Voting))
    });
    let take_back = has_any.then(|| {
        let pressed = cx.listener(move |view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
            view.take_back(motions.clone(), cx);
        });
        let label = "Take back my vote";
        design::button(name("take-back"), label, on.ladder, on.theme, pressed)
            .named(format!("{label}: {about}"))
            .kind(Kind::Outline)
            .enabled(busy.is_none())
            .busy(busy == Some(Busy::TakingBack))
    });
    let row = div().flex().flex_wrap().gap(design::space::SM);
    Some(row.children(agree).children(take_back))
}

pub fn block(on: On, vote: &Vote, begins: Begins, cx: &mut Context<NetworkSettings>) -> Div {
    let voices = &on.network.voices;
    let change = vote.motion.as_ref();
    let change = change.and_then(|motion| values::change(on.network, motion));
    let what = match change {
        Some(Change { now, proposed }) => group()
            .child(fact("Now", now, on))
            .child(fact("Proposed", proposed, on)),
        None => group(),
    };
    let what = what.child(fact("Agreed", agreed(on, &vote.voters), on));
    let Some(motion) = vote.motion.clone() else {
        return what
            .child(quiet(TOO_OLD, on))
            .children(opens(on, Elsewhere::Apps));
    };
    let [has_all, has_any] = [vote.has_every_vote_of(voices), vote.has_a_vote_of(voices)];
    let what = what.child(quiet(happens(on, vote, begins), on));
    let vouched = votes::vouches(&motion);
    let still_to_run = vouched.filter(|_| on.network.votes_here() && !has_all);
    let to_run = still_to_run.map(|change| {
        let command = computers::command(on, &change, cx);
        group().child(quiet(FOR_ITS_OWN_NODE, on)).child(command)
    });
    let offers_no_press = has_all || vouched.is_some();
    let votes = [offers_no_press, has_any];
    let about = words::title(on.network, vote);
    let verbs = verbs(on, &vote.id, vec![motion], ("Agree", &about), votes, cx);
    what.children(to_run).children(verbs)
}

pub fn titled(on: On, vote: &Vote, cx: &mut Context<NetworkSettings>) -> Div {
    group()
        .child(heading(words::title(on.network, vote), on))
        .child(block(on, vote, Begins::AtOnce, cx))
}

pub fn who_decides(on: On) -> Div {
    let network = on.network;
    let people = network.validators.iter();
    let mut people: Vec<String> = people
        .map(|validator| validator.who.person().to_owned())
        .collect();
    people.sort();
    people.dedup();
    let named = joined(&people);
    let words = match network.validators.as_slice() {
        [_] => format!("{named} decides this, as the only validator."),
        _ => format!(
            "The validators decide this together: {named}. {} have to agree.",
            of_the_validators(on)
        ),
    };
    let asks = match (network.votes_here(), people.len()) {
        (true, _) => "",
        (false, 1) => " To change it, ask them.",
        (false, _) => " To change it, ask one of them.",
    };
    group()
        .child(heading("Who decides", on))
        .child(quiet(format!("{words}{asks}"), on))
}

pub fn by_itself(on: On, id: &str, cx: &mut Context<NetworkSettings>) -> Vec<Div> {
    let Some(vote) = on.network.vote(id) else {
        return vec![group().child(quiet(OVER, on))];
    };
    vec![block(on, vote, Begins::AtOnce, cx), who_decides(on)]
}
