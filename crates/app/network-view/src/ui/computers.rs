//! The network's own core in its pane: how many of the network's computers run the newest version,
//! whose turn it is, and the vote it takes on the way (README).
use valset_contract::Motion;
use valset_contract::protocol::Upgrade;
use view::Div;
use view::design::Kind;
use view::prelude::*;

use super::{Elsewhere, On, around, fact, group, opens, quiet, source};
use crate::by_vote::ByVote;
use crate::core::{Core, Stands, Unread};
use crate::software::Software;
use crate::turning::{First, Turning};
use crate::who::Who;
use crate::words::{counted, joined};
use crate::{Busy, NetworkSettings};

const NEWEST: &str = "Every computer of this network runs the newest version.";
const TOO_OLD_TO_SAY: &str = "Whether this is the newest version could not be read: the app, or the node it is connected to, is from before it could tell. Update that first.";
const UNBEGUN: &str = "This network runs the newest version, but its new rules have not begun. Some of what the version brings works only once they do. Until then the network keeps the rules it has and can still go back to the version before.";
const MOVING: &str = "Each computer restarts into the new version by itself. The network may pause for a moment meanwhile.";
const ELSEWHERE: &str = "This network is from before it could tell what its computers run. Update it from a computer whose own node already runs the newest version.";
const BY_EACH: &str = "This network cannot tell yet what its computers run, so each of your validators votes for itself. Run this command on each one that already runs the newest version.";
const AFTER_VALSET: &str = "A newer version is here, but the Validators app this network runs does not know the vote for it yet. Update Validators in Apps, then come back.";
const UNRECORDED: &str = "This network has not recorded which version it runs, so its software cannot be updated from this page.";
const RULES_BEGIN: &str = "Once the new rules begin, the network cannot go back. A computer still on an older version stops following it until it is updated.";
const GOES_ON: &str = "The network goes on as before, on the version it had.";
const NEWER_OR_AGAIN: &str = "A newer version shows up here once there is one. Until then the validators can vote to try this one again.";

fn stands_words(on: On, core: &Core) -> Option<String> {
    let words = match &core.stands {
        Stands::Newest => NEWEST,
        Stands::Unbegun if core.by_each.is_some() => BY_EACH,
        Stands::Unbegun => UNBEGUN,
        Stands::Moving => {
            let begins = core.begins.map(|at| around(on, at));
            return Some(match begins {
                Some(at) => format!("The new rules begin {at}."),
                None => MOVING.to_owned(),
            });
        }
        Stands::Elsewhere => ELSEWHERE,
        Stands::AfterValset => AFTER_VALSET,
        Stands::Unrecorded => UNRECORDED,
        Stands::Unread(Unread::TooOld) => TOO_OLD_TO_SAY,
        Stands::Unread(Unread::Refused(_)) | Stands::Waits => return None,
    };
    Some(words.to_owned())
}

fn stays_away_words(turning: &Turning, who: &Who) -> String {
    let (name, owner) = (&who.name, who.owner());
    if !turning.spares_the_first() {
        return format!(
            "If {name} does not come back, the network waits until {owner} starts it again. It then goes on with the version it had."
        );
    }
    let otherwise = match turning.spares_another() {
        true => "the validators can let another computer go first.".to_owned(),
        false => format!(
            "the validators can vote {name} out on the Nodes page, and another computer goes first."
        ),
    };
    format!(
        "If {name} does not come back, {owner} has to start it again. If that is not possible, {otherwise}"
    )
}

fn first_words(turning: &Turning) -> Option<Vec<String>> {
    Some(match turning.first.as_ref()? {
        First::Waits => vec![
            "One validator tries the new version first. The others follow once it runs.".to_owned(),
        ],
        First::Tries(who) => vec![
            format!(
                "{} tries the new version first. The others follow once it runs.",
                who.in_full()
            ),
            stays_away_words(turning, who),
        ],
        First::WentBack { who, why } => vec![
            GOES_ON.to_owned(),
            format!(
                "{} tried the new version and went back: {}.",
                who.in_full(),
                why.trim_end_matches('.')
            ),
            NEWER_OR_AGAIN.to_owned(),
        ],
    })
}

fn press_label(turning: &Turning) -> &'static str {
    match (&turning.first, turning.begins_rules()) {
        (_, true) => "Begin the new rules",
        (Some(First::Tries(_)), false) => "Let another go first",
        _ => "Try this version again",
    }
}

fn press(
    on: On,
    software: &Software,
    turning: &Turning,
    vote: &ByVote,
    cx: &mut Context<NetworkSettings>,
) -> Div {
    let warns = turning.begins_rules().then(|| quiet(RULES_BEGIN, on));
    let failed_before = matches!(turning.first, Some(First::WentBack { .. }));
    let kind = match failed_before {
        true => Kind::Outline,
        false => Kind::Primary,
    };
    group()
        .children(warns)
        .children(source::another(on, software, vote, cx))
        .child(votes(on, software, vote))
        .children(cast(on, software, vote, (press_label(turning), kind), cx))
}

pub fn votes(on: On, software: &Software, vote: &ByVote) -> Div {
    let voters = vote.leading().map_or(0, |ballot| ballot.voters.len());
    fact("Votes", counted(voters as u64, software.needed), on)
}

pub fn cast(
    on: On,
    software: &Software,
    vote: &ByVote,
    (label, kind): (&'static str, Kind),
    cx: &mut Context<NetworkSettings>,
) -> Option<Div> {
    if software.voices.is_empty() {
        return None;
    }
    let busy = on.view.busy;
    if software.is_in(vote) {
        let motion = vote
            .leading()
            .and_then(|ballot| abi::decode(&ballot.motion).ok());
        let motions: Vec<Motion> = motion.into_iter().collect();
        let back = cx.listener(move |view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
            view.take_back(motions.clone(), cx);
        });
        let id = "network-software-take-back";
        let back = design::button(id, "Take back my vote", on.ladder, on.theme, back)
            .kind(Kind::Outline)
            .enabled(busy.is_none())
            .busy(busy == Some(Busy::TakingBack));
        let is_in = "Your vote is in. The other validators were told, and vote on this page too.";
        let words = quiet(is_in, on);
        return Some(group().child(words).child(div().flex().child(back)));
    }
    let pressed = cx.listener(|view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
        view.vote_on_the_software(cx);
    });
    let is_going = matches!(busy, Some(Busy::Voting | Busy::Bringing { .. }));
    let verb = design::button("network-software-vote", label, on.ladder, on.theme, pressed)
        .kind(kind)
        .enabled(busy.is_none())
        .busy(is_going);
    Some(div().flex().child(verb))
}

fn by_each(
    on: On,
    software: &Software,
    vote: &ByVote,
    cx: &Context<NetworkSettings>,
) -> Option<Div> {
    let (Motion::Upgrade(change) | Motion::UpgradeVouched(change)) = software.motion(vote)? else {
        return None;
    };
    Some(command(on, &change, cx).child(votes(on, software, vote)))
}

pub fn command(on: On, change: &Upgrade, cx: &Context<NetworkSettings>) -> Div {
    let (was, becomes) = (change.previous, change.next);
    let line = format!(
        "ducktape vote protocol upgrade --previous-version {} --previous-from {} --next-version {} --next-from {}",
        was.version, was.from, becomes.version, becomes.from
    );
    let id = format!("network-upgrade-{}-{}", becomes.version, becomes.from);
    let line = super::command(on, id, line, cx);
    group().child(line).child(quiet(RULES_BEGIN, on))
}

fn still_to_restart(turning: &Turning) -> Vec<String> {
    let (one, several) = match turning.behind.is_empty() {
        true => ("computer", "computers"),
        false => ("more computer", "more computers"),
    };
    let others = turning.residents_behind;
    let others = (others > 0).then(|| design::plural(others, one, several));
    turning.behind.iter().cloned().chain(others).collect()
}

fn unread(on: On, core: &Core, cx: &mut Context<NetworkSettings>) -> Option<Div> {
    let Stands::Unread(Unread::Refused(why)) = &core.stands else {
        return None;
    };
    let retry = cx.listener(|view: &mut NetworkSettings, _: &ClickEvent, _, cx| {
        view.read_software_anew(cx);
    });
    let why = format!("Whether this is the newest version could not be read: {why}");
    let refused = design::refused("network-newest", why, on.ladder, on.theme, retry);
    Some(div().child(refused.px_0()))
}

pub fn section(on: On, software: &Software, cx: &mut Context<NetworkSettings>) -> Option<Div> {
    let core = &software.core;
    let turning = core.turning.as_ref();
    let words = match turning.and_then(first_words) {
        Some(words) => words,
        None => stands_words(on, core).into_iter().collect(),
    };
    let count = core.on_it.map(|on_it| {
        let on_it = design::grouped(on_it);
        let of = design::plural(core.computers, "computer", "computers");
        fact("Updated", format!("{on_it} of {of}"), on)
    });
    let named = |title, who: &[String]| (!who.is_empty()).then(|| fact(title, joined(who), on));
    let away = turning.and_then(|turning| named("Restarting now", &turning.away));
    let behind = turning.and_then(|turning| named("Still to restart", &still_to_restart(turning)));
    let turns = turning.and_then(|turning| Some((turning, turning.press.as_ref()?)));
    let vote = turns.map(|(turning, vote)| press(on, software, turning, vote, cx));
    let vote = vote.or_else(|| by_each(on, software, core.by_each.as_ref()?, cx));
    let waits_for_an_app = matches!(core.stands, Stands::AfterValset) & turning.is_none();
    let apps = waits_for_an_app
        .then(|| opens(on, Elsewhere::Apps))
        .flatten();
    let unread = unread(on, core, cx);
    let has_something_to_say = !words.is_empty() || count.is_some() || unread.is_some();
    let words = words.into_iter().map(|words| quiet(words, on));
    has_something_to_say.then(|| {
        group()
            .children(words)
            .children(unread)
            .children(apps)
            .children(count)
            .children(away)
            .children(behind)
            .children(vote)
    })
}
