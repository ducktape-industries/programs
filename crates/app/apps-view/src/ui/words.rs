//! The words a state reads as: on an app's row, over the list, and when a change comes.
use view::design::Tone;
use view::prelude::*;

use super::On;
use crate::channel::{self, Channels};
use crate::old_page;
use crate::pack::Stands;

pub const NOT_ALLOWED: &str = "Not allowed yet";
pub const NOT_YOURS_TO_RELEASE: &str = "Updates are applied by the account the release channel tells, or by whoever holds release's name.";
pub const UNTIL_THEN: &str = "Until then it runs as it does now.";

pub fn joined(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

pub fn many(count: usize, one: &str, more: &str) -> String {
    match count {
        1 => format!("1 {one}"),
        count => format!("{} {more}", design::grouped(count as u64)),
    }
}

pub fn around(on: On, block: u64) -> String {
    format!("around {}", on.shelf.pack.clock.at(block))
}

pub fn counted(votes: u64, needed: u64) -> String {
    let needed = many(needed as usize, "vote", "votes");
    format!("{} of {needed}, more needed", design::grouped(votes))
}

fn arrival_state(stands: &channel::Stands) -> (&'static str, Tone) {
    use channel::Stands;
    match stands {
        Stands::Waits => ("Update", Tone::Warning),
        Stands::Failed(_) => ("Update failed", Tone::Danger),
        Stands::Fetching | Stands::Setting | Stands::Lands(_) => ("Updating", Tone::Warning),
        Stands::Refused(_) => ("Update refused", Tone::Danger),
        Stands::NotLanded(_) => ("Update did not land", Tone::Danger),
        Stands::ReadyToSet => ("Update ready", Tone::Warning),
        Stands::Review(_) => ("In review", Tone::Warning),
    }
}

fn packed(stands: Stands, is_the_old_page: bool) -> &'static str {
    match (stands, is_the_old_page) {
        (Stands::Gathering { .. }, _) => "Vote gathering",
        (Stands::Lands(_), true) => "Removing",
        (Stands::Lands(_), false) => "Updating",
        (_, true) => "Replaced",
        (_, false) => "Update",
    }
}

pub fn state(on: On, app: &str) -> (&'static str, Tone) {
    let (view, shelf) = (on.view, on.shelf);
    if let Some(update) = shelf.released(app) {
        return arrival_state(&update.stands);
    }
    if let Some(stands) = shelf.packed(app) {
        return (packed(stands, app == old_page::ID), Tone::Warning);
    }
    if !shelf.runs(app) {
        return match shelf.pack.lands_at(app) {
            Some(_) => ("Adding", Tone::Warning),
            None => ("Not added", Tone::Quiet),
        };
    }
    match (view.lacks(app).is_some(), view.needs_a_node(app)) {
        (true, _) => (NOT_ALLOWED, Tone::Warning),
        (false, true) => ("Needs a node", Tone::Warning),
        (false, false) => ("Running", Tone::Good),
    }
}

fn released(channels: &Channels) -> Option<String> {
    if !channels.follows {
        return Some("no release channel followed".to_owned());
    }
    let mut from: Vec<&str> = channels
        .updates
        .iter()
        .map(|update| update.channel.as_str())
        .collect();
    from.sort_unstable();
    from.dedup();
    let count = many(channels.updates.len(), "update", "updates");
    (!from.is_empty()).then(|| format!("{count} from {}", joined(&from)))
}

pub fn caption(on: On) -> String {
    let shelf = on.shelf;
    let apps = shelf.apps();
    let running = apps.iter().filter(|app| shelf.runs(app)).count();
    let packed = apps.iter().filter(|app| shelf.packed(app).is_some());
    let packed = packed.count();
    let waits = apps.iter().filter(|app| !shelf.is_update(app));
    let waits = waits.filter(|app| on.view.lacks(app).is_some()).count();
    let grouped = |count: usize| design::grouped(count as u64);
    let said = [
        Some(format!("{} running", grouped(running))),
        Some(format!("{} to add", grouped(apps.len() - running))),
        shelf.channels.as_ref().and_then(released),
        (packed > 0).then(|| many(packed, "update", "updates")),
        (waits > 0).then(|| format!("{} not allowed yet", grouped(waits))),
        (!shelf.pack.voices.is_empty()).then(|| "you hold a validator vote".to_owned()),
    ];
    said.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}
