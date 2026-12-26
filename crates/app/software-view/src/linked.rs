//! Keeping an app heard by linked networks once it takes on a role their packets come by: what opens
//! that role to every network that reaches the app already (README).
use std::collections::BTreeSet;

use crosspond_contract::{Door, LinkId, Op as Crosspond, ask, is_protocol_role};
use schedule_view::known;
use view::host::all_pages;
use view::prelude::*;

use crate::pack::Pack;
use crate::ui::joined;

const REACHED_THERE_TOO: &str = "Every linked network that reaches it now will reach it there too.";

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

/// What the update of `app` lets it answer for that nothing here does yet, which whoever approves it
/// gives too.
pub fn takes_on_words(pack: &Pack, app: &str) -> Option<String> {
    let roles = pack.takes_on(app);
    let (role, it) = match roles.as_slice() {
        [] => return None,
        [_] => ("role", "it"),
        _ => ("roles", "them"),
    };
    let named: Vec<&str> = roles.iter().map(String::as_str).collect();
    let says = format!(
        "{} takes on the {} {role} too. No app here fills {it} yet.",
        pack.title(app),
        joined(&named)
    );
    Some(match roles.iter().any(|role| is_protocol_role(role)) {
        true => format!("{says} {REACHED_THERE_TOO}"),
        false => says,
    })
}

/// What opens each role `app` takes on to the networks that reach it now, none where crosspond is too
/// old to say.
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
