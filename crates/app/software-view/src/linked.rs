//! Keeping an app heard by linked networks once it takes on a role their packets come by: what opens
//! that role to every network that reaches the app already, which roles an app takes from every linked
//! network by its own code, and what is said of either before the press (README).
use std::collections::BTreeMap;

use crosspond_role::Op as Crosspond;
use program::crosspond::is_protocol_role;
use program::requires;
use program::schema::judge;
use schedule_view::Offered;
use view::prelude::*;

use crate::pack::{Codes, Pack};
use crate::ui::joined;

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
                Error::new("wrong_state", say!(title_could_not_be_checked, title, why))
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
    let says = stated(codes, &app.code, say!(new_code)).await?;
    roles.retain(|role| says.contains(role));
    let replaced = pack.replaced(&app.id).filter(|_| roles.iter().any(fills));
    if let Some(replaced) = replaced {
        let had = stated(codes, replaced, say!(code_it_replaces)).await?;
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
    if roles.is_empty() {
        return None;
    }
    let named: Vec<&str> = roles.iter().map(String::as_str).collect();
    Some(say!(
        every_linked_network_will_reach,
        app = pack.title(app),
        named = joined(&named),
        count = named.len()
    ))
}

fn takes_on_words(pack: &Pack, every_link: &[String], app: &str) -> Option<String> {
    let roles = pack.takes_on(app);
    if roles.is_empty() {
        return None;
    }
    let named: Vec<&str> = roles.iter().map(String::as_str).collect();
    let says = say!(
        app_takes_on_named_role,
        app = pack.title(app),
        named = joined(&named),
        count = named.len()
    );
    let mut opened = roles.iter().filter(|role| !every_link.contains(role));
    Some(match opened.any(|role| is_protocol_role(role)) {
        true => format!("{says} {}", say!(every_linked_network_that_reaches)),
        false => says,
    })
}

/// What opens each role `app` takes on to the networks that reach it by another now: nothing where the
/// program that keeps the links opens a new app to all of them by itself. One it takes from every linked
/// network (`every_link`) is open to them all without.
pub async fn opens(host: &Host, pack: &Pack, app: &str, every_link: &EveryLink) -> Vec<Crosspond> {
    let mut takes_on = pack.takes_on(app);
    takes_on.retain(|role| is_protocol_role(role) && !every_link.of(app).contains(role));
    let fills = pack.roles.iter().filter(|(_, program)| program == app);
    let like: Vec<String> = fills.map(|(role, _)| role.clone()).collect();
    let crosspond = pack.filler(abi::role::CROSSPOND);
    let Some(crosspond) = crosspond.filter(|_| !like.is_empty()) else {
        return Vec::new();
    };
    let opens = takes_on.into_iter().map(|role| Crosspond::OpenLike {
        role,
        like: like.clone(),
    });
    let opens: Vec<Crosspond> = opens.collect();
    let takes_it = match opens.first() {
        Some(op) => vote_view::reads(host, crosspond, abi::encode(op)).await,
        None => false,
    };
    match takes_it {
        true => opens,
        false => Vec::new(),
    }
}
