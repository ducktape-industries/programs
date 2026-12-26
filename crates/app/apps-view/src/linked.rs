//! Keeping an app heard by linked networks once it takes on a role their packets come by: what opens
//! that role to every network that reaches the app already (README).
use std::collections::BTreeSet;

use crosspond_contract::{Door, LinkId, Op as Crosspond, ask, is_protocol_role};
use programs_contract::Op;
use schedule_view::{Way, known};
use valset_contract::Motion;
use view::host::all_pages;
use view::prelude::*;

use crate::pack::{self, Pack};

async fn links(host: &Host, role: &str) -> Result<BTreeSet<LinkId>, Error> {
    let links = all_pages(|after| {
        let after = after.and_then(|after| after.try_into().ok());
        let asked = host.query(ask::Takes {
            role: role.to_owned(),
            after: after.map(LinkId::from_be_bytes),
            limit: None,
        });
        async move {
            let (links, next) = asked.await?;
            Ok((links, next.map(|link| link.to_be_bytes().to_vec())))
        }
    });
    Ok(links.await?.into_iter().collect())
}

async fn opened(
    host: &Host,
    fills: &[&str],
    takes_on: Vec<String>,
) -> Result<Vec<Crosspond>, Error> {
    let mut reach_it = BTreeSet::new();
    for role in fills {
        reach_it.extend(links(host, role).await?);
    }
    let mut opens = Vec::new();
    for role in &takes_on {
        let open = links(host, role).await?;
        if !reach_it.is_subset(&open) {
            opens.push(Crosspond::Port {
                role: role.clone(),
                from: reach_it.union(&open).copied().collect(),
            });
        }
    }
    let door = host.query(ask::Door).await?;
    let lets_in = |door: &Door| door.roles.iter().any(|role| fills.contains(&role.as_str()));
    if let Some(mut door) = door.filter(lets_in) {
        let had = door.roles.clone();
        let more = takes_on.into_iter().filter(|role| !had.contains(role));
        door.roles.extend(more);
        if door.roles != had {
            opens.push(Crosspond::Door { door: Some(door) });
        }
    }
    Ok(opens)
}

pub async fn opens(host: &Host, pack: &Pack, app: &str) -> Result<Option<Vec<Crosspond>>, Error> {
    let mut takes_on = pack.takes_on(app);
    takes_on.retain(|role| is_protocol_role(role));
    let crosspond_runs = pack.filler(abi::role::CROSSPOND).is_some();
    let opens_one = crosspond_runs && !takes_on.is_empty();
    if !opens_one {
        return Ok(Some(Vec::new()));
    }
    let fills = pack.roles.iter().filter(|(_, program)| program == app);
    let fills: Vec<&str> = fills.map(|(role, _)| role.as_str()).collect();
    known(opened(host, &fills, takes_on).await)
}

pub async fn votes(
    host: &Host,
    pack: &Pack,
    steps: &[(Op, Way)],
) -> Result<Vec<valset_contract::Op>, Error> {
    let mut votes = Vec::new();
    for app in steps.iter().filter_map(|(op, _)| pack::app_of(op)) {
        for op in opens(host, pack, app).await?.unwrap_or_default() {
            votes.push(pack.waits.vote(Motion::Role {
                role: abi::role::CROSSPOND.to_owned(),
                op: abi::encode(&op),
            }));
        }
    }
    Ok(votes)
}
