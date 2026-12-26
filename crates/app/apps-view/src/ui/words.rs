//! The words a state reads as: on an app's row, over the list, and when a change comes.
use view::design::Tone;
use view::prelude::*;

use super::On;
use crate::channel::{self, Update};
use crate::old_page;
use crate::pack::Stands;

pub const OFFERS_NOTHING: &str = "The node this app is connected to offers no apps.";
pub const NOT_ALLOWED: &str = "Not allowed yet";
pub const NOT_YOURS_TO_FETCH: &str =
    "Whoever this network tells of its updates has it brought here, or the validators' vote does.";
const ONCE_READY: &str = "once the network is ready for it";
pub const UNTIL_THEN: &str = "Until then it runs as it does now.";
pub const NONE_MATCH: &str = "No app matches";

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

pub fn when(on: On, block: u64) -> String {
    let pack = &on.shelf.pack;
    let is_told = pack.is_ahead(block) && pack.unread.is_none();
    match is_told {
        true => format!("around {}", pack.clock.at(block)),
        false => ONCE_READY.to_owned(),
    }
}

pub fn counted(votes: u64, needed: u64) -> String {
    let so_far = match votes {
        0 => "No votes yet".to_owned(),
        votes => format!("{} in", many(votes as usize, "vote", "votes")),
    };
    match (votes, needed.saturating_sub(votes)) {
        (_, 0) => so_far,
        (0, needed) => format!("{so_far}, {} needed", design::grouped(needed)),
        (_, more) => format!("{so_far}, {} more needed", design::grouped(more)),
    }
}

fn arrival_state(update: &Update) -> (&'static str, Tone) {
    use channel::Stands;
    match &update.stands {
        Stands::Failed(_) => ("Update failed", Tone::Danger),
        Stands::Fetching => ("Fetching", Tone::Quiet),
        Stands::Setting | Stands::Lands(_) => ("Updating", Tone::Warning),
        Stands::Waits
        | Stands::Refused(_)
        | Stands::NotLanded(_)
        | Stands::ReadyToSet
        | Stands::Review(_) => ("Update", Tone::Warning),
    }
}

fn packed(stands: Stands, app: &str, goes_back: bool) -> &'static str {
    match (stands, app) {
        (Stands::Lands(_), _) if goes_back => "Undoing",
        (Stands::Gathering { .. }, _) => "Vote gathering",
        (Stands::Lands(_), old_page::ID) => "Removing",
        (Stands::Lands(_), _) => "Updating",
        (_, old_page::ID) => "Replaced",
        _ => "Update",
    }
}

pub fn state(on: On, app: &str) -> (&'static str, Tone) {
    let (view, shelf) = (on.view, on.shelf);
    let checked = view.checked.as_ref();
    let stays_behind = checked.is_some_and(|checked| checked.unfit.contains_key(app));
    let goes_back = shelf.pack.goes_back(app);
    if stays_behind {
        let word = match goes_back {
            true => "Not undone",
            false => "Not updated",
        };
        return (word, Tone::Danger);
    }
    if let Some(stands) = shelf.packed(app) {
        return (packed(stands, app, goes_back), Tone::Warning);
    }
    if let Some(update) = shelf.released(app) {
        return arrival_state(update);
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
    match (view.lacks(app).is_some(), view.needs_a_node(app)) {
        (true, _) => (NOT_ALLOWED, Tone::Warning),
        (false, true) => ("Needs a node", Tone::Warning),
        (false, false) => ("Running", Tone::Good),
    }
}

pub fn caption(on: On) -> Option<String> {
    let shelf = on.shelf;
    let apps = shelf.rows();
    let running = apps.iter().filter(|app| shelf.runs(app)).count();
    let updates = shelf.updates();
    let waits = apps.iter().filter(|app| !shelf.is_update(app));
    let waits = waits.filter(|app| on.view.lacks(app).is_some()).count();
    let grouped = |count: usize| design::grouped(count as u64);
    let offers_apps = shelf.offers_apps();
    let said = [
        offers_apps.then(|| format!("{} running", grouped(running))),
        offers_apps.then(|| format!("{} to add", grouped(apps.len() - running))),
        (updates > 0).then(|| many(updates, "update", "updates")),
        (waits > 0).then(|| format!("{} not allowed yet", grouped(waits))),
        (!shelf.pack.voices.is_empty()).then(|| "you hold a validator vote".to_owned()),
    ];
    let said: Vec<String> = said.into_iter().flatten().collect();
    (!said.is_empty()).then(|| said.join(" · "))
}
