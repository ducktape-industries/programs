//! How an app the catalog names is known here: the address the network runs it under, and the
//! name people see in the sidebar. Only the address identifies it (README).
use std::collections::{BTreeMap, BTreeSet};

use schedule_view::Offered;
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::pack::Runs;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Introduction {
    name: String,
    english: Option<String>,
    qualified: String,
    summary: String,
}

pub async fn introduction(host: &Host, id: &str, code: abi::BlobId) -> Introduction {
    let (name, about) = view::schema::introduction_in(host, id, code).await;
    let (english, name) = match name {
        Some((english, name)) if !name.trim().is_empty() => (Some(english), name),
        _ => (None, design::program_called(id).replace(['-', '_'], " ")),
    };
    let about = about.as_deref().unwrap_or_default().trim();
    let line = about.lines().next().unwrap_or_default();
    let first = line.find(". ").map_or(line, |at| &line[..=at]);
    Introduction {
        qualified: format!("{name} ({id})"),
        name,
        english,
        summary: first.to_owned(),
    }
}

/// The name beside an address, the title when it stands alone, and what the app does.
pub struct Words<'a> {
    pub name: &'a str,
    pub title: &'a str,
    pub summary: &'a str,
}

pub fn words<'a>(
    id: &'a str,
    live: Option<&'a Introduction>,
    offer: Option<&'a Offered>,
) -> Words<'a> {
    let catalog = offer.filter(|app| !app.title.is_empty());
    let view = live.filter(|it| it.english.is_some());
    let view = view.filter(|_| !catalog.is_some_and(crate::old_page::is));
    let english = view.and_then(|it| it.english.as_deref());
    let agrees = |app: &&Offered| english.is_none_or(|name| name == app.title);
    let offered = catalog.map(|app| app.summary.as_str()).unwrap_or_default();
    let own = live.map(|it| it.summary.as_str()).unwrap_or_default();
    if let Some(app) = catalog.filter(agrees) {
        let name = view.map_or(app.title.as_str(), |it| it.name.as_str());
        return Words {
            name,
            title: name,
            summary: if offered.is_empty() { own } else { offered },
        };
    }
    match live {
        Some(it) => Words {
            name: &it.name,
            title: &it.qualified,
            summary: if own.is_empty() { offered } else { own },
        },
        None => Words {
            name: id,
            title: id,
            summary: "",
        },
    }
}

pub async fn renames(host: &Host, height: u64) -> Result<BTreeMap<String, String>, Error> {
    let renames = programs_contract::ask::Renames(height);
    let renames = host.query_where_known(renames).await?;
    Ok(renames.into_iter().flatten().collect())
}

pub fn runs_as<'a>(name: &'a str, renames: &'a BTreeMap<String, String>) -> &'a str {
    renames.get(name).map_or(name, String::as_str)
}

fn names_here<'a>(
    id: &'a str,
    renames: &'a BTreeMap<String, String>,
) -> impl Iterator<Item = &'a str> {
    let without_its_owner = id.split_once('/').map(|(_, name)| name);
    let names = [Some(id), without_its_owner].into_iter().flatten();
    names.map(move |name| runs_as(name, renames))
}

pub fn as_run_here(
    offered: Vec<Offered>,
    runs: &BTreeMap<String, Runs>,
    renames: &BTreeMap<String, String>,
) -> (Vec<Offered>, BTreeMap<String, String>) {
    let ids: BTreeSet<String> = offered.iter().map(|app| app.id.clone()).collect();
    let mut in_the_pack = BTreeMap::new();
    let offered = offered.into_iter().map(|app| {
        let is_this_app = |name: &&str| {
            let is_another_app = *name != app.id && ids.contains(*name);
            runs.contains_key(*name) && !is_another_app
        };
        let runs_by = names_here(&app.id, renames).find(is_this_app);
        let here = runs_by.filter(|name| *name != app.id).map(str::to_owned);
        let Some(here) = here else {
            return app;
        };
        in_the_pack.insert(here.clone(), app.id);
        Offered { id: here, ..app }
    });
    (offered.collect(), in_the_pack)
}
