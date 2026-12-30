//! What the apps that run do on a node: which run on none, and what the vote has yet to say of the
//! code of each there (README).
use std::collections::{BTreeMap, BTreeSet};

use futures::future::{try_join, try_join_all};
use hosting_view::Row;
use view::prelude::*;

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
    let (_, programs, _) = host.query(programs_contract::ask::Roster).await?;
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

async fn on_no_node(host: &Host, live: &[(String, String)]) -> Result<BTreeSet<String>, Error> {
    let mut rows = Vec::new();
    let mut after = None;
    loop {
        let (_, page, next) = host
            .query(halo_contract::ask::GrantsOf { after, limit: None })
            .await?;
        rows.extend(page.into_iter().map(|row| row.program));
        match next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    rows.retain(|program| live.iter().any(|(runs, _)| runs == program));
    let idle = rows.into_iter().map(|program| async move {
        let runs = runs_on_a_node(host, &program).await?;
        Ok::<_, Error>((!runs).then_some(program))
    });
    Ok(try_join_all(idle).await?.into_iter().flatten().collect())
}

async fn runs_on_a_node(host: &Host, program: &str) -> Result<bool, Error> {
    let mut after = None;
    loop {
        let asked = halo_contract::ask::SlotsOf {
            program: program.to_owned(),
            after,
            limit: None,
        };
        let (_, running, next) = host.query(asked).await?;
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
        .map(|(program, code)| hosting_view::unvoted(host, program, code));
    let rows = try_join_all(each).await?;
    let programs = codes.into_iter().map(|(program, _)| program);
    Ok(programs
        .zip(rows)
        .filter_map(|(program, row)| Some((program, row?)))
        .collect())
}
