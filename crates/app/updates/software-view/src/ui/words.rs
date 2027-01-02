//! The words a state reads as: on an app's row, over the list, and when a change comes.
use view::design::Tone;

use super::{On, core};
use crate::channel::{self, Update};
use crate::pack::Stands;
use crate::shelf::Shelf;
use crate::{Place, old_page};

pub fn joined(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [rest @ .., last] => say!(rest_and_last, rest = rest.join(", "), last),
    }
}

pub fn when(on: On, block: u64) -> String {
    let pack = &on.shelf.pack;
    let is_told = pack.is_ahead(block) && pack.unread.is_none();
    match is_told {
        true => say!(around_block, block = pack.clock.at(block)),
        false => say!(once_network_is_ready_for).to_owned(),
    }
}

pub fn title(shelf: Option<&Shelf>, place: &Place) -> String {
    match (place, shelf) {
        (Place::Core, _) => say!(core).to_owned(),
        (Place::Halo, _) => say!(halo).to_owned(),
        (Place::All, _) => say!(everything_new).to_owned(),
        (Place::Own, _) => say!(app_of_your_own).to_owned(),
        (Place::App(app), Some(shelf)) => shelf.pack.called(app).to_owned(),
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
        Stands::Failed(_) => (say!(update_failed), Tone::Danger),
        Stands::Fetching => (say!(fetching), Tone::Quiet),
        Stands::Setting | Stands::Lands(_) => (say!(updating), Tone::Warning),
        Stands::Waits
        | Stands::Refused(_)
        | Stands::NotLanded(_)
        | Stands::ReadyToSet
        | Stands::Review(_) => (say!(new_version), Tone::Warning),
    }
}

fn packed(stands: Stands, app: &str, goes_back: bool) -> &'static str {
    match (stands, app) {
        (Stands::Lands(_), _) if goes_back => say!(undoing),
        (Stands::InAVote, _) => say!(in_vote),
        (Stands::Lands(_), old_page::ID) => say!(removing),
        (Stands::Lands(_), _) => say!(updating),
        (_, old_page::ID) => say!(replaced),
        _ => say!(new_version),
    }
}

/// Whether the state of an app this network made is that somebody has yet to approve what was asked for
/// it, beside a new version of one that runs.
fn is_asked_for(shelf: &Shelf, app: &str) -> bool {
    let pack = &shelf.pack;
    let comes = !shelf.runs(app) && pack.vote_for(app).is_some();
    let is_asked = comes || pack.vote_to_remove(app).is_some();
    is_asked && pack.is_own(app)
}

pub fn state(on: On, app: &str) -> (&'static str, Tone) {
    let (view, shelf) = (on.view, on.shelf);
    let goes_back = shelf.pack.goes_back(app);
    // a file the reader chose is news to nobody: only its pane tells of it
    let is_only_chosen = shelf.pack.is_own(app) && shelf.pack.stands(app) == Stands::Differs;
    if view.unfit(app).is_some() && !is_only_chosen {
        return (say!(does_not_fit), Tone::Danger);
    }
    if shelf.changes_otherwise(app) {
        let leaves = shelf.pack.coming(app).is_some_and(|coming| coming.leaves);
        let says = match leaves {
            true => say!(removing),
            false => say!(changing),
        };
        return (says, Tone::Warning);
    }
    if shelf.pack.did_not_change(app).is_some() {
        return match shelf.runs(app) {
            true => (say!(not_updated), Tone::Danger),
            false => (say!(not_added), Tone::Danger),
        };
    }
    if is_asked_for(shelf, app) {
        return (say!(in_vote), Tone::Warning);
    }
    let packed_as = shelf.packed(app).filter(|_| !is_only_chosen);
    if let Some(stands) = packed_as {
        return (packed(stands, app, goes_back), Tone::Warning);
    }
    if let Some(update) = shelf.released(app) {
        return arrival_state(update);
    }
    if shelf.pack.stands(app) == Stands::Unread {
        return (say!(not_checked), Tone::Quiet);
    }
    if !shelf.runs(app) {
        return match shelf.pack.lands_at(app) {
            Some(_) => (say!(adding), Tone::Warning),
            None => (say!(not_added), Tone::Quiet),
        };
    }
    match (shelf.is_allowed(app), shelf.needs_a_node(app)) {
        (false, _) => (say!(not_allowed_yet), Tone::Warning),
        (true, true) => (say!(needs_node), Tone::Warning),
        (true, false) if shelf.is_newest(app) => (say!(up_to_date), Tone::Quiet),
        (true, false) => (say!(running), Tone::Quiet),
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
    let waits = waits.filter(|app| !shelf.is_allowed(app)).count();
    let to_add = apps.len() - running;
    let runs = say!(apps_run, running);
    let runs = match waits {
        0 => runs,
        waits => say!(runs_waits_of_them_not, runs, waits),
    };
    let said = [
        Some(runs),
        (to_add > 0).then(|| say!(to_add_to_add, to_add)),
    ];
    let said: Vec<String> = said.into_iter().flatten().collect();
    said.join(" · ")
}
