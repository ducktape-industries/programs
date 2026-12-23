//! The words a state reads as: on an app's row, over the list, and when a change comes.
use view::design::Tone;
use view::prelude::*;

use super::On;
use crate::channel::{self, Channels};
use crate::pack::Stands;
use crate::{core_row, old_page};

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

fn packed(stands: Stands, app: &str) -> &'static str {
    match (stands, app) {
        (Stands::Gathering { .. }, core_row::ID) => "Waiting for votes",
        (Stands::Gathering { .. }, _) => "Vote gathering",
        (Stands::Lands(_), old_page::ID) => "Removing",
        (Stands::Lands(_) | Stands::Moving, _) => "Updating",
        (Stands::Elsewhere, _) => "Not from here",
        (_, old_page::ID) => "Replaced",
        _ => "Update",
    }
}

pub fn state(on: On, app: &str) -> (&'static str, Tone) {
    let (view, shelf) = (on.view, on.shelf);
    let checked = view.checked.as_ref();
    let stays_behind = checked.is_some_and(|checked| checked.unfit.contains_key(app));
    if stays_behind {
        return ("Not updated", Tone::Danger);
    }
    if let Some(stands) = shelf.packed(app) {
        return (packed(stands, app), Tone::Warning);
    }
    if let Some(update) = shelf.released(app) {
        return arrival_state(&update.stands);
    }
    if shelf.pack.stands(app) == Stands::Unread {
        return ("Not checked", Tone::Quiet);
    }
    if !shelf.runs(app) {
        return match shelf.pack.lands_at(app) {
            Some(_) => ("Adding", Tone::Warning),
            None => ("Not added", Tone::Quiet),
        };
    }
    if shelf.pack.has_rules_to_begin(app) {
        return ("New rules waiting", Tone::Quiet);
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
    let packed = packed.filter(|app| shelf.released(app).is_none()).count();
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
