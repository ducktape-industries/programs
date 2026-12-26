//! Adding an app with each need it names that neither runs nor is scheduled yet: their code put from
//! the node's archive, then each name scheduled by the reader who holds it, or all of it put to one
//! vote (README).
use std::collections::BTreeMap;

use programs_contract::{Change, NOTICE, Step};
use schedule_view::{Way, Whose};
use updating::Update;
use view::host::needs_press;
use view::methods::Submit;
use view::methods::catalog::Offered;
use view::prelude::*;
use vote_view::Undone;

use crate::Went;
use crate::asking::Prepared;
use crate::linked::{EveryLink, every_link_words};
use crate::nodes;
use crate::pack::{self, Codes, Pack};
use crate::picked::Shown;
use crate::puts::Puts;
use crate::ui::joined;

pub fn with_needs<'a>(pack: &'a Pack, id: &str) -> Vec<&'a Offered> {
    let Some(app) = pack.offer(id) else {
        return Vec::new();
    };
    let is_missing = |offered: &&Offered| {
        let runs = pack.runs.contains_key(&offered.id);
        match offered.id == app.id {
            true => !runs,
            false => {
                app.needs.contains(&offered.id) && schedule_view::lacks(offered, runs, &pack.roles)
            }
        }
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

/// Whether the reader adds all of it by themselves, no validator asked.
pub fn is_the_readers(adds: &[(String, Whose)]) -> bool {
    let mut adds = adds.iter();
    adds.all(|(_, whose)| *whose == Whose::By(Way::Held))
}

pub fn op(change: Change) -> programs_contract::Op {
    programs_contract::Op::ScheduleOverIn {
        blocks: NOTICE,
        change,
        expected: None,
    }
}

fn change(pack: &Pack, app: &Offered, whose: Whose) -> Result<Change, String> {
    let title = &app.title;
    if whose == Whose::AtFounding {
        return Err(format!(
            "{title} is added only when a network is founded: a new name has to name its owner."
        ));
    }
    let change = schedule_view::adds(app, &pack.roles);
    change.ok_or_else(|| format!("The node's catalog names no code for {title}."))
}

async fn schedules(host: &Host, changes: Vec<Change>) -> Went {
    for change in changes {
        let sent = host
            .ask::<Submit<programs_contract::Contract>>(op(change))
            .await;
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
    pack: Pack,
    shown: Shown,
    puts: Puts,
) -> Result<Prepared, Error> {
    let host = host.past(needs_press);
    let adds = shown.adds;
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
    let keeps = pack::keeps_from_adding(&host, &pack, &ids, puts).await?;
    if !keeps.is_empty() {
        return Ok(Prepared::Ends(Went::Refused(keeps)));
    }
    let added = apps.iter().map(|(app, _)| *app);
    let every_link = EveryLink::read(&mut Codes::of(&host), &pack, added).await?;
    if !shown.every_link.says_all_of(&every_link) {
        return Ok(Prepared::Ends(Went::NeedsPress(None)));
    }
    let programs = apps.iter().filter(|(app, _)| !app.view);
    let codes = programs.map(|(app, _)| (app.id.clone(), app.code.clone()));
    let lacks = nodes::lacking(&host, codes.collect()).await?;
    let powers = lacks.into_iter().map(|(app, row)| (app, row.votes()));
    let powers: BTreeMap<_, _> = powers.filter(|(_, votes)| !votes.is_empty()).collect();
    let asks_nobody = is_the_readers(&adds) && powers.is_empty();
    if asks_nobody {
        return Ok(Prepared::Ends(schedules(&host, changes).await));
    }
    let is_added = |id: &&String| adds.iter().any(|(added, _)| added == *id);
    let steps = apps.iter().zip(changes).map(|((app, _), change)| {
        let step = Step {
            change,
            expected: pack.expected(&app.id),
            after: app.needs.iter().filter(is_added).cloned().collect(),
        };
        (app.id.clone(), step)
    });
    let update = Update {
        programs: steps.collect(),
        powers,
        ..Update::default()
    };
    let titles: Vec<&str> = apps.iter().map(|(app, _)| app.title.as_str()).collect();
    let says = format!("This adds {} to the network.", joined(&titles));
    let reached = apps.iter();
    let reached = reached.filter_map(|(app, _)| every_link_words(&pack, &every_link, &app.id));
    let says: Vec<String> = [says].into_iter().chain(reached).collect();
    Ok(Prepared::of(&update, &says.join("\n")))
}
