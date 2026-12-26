//! What a pane of the core says of where the network is with it: up to date, on its way and who goes
//! first, or waiting for the rules it brings (README).
use valset_contract::protocol::Upgrade;
use view::Div;
use view::design::Kind;
use view::prelude::*;
use vote_view::ui::agreed;
use vote_view::who::Who;

use super::super::unread::Part;
use super::super::words::when;
use super::super::{On, group, unread as unread_part};
use crate::core::Core;
use crate::core::goes::ByVote;
use crate::core::standing::{Stands, Unread};
use crate::core::turning::{First, Turning};
use crate::{Software, has_nothing_yet};

const NEWEST: &str = "Every validator runs the newest version.";
const TOO_OLD_TO_SAY: &str = "Whether this is the newest version could not be read: the app, or the node it is connected to, is from before it could tell. Update that first.";
const UNBEGUN: &str = "This network runs the newest version, but its new rules have not begun. Some of what the version brings works only once they do. Until then the network keeps the rules it has and can still go back to the version before.";
const MOVING: &str = "Each computer restarts into the new version by itself. The network may pause for a moment meanwhile.";
const ELSEWHERE: &str = "This network is from before it could tell what its computers run. Update it from a computer whose own node already runs the newest version.";
const BY_EACH: &str = "This network cannot tell yet what its computers run, so each of your validators votes for itself. Run this command on each one that already runs the newest version.";
const UNRECORDED: &str = "This network has not recorded which version it runs, so its core cannot be updated from this page.";
pub const RULES_BEGIN: &str = "Once the new rules begin, the network cannot go back. A computer still on an older version stops following it until it is updated.";
const GOES_ON: &str = "The network goes on as before, on the version it had.";
const NEWER_OR_AGAIN: &str = "A newer version shows up here once there is one. Until then the validators can approve trying this one again.";

fn stands_words(on: On, core: &Core) -> Option<String> {
    let standing = &core.standing;
    let words = match &standing.stands {
        Stands::Newest => NEWEST,
        Stands::Unbegun if standing.by_each.is_some() => BY_EACH,
        Stands::Unbegun => UNBEGUN,
        Stands::Moving => {
            return Some(match standing.begins {
                Some(at) => format!("The new rules begin {}.", when(on, at)),
                None => MOVING.to_owned(),
            });
        }
        Stands::Elsewhere => ELSEWHERE,
        Stands::AfterTheValidators => {
            let validators = on.shelf.title(valset_contract::PROGRAM);
            return Some(format!(
                "The {validators} app that runs here is from before it could say how this network's core stands. Update that first."
            ));
        }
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

pub fn words(on: On, core: &Core) -> Vec<String> {
    let turning = core.standing.turning.as_ref();
    match turning.and_then(first_words) {
        Some(words) => words,
        None => stands_words(on, core).into_iter().collect(),
    }
}

pub fn press_label(turning: &Turning) -> (&'static str, Kind) {
    match (&turning.first, turning.begins_rules()) {
        (_, true) => ("Start a vote to begin the new rules", Kind::Primary),
        (Some(First::Tries(_)), false) => ("Start a vote to let another go first", Kind::Primary),
        _ => ("Start a vote to try it again", Kind::Outline),
    }
}

/// A network whose computers do not tell what they run: each validator votes from its own.
pub fn by_each(on: On, core: &Core, vote: &ByVote, cx: &Context<Software>) -> Option<Div> {
    let change = core.by_command(vote)?;
    let voters = vote.leading().map_or(0, |vote| vote.voters.len());
    let votes = agreed(voters, core.needed);
    Some(command(on, &change, cx).child(design::fact("Votes", votes, on.ladder, on.theme)))
}

fn command(on: On, change: &Upgrade, cx: &Context<Software>) -> Div {
    let line = copied(on, "apps-core-upgrade", vote_view::command(change), cx);
    group()
        .child(line)
        .child(design::quiet(RULES_BEGIN, on.theme))
}

pub fn copied(on: On, id: &'static str, line: String, cx: &Context<Software>) -> Div {
    let line = design::value_to_copy(id, "this command", line, on.ladder, on.theme)
        .mono()
        .copies(
            &on.view.answers,
            |view: &mut Software| &mut view.answers,
            cx,
        );
    div().child(line)
}

pub fn unread(on: On, core: &Core, cx: &mut Context<Software>) -> Option<Div> {
    let Stands::Unread(Unread::Refused(why)) = &core.standing.stands else {
        return None;
    };
    let part = Part {
        name: "apps-newest",
        words: format!("Whether this is the newest version could not be read: {why}"),
        is_read_again: has_nothing_yet(&on.view.core),
        reads_again: Software::read_core_anew,
    };
    Some(div().child(unread_part::again(on, part, cx)))
}
