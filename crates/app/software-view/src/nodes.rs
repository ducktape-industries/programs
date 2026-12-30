//! What the apps that run do on a node: which run on none, and what the vote has yet to say of the
//! code of each there (README).
use std::collections::{BTreeMap, BTreeSet};

use computers_view::Row;
use futures::future::{try_join, try_join_all};
use halo_role::ask;
use view::prelude::*;

/// The most programs one question of what may run on computers names.
const ASKED_AT_ONCE: usize = 100;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Nodes {
    pub on_no_node: BTreeSet<String>,
    pub unvoted: BTreeMap<String, Row>,
}

impl Nodes {
    pub fn not_allowed(&self) -> BTreeSet<String> {
        let rows = self.unvoted.iter().filter(|(_, row)| row.lacks_a_need());
        rows.map(|(program, _)| program.clone()).collect()
    }
}

pub async fn read(host: Host) -> Result<Nodes, Error> {
    let (_, programs, _) = host.query(programs_role::ask::Roster).await?;
    let runs: Vec<(String, String)> = programs
        .into_iter()
        .map(|entry| (entry.program, schedule_view::code_id(&entry.code)))
        .collect();
    let reads = try_join(on_no_node(&host, &runs), unvoted(&host, runs.clone()));
    let (on_no_node, unvoted) = reads.await?;
    Ok(Nodes {
        on_no_node,
        unvoted,
    })
}

/// Those of `live` that the network lets run on a computer and that none runs.
async fn on_no_node(host: &Host, live: &[(String, String)]) -> Result<BTreeSet<String>, Error> {
    let mut may_run = Vec::new();
    for programs in live.chunks(ASKED_AT_ONCE) {
        let programs: Vec<String> = programs
            .iter()
            .map(|(program, _)| program.clone())
            .collect();
        let asked = ask::Permits {
            programs: programs.clone(),
            node: None,
        };
        let permits = host.query(asked).await?;
        let permits = programs.into_iter().zip(permits);
        may_run.extend(permits.filter_map(|(program, permitted)| permitted.map(|_| program)));
    }
    let idle = may_run.into_iter().map(|program| async move {
        let runs = runs_on_a_node(host, &program).await?;
        Ok::<_, Error>((!runs).then_some(program))
    });
    Ok(try_join_all(idle).await?.into_iter().flatten().collect())
}

async fn runs_on_a_node(host: &Host, program: &str) -> Result<bool, Error> {
    let mut after = None;
    loop {
        let asked = ask::Slots {
            program: program.to_owned(),
            node: None,
            taking: None,
            after,
            limit: None,
        };
        let (running, next) = host.query(asked).await?;
        if !running.is_empty() {
            return Ok(true);
        }
        match next {
            Some(next) => after = Some(next),
            None => return Ok(false),
        }
    }
}

/// What the vote that brings these codes allows them on a node. What waits for the owner of each computer
/// that may run the app already is left out: that app stands as not allowed yet once its new code runs.
pub async fn beside_an_update(
    host: &Host,
    codes: Vec<(String, String)>,
) -> Result<BTreeMap<String, Row>, Error> {
    let mut rows = unvoted(host, codes).await?;
    rows.retain(|_, row| !row.waits_for_owners());
    Ok(rows)
}

pub async fn unvoted(
    host: &Host,
    codes: Vec<(String, String)>,
) -> Result<BTreeMap<String, Row>, Error> {
    let each = codes
        .iter()
        .map(|(program, code)| computers_view::unvoted(host, program, code));
    let rows = try_join_all(each).await?;
    let programs = codes.into_iter().map(|(program, _)| program);
    Ok(programs
        .zip(rows)
        .filter_map(|(program, row)| Some((program, row?)))
        .collect())
}
