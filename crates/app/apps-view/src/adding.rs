//! Adding an app with each need it names that neither runs nor is scheduled yet: their code put from
//! the node's archive, what they do on a node voted, then each name scheduled (README).
use std::collections::BTreeMap;

use hosting_view::stopped;
use programs_contract::{Change, NOTICE};
use schedule_view::{Undone, VOTE_FLOOR, Way, Whose};
use view::host::needs_press;
use view::methods::PutBlobs;
use view::methods::catalog::Offered;
use view::prelude::*;

use crate::Went;
use crate::pack::{self, Pack};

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

pub fn op(change: Change, way: Way) -> programs_contract::Op {
    let blocks = match way {
        Way::Held => NOTICE,
        Way::Vote => VOTE_FLOOR,
    };
    programs_contract::Op::ScheduleOverIn {
        blocks,
        change,
        expected: None,
    }
}

fn step(pack: &Pack, app: &Offered, whose: Whose) -> Result<(Change, Way), String> {
    let title = &app.title;
    let way = match whose {
        Whose::By(way) => way,
        Whose::NotYours => {
            return Err(format!(
                "{title} is not yours to add: its name is held by someone else."
            ));
        }
        Whose::AtFounding => {
            return Err(format!(
                "{title} is added only when a network is founded: a new name has to name its owner."
            ));
        }
    };
    let change = schedule_view::adds(app, &pack.roles);
    let change = change.ok_or_else(|| format!("The node's catalog names no code for {title}."))?;
    Ok((change, way))
}

pub(crate) async fn add(host: Host, pack: Pack, adds: Vec<(String, Whose)>) -> Result<Went, Error> {
    let host = host.past(needs_press);
    let apps: Vec<(&Offered, Whose)> = adds
        .iter()
        .filter_map(|(id, whose)| Some((pack.offer(id)?, *whose)))
        .collect();
    let steps = apps.iter().map(|(app, whose)| step(&pack, app, *whose));
    let steps: Result<Vec<(Change, Way)>, String> = steps.collect();
    let steps = match steps {
        Ok(steps) => steps,
        Err(problem) => return Ok(Went::Refused(vec![problem])),
    };
    let blobs = apps.iter().map(|(app, _)| pack::code_to_put(app)).collect();
    host.put(PutBlobs { blobs }).await?;
    let votes = !pack.voices.is_empty();
    for (app, _) in apps.iter().filter(|(app, _)| votes && !app.view) {
        let Some(row) = hosting_view::lacks(&host, &app.id, &app.code).await? else {
            continue;
        };
        let sent = hosting_view::allow(&host, &row.votes(), pack.bulks, &pack.waits).await;
        let waits = match sent {
            Ok(mut counted) => counted.pop().map(Undone::from),
            Err(undone) => Some(undone),
        };
        if let Some(waits) = waits {
            return Ok(vec![waits].into());
        }
    }
    for (change, way) in steps {
        let sent = schedule_view::send(&host, op(change, way), way, &pack.waits).await;
        if let Some(undone) = stopped(sent) {
            return Ok(vec![undone].into());
        }
    }
    Ok(Went::Through)
}
