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
use crate::Software;
use crate::core::Core;
use crate::core::goes::Command;
use crate::core::standing::{Stands, Unread};
use crate::core::turning::{First, Turning};

fn stands_words(on: On, core: &Core) -> Option<String> {
    let standing = &core.standing;
    let words = match &standing.stands {
        Stands::Newest => say!(every_validator_runs_newest_version),
        Stands::Unbegun if standing.by_each.is_some() => say!(this_network_cannot_tell_yet),
        Stands::Unbegun => say!(this_network_runs_newest_version),
        Stands::Moving => {
            return Some(match standing.begins {
                Some(at) => say!(new_rules_begin_at, at = when(on, at)),
                None => say!(each_computer_restarts_into_new).to_owned(),
            });
        }
        Stands::Elsewhere => say!(this_network_is_from_before),
        Stands::AfterTheValidators => {
            let validators = on.shelf.title(valset_contract::PROGRAM);
            return Some(say!(validators_app_that_runs_here, validators));
        }
        Stands::Unrecorded => say!(this_network_has_not_recorded),
        Stands::Unread(Unread::TooOld) => say!(whether_this_is_newest_version),
        Stands::Unread(Unread::Untold) => say!(this_node_does_not_say_whether_newest),
        Stands::Unread(Unread::Refused(_)) | Stands::Waits => return None,
    };
    Some(words.to_owned())
}

fn stays_away_words(turning: &Turning, who: &Who) -> String {
    let (name, owner) = (&who.name, who.owner());
    if !turning.spares_the_first() {
        return say!(if_name_does_not_come, name, owner);
    }
    let otherwise = match turning.spares_another() {
        true => say!(validators_can_let_another_computer).to_owned(),
        false => say!(validators_can_vote_name_out, name),
    };
    say!(if_name_does_not_come_back, name, owner, otherwise)
}

fn first_words(turning: &Turning) -> Option<Vec<String>> {
    Some(match turning.first.as_ref()? {
        First::Waits => vec![say!(one_validator_tries_new_version).to_owned()],
        First::Tries(who) => vec![
            say!(who_tries_new_version_first, who = who.in_full()),
            stays_away_words(turning, who),
        ],
        First::WentBack { who, why } => vec![
            say!(network_goes_on_as_before).to_owned(),
            say!(
                who_tried_new_version_and,
                who = who.in_full(),
                why = why.trim_end_matches('.')
            ),
            say!(newer_version_shows_up_here).to_owned(),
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
        (_, true) => (say!(start_vote_to_begin_new), Kind::Primary),
        (Some(First::Tries(_)), false) => (say!(start_vote_to_let_another), Kind::Primary),
        _ => (say!(start_vote_to_try_it), Kind::Outline),
    }
}

/// A network whose computers do not tell what they run: each validator votes from its own.
pub fn by_each(on: On, core: &Core, cx: &Context<Software>) -> Option<Div> {
    let Command { change, voters } = core.by_command(on.view.height)?;
    let votes = agreed(voters, core.needed);
    Some(command(on, &change, cx).child(design::fact(say!(votes), votes, on.ladder, on.theme)))
}

fn command(on: On, change: &Upgrade, cx: &Context<Software>) -> Div {
    let line = copied(on, "apps-core-upgrade", vote_view::command(change), cx);
    group()
        .child(line)
        .child(design::quiet(say!(once_new_rules_begin_network), on.theme))
}

pub fn copied(on: On, id: &'static str, line: String, cx: &Context<Software>) -> Div {
    let line = design::value_to_copy(id, say!(this_command), line, on.ladder, on.theme)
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
        words: say!(whether_this_is_newest_version_could, why),
        is_read_again: on.view.core.is_tried(),
        reads_again: Software::read_core_anew,
    };
    Some(div().child(unread_part::again(on, part, cx)))
}
