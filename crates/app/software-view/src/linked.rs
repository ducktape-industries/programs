//! Keeping an app heard by linked networks once it takes on a role their packets come by: what opens
//! that role to every network that reaches the app already, which roles an app takes from every linked
//! network by its own code, and what is said of either before the press (README).
use std::collections::{BTreeMap, BTreeSet};

use crosspond_contract::{Door, LinkId, Op as Crosspond, ask, is_protocol_role};
use program::requires;
use program::schema::judge;
use schedule_view::known;
use view::host::all_pages;
use view::methods::catalog::Offered;
use view::prelude::*;

use crate::pack::{Codes, Pack};
use crate::ui::joined;

const REACHED_THERE_TOO: &str = "Every linked network that reaches it now will reach it there too.";

/// The roles apps come to take from every linked network: an app's new code says so and it fills them
/// once it lands, as the code it replaces did not both do.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EveryLink(BTreeMap<String, Vec<String>>);

impl EveryLink {
    pub(crate) async fn read<'a>(
        codes: &mut Codes<'_>,
        pack: &Pack,
        apps: impl IntoIterator<Item = &'a Offered>,
    ) -> Result<Self, Error> {
        let mut opens = BTreeMap::new();
        for app in apps {
            let roles = opened_to_every_link(codes, pack, app).await;
            let roles = roles.map_err(|why| {
                let title = pack.title(&app.id);
                Error::new(
                    "wrong_state",
                    format!("{title} could not be checked: {why}"),
                )
            })?;
            if !roles.is_empty() {
                opens.insert(app.id.clone(), roles);
            }
        }
        Ok(Self(opens))
    }

    pub fn of(&self, app: &str) -> &[String] {
        self.0.get(app).map_or(&[], Vec::as_slice)
    }

    pub fn says_all_of(&self, other: &Self) -> bool {
        let mut others = other.0.iter();
        others.all(|(app, roles)| roles.iter().all(|role| self.of(app).contains(role)))
    }
}

async fn opened_to_every_link(
    codes: &mut Codes<'_>,
    pack: &Pack,
    app: &Offered,
) -> Result<Vec<String>, String> {
    let fills = |role: &String| pack.filler(role) == Some(app.id.as_str());
    let filled = pack
        .roles
        .iter()
        .map(|(role, _)| role.clone())
        .filter(fills);
    let mut roles = schedule_view::takes(app, &pack.roles);
    roles.extend(filled);
    roles.retain(|role| is_protocol_role(role));
    if roles.is_empty() {
        return Ok(roles);
    }
    let says = stated(codes, &app.code, "the new code").await?;
    roles.retain(|role| says.contains(role));
    let replaced = pack.replaced(&app.id).filter(|_| roles.iter().any(fills));
    if let Some(replaced) = replaced {
        let had = stated(codes, replaced, "the code it replaces").await?;
        roles.retain(|role| !(fills(role) && had.contains(role)));
    }
    Ok(roles)
}

async fn stated(codes: &mut Codes<'_>, code: &str, whose: &str) -> Result<Vec<String>, String> {
    let section = codes.section(code, requires::SECTION).await;
    let stated = judge::needs(section, whose)?;
    let open = stated.map(|stated| stated.every_link).unwrap_or_default();
    Ok(open.into_iter().map(|open| open.role).collect())
}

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

/// What the update of `app` gives it among linked networks and at this one's roles, which whoever
/// approves it gives too.
pub fn words(pack: &Pack, every_link: &EveryLink, app: &str) -> Vec<String> {
    let takes_on = takes_on_words(pack, every_link.of(app), app);
    takes_on
        .into_iter()
        .chain(every_link_words(pack, every_link, app))
        .collect()
}

pub fn every_link_words(pack: &Pack, every_link: &EveryLink, app: &str) -> Option<String> {
    let roles = every_link.of(app);
    let role = match roles {
        [] => return None,
        [_] => "role",
        _ => "roles",
    };
    let named: Vec<&str> = roles.iter().map(String::as_str).collect();
    Some(format!(
        "Every linked network will reach {} by the {} {role}, and so will each one linked later.",
        pack.title(app),
        joined(&named)
    ))
}

fn takes_on_words(pack: &Pack, every_link: &[String], app: &str) -> Option<String> {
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
    let mut opened = roles.iter().filter(|role| !every_link.contains(role));
    Some(match opened.any(|role| is_protocol_role(role)) {
        true => format!("{says} {REACHED_THERE_TOO}"),
        false => says,
    })
}

/// What opens each role `app` takes on to the networks that reach it now, none where crosspond is too
/// old to say. One it takes from every linked network (`every_link`) crosspond opens by itself.
pub async fn opens(
    host: &Host,
    pack: &Pack,
    app: &str,
    every_link: &EveryLink,
) -> Result<Option<Vec<Crosspond>>, Error> {
    let mut takes_on = pack.takes_on(app);
    takes_on.retain(|role| is_protocol_role(role) && !every_link.of(app).contains(role));
    let crosspond_runs = pack.filler(abi::role::CROSSPOND).is_some();
    let opens_one = crosspond_runs && !takes_on.is_empty();
    if !opens_one {
        return Ok(Some(Vec::new()));
    }
    let fills = pack.roles.iter().filter(|(_, program)| program == app);
    let fills: Vec<&str> = fills.map(|(role, _)| role.as_str()).collect();
    known(opened(host, &fills, takes_on).await)
}
