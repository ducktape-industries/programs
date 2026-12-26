//! The apps this network runs by another name than this node's pack gives them: a network founded before
//! a name said its owner runs them without one, and one that renamed them has programs say so (README).
use std::collections::{BTreeMap, BTreeSet};

use view::methods::catalog::Offered;
use view::prelude::*;

use crate::pack::Runs;

pub async fn renames(host: &Host, height: u64) -> Result<BTreeMap<String, String>, Error> {
    let answers_none = [abi::reason::INVALID_INPUT, abi::reason::UNSUPPORTED];
    match host.query(programs_contract::ask::Renames(height)).await {
        Ok(renames) => Ok(renames.into_iter().collect()),
        Err(refused) if answers_none.contains(&refused.code.as_str()) => Ok(BTreeMap::new()),
        Err(refused) => Err(refused),
    }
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
