//! The words a state reads as: on an app's row, over the list, and when a change comes.
use view::design::Tone;
use view::prelude::*;

use super::{On, core};
use crate::channel::{self, Update};
use crate::pack::Stands;
use crate::shelf::Shelf;
use crate::{Place, old_page};

pub const OFFERS_NOTHING: &str = "The node this app is connected to offers no apps.";
pub const NOT_ALLOWED: &str = "Not allowed yet";
pub const NOT_YOURS_TO_FETCH: &str =
    "Whoever this network tells of its updates has it brought here, or the validators' vote does.";
const ONCE_READY: &str = "once the network is ready for it";
pub const UNTIL_THEN: &str = "Until then it runs as it does now.";
pub const CORE_AND_HALO: &str = "Core and Halo";
pub const NONE_MATCH: &str = "Nothing here matches";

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

pub fn title(shelf: Option<&Shelf>, place: &Place) -> String {
    match (place, shelf) {
        (Place::Core, _) => "Core".to_owned(),
        (Place::Halo, _) => "Halo".to_owned(),
        (Place::All, _) => "Everything new".to_owned(),
        (Place::App(app), Some(shelf)) => shelf.title(app).to_owned(),
        (Place::App(app), None) => app.clone(),
    }
}

pub fn searched(shelf: &Shelf, place: &Place) -> String {
    let title = title(Some(shelf), place);
    match place.app() {
        Some(app) => format!("{title} {app} {}", shelf.summary(app)),
        None => format!("{title} {}", core::about(place)),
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
        | Stands::Review(_) => ("New version", Tone::Warning),
    }
}

fn packed(stands: Stands, app: &str, goes_back: bool) -> &'static str {
    match (stands, app) {
        (Stands::Lands(_), _) if goes_back => "Undoing",
        (Stands::InAVote, _) => "In a vote",
        (Stands::Lands(_), old_page::ID) => "Removing",
        (Stands::Lands(_), _) => "Updating",
        (_, old_page::ID) => "Replaced",
        _ => "New version",
    }
}

pub fn state(on: On, app: &str) -> (&'static str, Tone) {
    let (view, shelf) = (on.view, on.shelf);
    let checked = view.checked.as_ref();
    let stays_behind = checked.is_some_and(|checked| checked.unfit.contains_key(app));
    let goes_back = shelf.pack.goes_back(app);
    if stays_behind {
        return ("Does not fit", Tone::Danger);
    }
    if shelf.changes_otherwise(app) {
        return ("Changing", Tone::Warning);
    }
    if shelf.pack.did_not_change(app).is_some() {
        return match shelf.runs(app) {
            true => ("Not updated", Tone::Danger),
            false => ("Not added", Tone::Danger),
        };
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
        (false, false) if shelf.is_newest(app) => ("Up to date", Tone::Quiet),
        (false, false) => ("Running", Tone::Quiet),
    }
}

/// How many things here have a newer version, the core among them.
pub fn news(on: On) -> usize {
    let core = on.view.core.ready();
    let core = core.filter(|core| core.has_news()).into_iter().count();
    core + on.shelf.updates()
}

pub fn caption(on: On) -> String {
    let shelf = on.shelf;
    let apps = shelf.rows();
    let running = apps.iter().filter(|app| shelf.runs(app)).count();
    let waits = apps.iter().filter(|app| !shelf.is_update(app));
    let waits = waits.filter(|app| on.view.lacks(app).is_some()).count();
    let to_add = apps.len() - running;
    let said = [
        Some(many(running, "app runs", "apps run")),
        (to_add > 0).then(|| format!("{} to add", design::grouped(to_add as u64))),
        (waits > 0).then(|| format!("{} not allowed yet", design::grouped(waits as u64))),
    ];
    let said: Vec<String> = said.into_iter().flatten().collect();
    said.join(" · ")
}
