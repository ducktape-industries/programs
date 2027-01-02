//! Adding an app with each need it names that neither runs nor is scheduled yet: their code put from
//! the node's archive, then each name scheduled by the reader who holds it, or all of it put to one
//! vote (README).
use std::collections::BTreeMap;

use programs_role::{Change, NOTICE, Step, act};
use schedule_view::{Offered, Reader, Way, Whose};
use updating::Update;
use view::host::needs_press;
use view::prelude::*;
use vote_view::Undone;

use crate::asking::Prepared;
use crate::linked::{EveryLink, every_link_words};
use crate::nodes;
use crate::pack::{self, Codes, Pack};
use crate::picked::Shown;
use crate::puts::Puts;
use crate::shelf::read_again;
use crate::ui::joined;
use crate::{CHANGED, Went};

/// What adding `id` adds: the app, and what it needs of the same offer. An app this network made comes
/// alone, for one press never brings both kinds (README).
pub fn with_needs<'a>(pack: &'a Pack, id: &str) -> Vec<&'a Offered> {
    let Some(app) = pack.offer(id) else {
        return Vec::new();
    };
    let is_missing = |offered: &&Offered| {
        let runs = pack.runs.contains_key(&offered.id);
        if offered.id == app.id {
            return !runs;
        }
        let is_apart = pack.is_own(&app.id) || pack.is_own(&offered.id);
        let is_needed = app.needs.contains(&offered.id) && !is_apart;
        is_needed && schedule_view::lacks(offered, runs, &pack.roles)
    };
    pack.offered.iter().filter(is_missing).collect()
}

pub fn to_add<'a>(pack: &'a Pack, id: &str) -> Vec<&'a Offered> {
    let apps = with_needs(pack, id).into_iter();
    apps.filter(|each| each.id == id || pack.lands_at(&each.id).is_none())
        .collect()
}

pub fn needs_by_another_name<'a>(pack: &'a Pack, id: &str) -> BTreeMap<&'a str, &'a Offered> {
    let needs = to_add(pack, id).into_iter().flat_map(|each| &each.needs);
    let otherwise = |need: &'a String| Some((need.as_str(), pack.runs_otherwise_named(need)?));
    needs.filter_map(otherwise).collect()
}

pub fn listed_with<'a>(pack: &'a Pack, id: &str) -> Vec<(&'a Offered, u64)> {
    let goes_back = pack.goes_back_with(id);
    let needs = with_needs(pack, id);
    let offered = pack.offered.iter();
    let listed = offered.filter(|each| {
        let is_needed = needs.iter().any(|need| need.id == each.id);
        is_needed || goes_back.contains(each.id.as_str())
    });
    listed
        .filter_map(|each| Some((each, pack.lands_at(&each.id)?)))
        .collect()
}

/// Whether the names are the reader’s to give.
pub fn is_the_readers(adds: &[(String, Whose)]) -> bool {
    let mut adds = adds.iter();
    adds.all(|(_, whose)| *whose == Whose::By(Way::Held))
}

pub fn adds_directly(adds: &[(String, Whose)], needs_vote: bool) -> bool {
    is_the_readers(adds) && !needs_vote
}

fn change(pack: &Pack, app: &Offered, whose: Whose) -> Result<Change, String> {
    let title = pack.title(&app.id);
    if whose == Whose::AtFounding {
        return Err(say!(title_is_added_only_when, title));
    }
    let change = schedule_view::adds(app, &pack.roles);
    change.ok_or_else(|| say!(nodes_catalog_names_no_code, title))
}

async fn schedules(host: &Host, steps: impl IntoIterator<Item = Step>) -> Went {
    for step in steps {
        let op = act::Schedule {
            blocks: NOTICE,
            changes: vec![step],
        };
        let sent = host.send(op).await;
        if let Some(undone) = Undone::of(&sent) {
            return vec![undone].into();
        }
    }
    Went::Through
}

/// Puts the codes of what the pane showed (`shown`), then adds it or prepares its vote. Code that only
/// this press brought may take a role from every linked network, which the pane could not say yet: it
/// says so then, and the next press adds the app.
pub(crate) async fn add(
    host: Host,
    reader: Reader,
    mut pack: Pack,
    shown: Shown,
    puts: Puts,
) -> Result<Prepared, Error> {
    let host = host.past(needs_press);
    let shown_directly = shown.adds_directly();
    let adds = shown.adds;
    if adds.is_empty() {
        return Ok(Prepared::refused(CHANGED.said()));
    }
    let file = pack
        .chosen
        .as_ref()
        .filter(|file| adds.iter().any(|(id, _)| id == &file.app));
    let is_file = file.is_some();
    if let Some(file) = file.cloned() {
        pack = read_again(&host, &reader, pack).await?;
        if let Some(refusal) = pack.unread.clone() {
            return Err(refusal);
        }
        let current = pack.offer(&file.app).filter(|app| app.code == file.code);
        let Some(app) = current.filter(|_| pack.is_own(&file.app)) else {
            return Ok(Prepared::refused(CHANGED.said()));
        };
        let is_taken = pack.runs.contains_key(&file.app) || pack.change_is_pending(&file.app);
        if is_taken {
            return Ok(Prepared::refused(CHANGED.said()));
        }
        let stated = Codes::of(&host).stated(&app.code).await;
        let keeps = pack.missing_for_first(&app.id, &stated);
        if !keeps.is_empty() {
            return Ok(Prepared::Ends(Went::Refused(keeps)));
        }
        let whose = pack.whose(&host, &reader, app).await?;
        if adds.as_slice() != [(app.id.clone(), whose)] {
            return Ok(Prepared::refused(CHANGED.said()));
        }
    }
    let apps: Vec<(&Offered, Whose)> = adds
        .iter()
        .filter_map(|(id, whose)| Some((pack.offer(id)?, *whose)))
        .collect();
    let changes = apps.iter().map(|(app, whose)| change(&pack, app, *whose));
    let changes: Result<Vec<Change>, String> = changes.collect();
    let changes = match changes {
        Ok(changes) => changes,
        Err(problem) => return Ok(Prepared::refused(&problem)),
    };
    let ids: Vec<String> = apps.iter().map(|(app, _)| app.id.clone()).collect();
    let mut checked = pack::check_adding(&host, &pack, &ids, puts).await?;
    if !checked.keeps.is_empty() {
        return Ok(Prepared::Ends(Went::Refused(checked.keeps)));
    }
    let added = apps.iter().map(|(app, _)| *app);
    let every_link = EveryLink::read(&mut Codes::of(&host), &pack, added).await?;
    if !shown.every_link.says_all_of(&every_link) {
        return Ok(Prepared::Ends(Went::NeedsPress(None)));
    }
    let programs = apps.iter().filter(|(app, _)| !app.view);
    let codes = programs.map(|(app, _)| (app.id.clone(), app.code.clone()));
    let unvoted = nodes::unvoted(&host, codes.collect()).await?;
    let powers = unvoted.into_iter();
    let powers = powers.filter_map(|(app, row)| Some((app, row.vote()?.clone())));
    let powers: BTreeMap<_, _> = powers.collect();
    let asks_nobody = adds_directly(&adds, !powers.is_empty());
    let changed_way = is_file && asks_nobody != shown_directly;
    if changed_way {
        return Ok(Prepared::refused(CHANGED.said()));
    }
    let is_added = |id: &&String| adds.iter().any(|(added, _)| added == *id);
    let steps = apps.iter().zip(changes).map(|((app, _), change)| {
        let after = match (is_file, asks_nobody) {
            (true, _) => checked.after.remove(&app.id).unwrap_or_default(),
            (false, true) => Vec::new(),
            (false, false) => app.needs.iter().filter(is_added).cloned().collect(),
        };
        let expected = if asks_nobody {
            None
        } else {
            pack.expected(&app.id)
        };
        let step = Step {
            change,
            expected,
            after,
        };
        (app.id.clone(), step)
    });
    if asks_nobody {
        let steps: Vec<_> = steps.map(|(_, step)| step).collect();
        return Ok(Prepared::Ends(schedules(&host, steps).await));
    }
    let update = Update {
        programs: steps.collect(),
        powers,
        ..Update::default()
    };
    let titles: Vec<&str> = apps.iter().map(|(app, _)| pack.title(&app.id)).collect();
    let says = say!(this_adds_titles_to_network, titles = joined(&titles));
    let reached = apps.iter();
    let reached = reached.filter_map(|(app, _)| every_link_words(&pack, &every_link, &app.id));
    let says: Vec<String> = [says].into_iter().chain(reached).collect();
    Ok(Prepared::of(&update, &says.join("\n")))
}
